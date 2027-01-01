//! Static memory-safety analysis for the Phase 5 initial subset.
//!
//! The analysis runs after type checking and HIR lowering. It checks local
//! definite assignment, explicit `move` usage, `borrow` declarations for class
//! and interface references, and transitive `@NoHeap` contracts on concrete
//! methods. Whole-program no-heap inference extends the proof to unannotated
//! concrete allocation-free methods (ADR 0019) and, per ADR 0023, to unannotated
//! bodyless abstract/interface declarations whose effective concrete implementations
//! are all proven. It never changes runtime code
//! generation: borrow bindings are lowered as ordinary reference aliases, so
//! the analysis is a static discipline rather than a runtime ownership
//! mechanism yet.
//!
//! Borrow regions are inferred from last use (ADR 0018): each borrow binding is
//! live from its declaration until the last statement of its declaring scope
//! that uses it, at statement granularity. A loop statement whose condition or
//! body uses a borrow keeps that borrow live across the whole loop.
//!
//! See `docs/adr/0012-initial-memory-safety-analysis.md` and
//! `docs/adr/0018-last-use-borrow-regions.md`.

use std::collections::{HashMap, HashSet};

use tegal_ast::{AssignmentOperator, OwnershipKind, TypeDeclKind};
use tegal_diagnostics::{Diagnostic, DiagnosticCode, RelatedDiagnostic, Severity};
use tegal_hir::{
    BorrowKind, CallTarget, FunctionId, HirBlock, HirExpr, HirExprKind, HirFunction, HirLocal,
    HirStatement, HirUnit, LocalId, MemberVisibility, Type, TypeDefId, TypeKind,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ValueState {
    Initialized,
    Uninitialized,
    Moved,
}

#[derive(Clone)]
struct LocalInfo {
    name: String,
    borrow: Option<BorrowKind>,
    ownership: Option<OwnershipKind>,
}

#[derive(Clone, Copy)]
struct BorrowRecord {
    owner: LocalId,
    kind: BorrowKind,
    span: tegal_source::SourceSpan,
    /// Index of the last statement in the declaring scope that uses the borrow
    /// binding; the inferred region ends after that statement.
    expires_after: usize,
}

/// One lexical scope while checking a function body.
struct ScopeState {
    borrows: Vec<BorrowRecord>,
    /// Borrow bindings used by each statement of this scope, in source order.
    uses: Vec<Vec<LocalId>>,
    /// Index of the statement currently being checked in this scope.
    index: usize,
}

impl ScopeState {
    fn new(uses: Vec<Vec<LocalId>>) -> Self {
        Self {
            borrows: Vec::new(),
            uses,
            index: 0,
        }
    }
}

struct Analyzer<'a> {
    diagnostics: &'a mut Vec<Diagnostic>,
    info: HashMap<LocalId, LocalInfo>,
    states: HashMap<LocalId, ValueState>,
    scopes: Vec<ScopeState>,
}

/// Runs all Phase 5 safety analyses over `unit`.
pub(crate) fn analyze(unit: &HirUnit, diagnostics: &mut Vec<Diagnostic>) {
    let dispatch_targets = build_dispatch_targets(unit);
    let abstract_implementations = build_abstract_implementations(unit);
    let proven_no_heap = infer_no_heap(unit, &dispatch_targets, &abstract_implementations);
    for function in &unit.functions {
        let Some(body) = &function.body else {
            continue;
        };
        if function.is_no_heap {
            verify_no_heap(
                unit,
                function,
                body,
                &proven_no_heap,
                &dispatch_targets,
                &abstract_implementations,
                diagnostics,
            );
        }
        let mut analyzer = Analyzer {
            diagnostics,
            info: HashMap::new(),
            states: HashMap::new(),
            scopes: Vec::new(),
        };
        analyzer.prepare(function);
        let _ = analyzer.block(body);
    }
}

impl<'a> Analyzer<'a> {
    fn prepare(&mut self, function: &HirFunction) {
        for parameter in &function.parameters {
            self.info.insert(
                parameter.local,
                LocalInfo {
                    name: parameter.name.clone(),
                    borrow: None,
                    ownership: None,
                },
            );
            self.states.insert(parameter.local, ValueState::Initialized);
        }
        if let Some(body) = &function.body {
            self.collect_locals(&body.statements);
        }
    }

    fn collect_locals(&mut self, statements: &[HirStatement]) {
        for statement in statements {
            match statement {
                HirStatement::Block(block) => self.collect_locals(&block.statements),
                HirStatement::Unsafe { block, .. } => self.collect_locals(&block.statements),
                HirStatement::Local { local, .. } => {
                    self.info.insert(
                        local.id,
                        LocalInfo {
                            name: local.name.clone(),
                            borrow: local.borrow,
                            ownership: local.ownership,
                        },
                    );
                    self.states
                        .entry(local.id)
                        .or_insert(ValueState::Uninitialized);
                }
                HirStatement::If {
                    then_branch,
                    else_branch,
                    ..
                } => {
                    self.collect_locals(std::slice::from_ref(then_branch));
                    if let Some(else_branch) = else_branch {
                        self.collect_locals(std::slice::from_ref(else_branch));
                    }
                }
                HirStatement::While { body, .. } => {
                    self.collect_locals(std::slice::from_ref(body));
                }
                HirStatement::Expression { .. }
                | HirStatement::Return { .. }
                | HirStatement::Break { .. }
                | HirStatement::Continue { .. }
                | HirStatement::Empty { .. } => {}
            }
        }
    }

    fn name(&self, id: LocalId) -> String {
        self.info
            .get(&id)
            .map_or_else(|| format!("local#{}", id.raw()), |info| info.name.clone())
    }

    fn state(&self, id: LocalId) -> ValueState {
        self.states
            .get(&id)
            .copied()
            .unwrap_or(ValueState::Initialized)
    }

    fn set_state(&mut self, id: LocalId, state: ValueState) {
        self.states.insert(id, state);
    }

    fn active_borrows(&self, owner: LocalId) -> Vec<BorrowRecord> {
        self.scopes
            .iter()
            .flat_map(|scope| {
                let index = scope.index;
                scope
                    .borrows
                    .iter()
                    .filter(move |record| record.owner == owner && index <= record.expires_after)
            })
            .copied()
            .collect()
    }

    /// Borrow bindings used anywhere inside `statement`, including nested
    /// blocks, branches, and loops.
    fn scope_uses(&self, statement: &HirStatement) -> Vec<LocalId> {
        let mut used = Vec::new();
        self.collect_statement_uses(statement, &mut used);
        used.sort_by_key(|id| id.raw());
        used.dedup();
        used
    }

    fn collect_statement_uses(&self, statement: &HirStatement, used: &mut Vec<LocalId>) {
        match statement {
            HirStatement::Block(block) => {
                for statement in &block.statements {
                    self.collect_statement_uses(statement, used);
                }
            }
            HirStatement::Unsafe { block, .. } => {
                for statement in &block.statements {
                    self.collect_statement_uses(statement, used);
                }
            }
            HirStatement::Local { initializer, .. } => {
                if let Some(initializer) = initializer {
                    self.collect_expr_uses(initializer, used);
                }
            }
            HirStatement::Expression { expression, .. } => self.collect_expr_uses(expression, used),
            HirStatement::Return { value, .. } => {
                if let Some(value) = value {
                    self.collect_expr_uses(value, used);
                }
            }
            HirStatement::If {
                condition,
                then_branch,
                else_branch,
                ..
            } => {
                self.collect_expr_uses(condition, used);
                self.collect_statement_uses(then_branch, used);
                if let Some(else_branch) = else_branch {
                    self.collect_statement_uses(else_branch, used);
                }
            }
            HirStatement::While {
                condition, body, ..
            } => {
                self.collect_expr_uses(condition, used);
                self.collect_statement_uses(body, used);
            }
            HirStatement::Break { .. }
            | HirStatement::Continue { .. }
            | HirStatement::Empty { .. } => {}
        }
    }

    fn collect_expr_uses(&self, expression: &HirExpr, used: &mut Vec<LocalId>) {
        match &expression.kind {
            HirExprKind::Local(id) => {
                if self.borrow_kind_of(*id).is_some() {
                    used.push(*id);
                }
            }
            HirExprKind::Literal(_)
            | HirExprKind::This
            | HirExprKind::Super
            | HirExprKind::EnumConstant { .. }
            | HirExprKind::Error => {}
            HirExprKind::Field { receiver, .. } => {
                if let Some(receiver) = receiver {
                    self.collect_expr_uses(receiver, used);
                }
            }
            HirExprKind::Call {
                receiver,
                arguments,
                ..
            } => {
                if let Some(receiver) = receiver {
                    self.collect_expr_uses(receiver, used);
                }
                for argument in arguments {
                    self.collect_expr_uses(argument, used);
                }
            }
            HirExprKind::New { arguments, .. } | HirExprKind::SuperCall { arguments, .. } => {
                for argument in arguments {
                    self.collect_expr_uses(argument, used);
                }
            }
            HirExprKind::Unary { operand, .. } => self.collect_expr_uses(operand, used),
            HirExprKind::Binary { left, right, .. } => {
                self.collect_expr_uses(left, used);
                self.collect_expr_uses(right, used);
            }
            HirExprKind::Assignment { target, value, .. } => {
                self.collect_expr_uses(target, used);
                self.collect_expr_uses(value, used);
            }
            HirExprKind::Cast { expression, .. } => self.collect_expr_uses(expression, used),
            HirExprKind::Move(inner) => self.collect_expr_uses(inner, used),
            HirExprKind::WeakUpgrade { weak } => self.collect_expr_uses(weak, used),
        }
    }

    fn borrow_kind_of(&self, id: LocalId) -> Option<BorrowKind> {
        self.info.get(&id).and_then(|info| info.borrow)
    }

    fn ownership_of(&self, id: LocalId) -> Option<OwnershipKind> {
        self.info.get(&id).and_then(|info| info.ownership)
    }

    fn error(&mut self, code: &str, message: String, span: tegal_source::SourceSpan) {
        let Ok(code) = DiagnosticCode::parse(code) else {
            return;
        };
        self.diagnostics
            .push(Diagnostic::new(code, Severity::Error, message).with_primary_span(span));
    }

    fn error_related(
        &mut self,
        code: &str,
        message: String,
        span: tegal_source::SourceSpan,
        related_message: &str,
        related_span: tegal_source::SourceSpan,
    ) {
        let Ok(code) = DiagnosticCode::parse(code) else {
            return;
        };
        self.diagnostics.push(
            Diagnostic::new(code, Severity::Error, message)
                .with_primary_span(span)
                .with_related(RelatedDiagnostic::new(related_message, related_span)),
        );
    }

    fn statement(&mut self, statement: &HirStatement) -> bool {
        match statement {
            HirStatement::Block(block) => self.block(block),
            HirStatement::Unsafe { block, .. } => self.block(block),
            HirStatement::Local {
                local, initializer, ..
            } => {
                if let Some(kind) = local.borrow {
                    self.borrow_declaration(local, kind, initializer.as_ref());
                } else if local.ownership.is_some() {
                    self.owned_declaration(local, initializer.as_ref());
                    self.set_state(local.id, ValueState::Initialized);
                } else if let Some(initializer) = initializer {
                    self.expr(initializer);
                    self.set_state(local.id, ValueState::Initialized);
                } else {
                    self.set_state(local.id, ValueState::Uninitialized);
                }
                true
            }
            HirStatement::Expression { expression, .. } => {
                self.expr(expression);
                true
            }
            HirStatement::Return { value, .. } => {
                if let Some(value) = value {
                    self.expr(value);
                }
                false
            }
            HirStatement::If {
                condition,
                then_branch,
                else_branch,
                ..
            } => {
                self.expr(condition);
                let before = self.states.clone();

                let then_uses = self.scope_uses(then_branch);
                self.scopes.push(ScopeState::new(vec![then_uses]));
                let then_flow = self.statement(then_branch);
                self.scopes.pop();
                let then_state = self.states.clone();

                self.states = before.clone();
                let (else_flow, else_state) = if let Some(else_branch) = else_branch {
                    let else_uses = self.scope_uses(else_branch);
                    self.scopes.push(ScopeState::new(vec![else_uses]));
                    let flow = self.statement(else_branch);
                    self.scopes.pop();
                    (flow, self.states.clone())
                } else {
                    (true, before.clone())
                };

                if !then_flow && !else_flow {
                    return false;
                }
                if !then_flow {
                    self.states = else_state;
                } else if !else_flow {
                    self.states = then_state;
                } else {
                    self.states = join_states(&then_state, &else_state);
                }
                true
            }
            HirStatement::While {
                condition, body, ..
            } => {
                self.expr(condition);
                let before = self.states.clone();
                let body_uses = self.scope_uses(body);
                self.scopes.push(ScopeState::new(vec![body_uses]));
                let _ = self.statement(body);
                self.scopes.pop();
                let body_state = self.states.clone();
                self.states = join_states(&before, &body_state);
                true
            }
            HirStatement::Break { .. } | HirStatement::Continue { .. } => false,
            HirStatement::Empty { .. } => true,
        }
    }

    fn block(&mut self, block: &HirBlock) -> bool {
        let uses = block
            .statements
            .iter()
            .map(|statement| self.scope_uses(statement))
            .collect();
        self.scopes.push(ScopeState::new(uses));
        let mut flow = true;
        for (index, statement) in block.statements.iter().enumerate() {
            if let Some(scope) = self.scopes.last_mut() {
                scope.index = index;
            }
            if !self.statement(statement) {
                flow = false;
                break;
            }
        }
        self.scopes.pop();
        flow
    }

    fn borrow_declaration(
        &mut self,
        local: &HirLocal,
        kind: BorrowKind,
        initializer: Option<&HirExpr>,
    ) {
        let Some(owner) = initializer.and_then(|initializer| match initializer.kind {
            HirExprKind::Local(id) => Some(id),
            _ => None,
        }) else {
            self.set_state(local.id, ValueState::Initialized);
            return;
        };
        match self.state(owner) {
            ValueState::Initialized => {}
            ValueState::Uninitialized => {
                self.error(
                    "TGL-E2022",
                    format!(
                        "cannot borrow '{}' before it is initialized",
                        self.name(owner)
                    ),
                    local.span,
                );
            }
            ValueState::Moved => {
                self.error(
                    "TGL-E2024",
                    format!(
                        "cannot borrow '{}' because it has been moved",
                        self.name(owner)
                    ),
                    local.span,
                );
            }
        }
        let active = self.active_borrows(owner);
        let conflict = match kind {
            BorrowKind::Shared => active
                .iter()
                .find(|record| record.kind == BorrowKind::Exclusive)
                .copied(),
            BorrowKind::Exclusive => active.first().copied(),
        };
        if let Some(previous) = conflict {
            let description = match kind {
                BorrowKind::Shared => "shared",
                BorrowKind::Exclusive => "mutable",
            };
            self.error_related(
                "TGL-E2025",
                format!(
                    "cannot create {description} borrow of '{}' while it is already borrowed",
                    self.name(owner)
                ),
                local.span,
                "previous borrow declared here",
                previous.span,
            );
        }
        let expires_after = self.scopes.last().map_or(0, |scope| {
            let start = scope.index;
            (start..scope.uses.len())
                .rev()
                .find(|index| scope.uses[*index].contains(&local.id))
                .unwrap_or(start)
        });
        if let Some(scope) = self.scopes.last_mut() {
            scope.borrows.push(BorrowRecord {
                owner,
                kind,
                span: local.span,
                expires_after,
            });
        }
        self.set_state(local.id, ValueState::Initialized);
    }

    fn owned_declaration(&mut self, local: &HirLocal, initializer: Option<&HirExpr>) {
        let Some(initializer) = initializer else {
            return;
        };
        match &initializer.kind {
            HirExprKind::New { .. } => self.expr(initializer),
            HirExprKind::Local(source) => self.check_owned_source(*source, local.span),
            _ => self.expr(initializer),
        }
    }

    fn check_owned_source(&mut self, id: LocalId, span: tegal_source::SourceSpan) {
        match self.state(id) {
            ValueState::Uninitialized => {
                self.error(
                    "TGL-E2022",
                    format!("use of possibly uninitialized local '{}'", self.name(id)),
                    span,
                );
            }
            ValueState::Moved => {
                self.error(
                    "TGL-E2024",
                    format!("use of moved local '{}'", self.name(id)),
                    span,
                );
            }
            ValueState::Initialized => {}
        }
    }

    fn reject_owned_use(&mut self, id: LocalId, span: tegal_source::SourceSpan) {
        let message = match self.ownership_of(id) {
            Some(OwnershipKind::Weak) => format!(
                "weak reference binding '{}' only supports 'upgrade()' in this subset",
                self.name(id)
            ),
            _ => format!(
                "'shared' binding '{}' supports only field reads and writes, initialization from 'new ...' or another 'shared' binding, and use as a 'weak' initializer in this subset",
                self.name(id)
            ),
        };
        self.error("TGL-E2033", message, span);
    }

    fn expr(&mut self, expression: &HirExpr) {
        match &expression.kind {
            HirExprKind::Literal(_)
            | HirExprKind::This
            | HirExprKind::Super
            | HirExprKind::EnumConstant { .. }
            | HirExprKind::Error => {}
            HirExprKind::Local(id) => {
                if self.ownership_of(*id).is_some() {
                    self.reject_owned_use(*id, expression.span);
                } else {
                    self.read_local_value(*id, expression.span);
                }
            }
            HirExprKind::Field { receiver, .. } => {
                if let Some(receiver) = receiver {
                    self.read_receiver(receiver);
                }
            }
            HirExprKind::Call {
                target,
                receiver,
                arguments,
            } => {
                if let Some(receiver) = receiver {
                    self.call_receiver(receiver);
                }
                let _ = target;
                for argument in arguments {
                    self.expr(argument);
                }
            }
            HirExprKind::New { arguments, .. } | HirExprKind::SuperCall { arguments, .. } => {
                for argument in arguments {
                    self.expr(argument);
                }
            }
            HirExprKind::Unary { operand, .. } => self.expr(operand),
            HirExprKind::Binary { left, right, .. } => {
                self.expr(left);
                self.expr(right);
            }
            HirExprKind::Assignment {
                target,
                operator,
                value,
            } => self.assignment(target, *operator, value),
            HirExprKind::Cast { expression, .. } => self.expr(expression),
            HirExprKind::Move(inner) => self.move_expression(inner, expression.span),
            HirExprKind::WeakUpgrade { weak } => match &weak.kind {
                HirExprKind::Local(id) if self.ownership_of(*id) == Some(OwnershipKind::Weak) => {
                    self.check_owned_source(*id, weak.span);
                }
                _ => self.expr(weak),
            },
        }
    }

    fn read_local_value(&mut self, id: LocalId, span: tegal_source::SourceSpan) {
        match self.state(id) {
            ValueState::Uninitialized => {
                self.error(
                    "TGL-E2022",
                    format!("use of possibly uninitialized local '{}'", self.name(id)),
                    span,
                );
            }
            ValueState::Moved => {
                self.error(
                    "TGL-E2024",
                    format!("use of moved local '{}'", self.name(id)),
                    span,
                );
            }
            ValueState::Initialized => {}
        }
        if let Some(kind) = self.borrow_kind_of(id) {
            let description = match kind {
                BorrowKind::Shared => "shared",
                BorrowKind::Exclusive => "mutable",
            };
            self.error(
                "TGL-E2026",
                format!(
                    "{description} borrow binding '{}' cannot be used as a value",
                    self.name(id)
                ),
                span,
            );
        }
        if let Some(previous) = self.active_borrows(id).first().copied() {
            self.error_related(
                "TGL-E2025",
                format!(
                    "cannot use '{}' as a value while it is borrowed",
                    self.name(id)
                ),
                span,
                "borrow declared here",
                previous.span,
            );
        }
    }

    fn read_receiver(&mut self, receiver: &HirExpr) {
        if let HirExprKind::Local(id) = receiver.kind {
            match self.ownership_of(id) {
                Some(OwnershipKind::Shared) => {
                    self.check_initialized_for_access(id, receiver.span);
                    return;
                }
                Some(OwnershipKind::Weak) => {
                    self.reject_owned_use(id, receiver.span);
                    return;
                }
                None => {}
            }
            if self.borrow_kind_of(id).is_some() {
                return;
            }
            self.check_initialized_for_access(id, receiver.span);
            if let Some(previous) = self.active_borrows(id).first().copied() {
                if previous.kind == BorrowKind::Exclusive {
                    self.error_related(
                        "TGL-E2025",
                        format!(
                            "cannot read a member of '{}' while it is mutably borrowed",
                            self.name(id)
                        ),
                        receiver.span,
                        "borrow declared here",
                        previous.span,
                    );
                }
            }
            return;
        }
        self.expr(receiver);
    }

    fn call_receiver(&mut self, receiver: &HirExpr) {
        if let HirExprKind::Local(id) = receiver.kind {
            if self.ownership_of(id).is_some() {
                self.reject_owned_use(id, receiver.span);
                return;
            }
            if let Some(kind) = self.borrow_kind_of(id) {
                if kind == BorrowKind::Shared {
                    self.error(
                        "TGL-E2025",
                        format!(
                            "cannot call a method through shared borrow binding '{}'",
                            self.name(id)
                        ),
                        receiver.span,
                    );
                }
                return;
            }
            self.check_initialized_for_access(id, receiver.span);
            if let Some(previous) = self.active_borrows(id).first().copied() {
                self.error_related(
                    "TGL-E2025",
                    format!(
                        "cannot call a method on '{}' while it is borrowed",
                        self.name(id)
                    ),
                    receiver.span,
                    "borrow declared here",
                    previous.span,
                );
            }
            return;
        }
        self.expr(receiver);
    }

    fn assignment(&mut self, target: &HirExpr, operator: AssignmentOperator, value: &HirExpr) {
        let simple = operator == AssignmentOperator::Assign;
        match &target.kind {
            HirExprKind::Local(id) => {
                if self.borrow_kind_of(*id).is_some() {
                    self.error(
                        "TGL-E2026",
                        format!("cannot assign to borrow binding '{}'", self.name(*id)),
                        target.span,
                    );
                    self.expr(value);
                } else if let Some(ownership) = self.ownership_of(*id) {
                    match ownership {
                        OwnershipKind::Weak => {
                            self.error(
                                "TGL-E2033",
                                format!(
                                    "cannot assign to weak reference binding '{}'",
                                    self.name(*id)
                                ),
                                target.span,
                            );
                            self.expr(value);
                        }
                        OwnershipKind::Shared => {
                            if !simple {
                                self.error(
                                    "TGL-E2033",
                                    "shared binding supports only simple '=' assignment".to_owned(),
                                    target.span,
                                );
                            }
                            match &value.kind {
                                HirExprKind::New { .. } => self.expr(value),
                                HirExprKind::Local(source) => {
                                    self.check_owned_source(*source, value.span);
                                }
                                _ => self.expr(value),
                            }
                        }
                    }
                } else {
                    if !simple {
                        self.read_local_value(*id, target.span);
                    }
                    if let Some(previous) = self.active_borrows(*id).first().copied() {
                        self.error_related(
                            "TGL-E2025",
                            format!("cannot assign to '{}' while it is borrowed", self.name(*id)),
                            target.span,
                            "borrow declared here",
                            previous.span,
                        );
                    }
                    self.expr(value);
                }
                self.set_state(*id, ValueState::Initialized);
            }
            HirExprKind::Field { receiver, .. } => {
                if let Some(receiver) = receiver {
                    self.mutated_receiver(receiver, target.span);
                }
                self.expr(value);
            }
            _ => {
                self.expr(target);
                self.expr(value);
            }
        }
    }

    fn mutated_receiver(&mut self, receiver: &HirExpr, span: tegal_source::SourceSpan) {
        let Some(root) = root_local(receiver) else {
            self.expr(receiver);
            return;
        };
        match self.ownership_of(root) {
            Some(OwnershipKind::Shared) => {
                self.check_initialized_for_access(root, span);
                return;
            }
            Some(OwnershipKind::Weak) => {
                self.reject_owned_use(root, span);
                return;
            }
            None => {}
        }
        if let Some(kind) = self.borrow_kind_of(root) {
            if kind == BorrowKind::Shared {
                self.error(
                    "TGL-E2025",
                    format!(
                        "cannot mutate through shared borrow binding '{}'",
                        self.name(root)
                    ),
                    span,
                );
            }
            if receiver_is_direct_local(receiver, root) {
                return;
            }
            self.expr(receiver);
            return;
        }
        if receiver_is_direct_local(receiver, root) {
            self.check_initialized_for_access(root, span);
            if let Some(previous) = self.active_borrows(root).first().copied() {
                self.error_related(
                    "TGL-E2025",
                    format!(
                        "cannot mutate a member of '{}' while it is borrowed",
                        self.name(root)
                    ),
                    span,
                    "borrow declared here",
                    previous.span,
                );
            }
            return;
        }
        self.expr(receiver);
        if let Some(previous) = self.active_borrows(root).first().copied() {
            self.error_related(
                "TGL-E2025",
                format!(
                    "cannot mutate a member of '{}' while it is borrowed",
                    self.name(root)
                ),
                span,
                "borrow declared here",
                previous.span,
            );
        }
    }

    fn check_initialized_for_access(&mut self, id: LocalId, span: tegal_source::SourceSpan) {
        match self.state(id) {
            ValueState::Uninitialized => self.error(
                "TGL-E2022",
                format!("use of possibly uninitialized local '{}'", self.name(id)),
                span,
            ),
            ValueState::Moved => self.error(
                "TGL-E2024",
                format!("use of moved local '{}'", self.name(id)),
                span,
            ),
            ValueState::Initialized => {}
        }
    }

    fn move_expression(&mut self, inner: &HirExpr, span: tegal_source::SourceSpan) {
        let HirExprKind::Local(id) = inner.kind else {
            self.expr(inner);
            self.error(
                "TGL-E2023",
                "move requires a local variable".to_owned(),
                span,
            );
            return;
        };
        if self.borrow_kind_of(id).is_some() {
            self.error(
                "TGL-E2026",
                format!("cannot move borrow binding '{}'", self.name(id)),
                span,
            );
            return;
        }
        if self.ownership_of(id).is_some() {
            self.reject_owned_use(id, span);
            return;
        }
        self.check_initialized_for_access(id, span);
        if let Some(previous) = self.active_borrows(id).first().copied() {
            self.error_related(
                "TGL-E2025",
                format!("cannot move '{}' while it is borrowed", self.name(id)),
                span,
                "borrow declared here",
                previous.span,
            );
        }
        self.set_state(id, ValueState::Moved);
    }
}

fn join_states(
    left: &HashMap<LocalId, ValueState>,
    right: &HashMap<LocalId, ValueState>,
) -> HashMap<LocalId, ValueState> {
    let mut joined = left.clone();
    for (id, right_state) in right {
        let left_state = left.get(id).copied().unwrap_or(ValueState::Initialized);
        joined.insert(*id, join_state(left_state, *right_state));
    }
    joined
}

fn join_state(left: ValueState, right: ValueState) -> ValueState {
    if left == right {
        left
    } else if left == ValueState::Moved || right == ValueState::Moved {
        ValueState::Moved
    } else {
        ValueState::Uninitialized
    }
}

fn root_local(expression: &HirExpr) -> Option<LocalId> {
    match &expression.kind {
        HirExprKind::Local(id) => Some(*id),
        HirExprKind::Field { receiver, .. } => receiver.as_deref().and_then(root_local),
        _ => None,
    }
}

fn receiver_is_direct_local(receiver: &HirExpr, root: LocalId) -> bool {
    matches!(receiver.kind, HirExprKind::Local(id) if id == root)
}

#[derive(Clone, Copy, Debug)]
struct CallSite {
    target: FunctionId,
    dispatched: bool,
}

#[derive(Default)]
struct BodySummary {
    direct_violation: bool,
    calls: Vec<CallSite>,
}

/// Builds the conservative dynamic-dispatch closure for each function: the
/// function itself plus every non-static, non-private instance method with the
/// same name declared in its owning type or in a declared subtype (ADR 0019).
fn build_dispatch_targets(unit: &HirUnit) -> HashMap<FunctionId, Vec<FunctionId>> {
    let mut ancestors: HashMap<TypeDefId, HashSet<TypeDefId>> = HashMap::new();
    for type_decl in &unit.types {
        let mut seen = HashSet::new();
        let mut pending = named_parents(type_decl);
        while let Some(current) = pending.pop() {
            if !seen.insert(current) {
                continue;
            }
            if let Some(parent) = unit.types.get(current.raw() as usize) {
                pending.extend(named_parents(parent));
            }
        }
        ancestors.insert(type_decl.id, seen);
    }

    let mut dispatch_targets: HashMap<FunctionId, Vec<FunctionId>> = HashMap::new();
    for function in &unit.functions {
        let mut targets = vec![function.id];
        let can_dispatch = !function.is_constructor
            && !function.is_static
            && function.visibility != MemberVisibility::Private;
        if can_dispatch {
            for type_decl in &unit.types {
                let related = type_decl.id == function.owner
                    || ancestors
                        .get(&type_decl.id)
                        .is_some_and(|set| set.contains(&function.owner));
                if !related {
                    continue;
                }
                for candidate_id in &type_decl.functions {
                    let Some(candidate) = unit.function(*candidate_id) else {
                        continue;
                    };
                    if candidate.id == function.id
                        || candidate.is_constructor
                        || candidate.is_static
                        || candidate.visibility == MemberVisibility::Private
                        || candidate.name != function.name
                    {
                        continue;
                    }
                    targets.push(candidate.id);
                }
            }
        }
        targets.sort_by_key(|id| id.raw());
        targets.dedup();
        dispatch_targets.insert(function.id, targets);
    }
    dispatch_targets
}

/// Collects effective concrete implementation IDs for every bodyless
/// abstract/interface declaration in `unit` (ADR 0023).
fn build_abstract_implementations(unit: &HirUnit) -> HashMap<FunctionId, Vec<FunctionId>> {
    let mut implementations = HashMap::new();
    for function in &unit.functions {
        if is_bodyless_abstract_method(function) {
            implementations.insert(function.id, concrete_implementations(unit, function));
        }
    }
    implementations
}

fn is_bodyless_abstract_method(function: &HirFunction) -> bool {
    function.is_abstract && function.body.is_none()
}

fn is_inferable_abstract_method(function: &HirFunction) -> bool {
    is_bodyless_abstract_method(function)
        && !function.is_static
        && !function.is_constructor
        && !function.is_unsafe
        && function.extern_symbol.is_none()
        && !function.is_no_heap
}

/// Resolves every effective concrete implementation of a bodyless
/// abstract/interface declaration by walking concrete classes assignable to the
/// declaration's owner through transitive `extends`/`implements`, then
/// resolving the effective method by name through the class chain (ADR 0023).
fn concrete_implementations(unit: &HirUnit, function: &HirFunction) -> Vec<FunctionId> {
    let mut implementations = Vec::new();
    if !is_bodyless_abstract_method(function) {
        return implementations;
    }
    let Some(owner) = unit.type_decl(function.owner) else {
        return implementations;
    };
    if !matches!(owner.kind, TypeDeclKind::Class | TypeDeclKind::Interface) {
        return implementations;
    }
    for type_decl in &unit.types {
        if type_decl.kind != TypeDeclKind::Class || type_decl.is_abstract {
            continue;
        }
        if !class_assignable_to(unit, type_decl.id, owner) {
            continue;
        }
        let Some(implementation) = effective_class_method(unit, type_decl.id, &function.name)
        else {
            continue;
        };
        if implementation.is_abstract || implementation.is_static || implementation.body.is_none() {
            continue;
        }
        implementations.push(implementation.id);
    }
    implementations.sort_by_key(|id| id.raw());
    implementations.dedup();
    implementations
}

fn class_assignable_to(unit: &HirUnit, class: TypeDefId, owner: &tegal_hir::HirType) -> bool {
    match owner.kind {
        TypeDeclKind::Class => class_chain(unit, class).contains(&owner.id),
        TypeDeclKind::Interface => {
            for class_id in class_chain(unit, class) {
                let Some(class_decl) = unit.type_decl(class_id) else {
                    continue;
                };
                if class_decl.kind != TypeDeclKind::Class {
                    continue;
                }
                for implemented in &class_decl.implements {
                    let Some(interface_id) = type_definition(implemented) else {
                        continue;
                    };
                    if interface_ancestors(unit, interface_id).contains(&owner.id) {
                        return true;
                    }
                }
            }
            false
        }
        TypeDeclKind::Struct | TypeDeclKind::Enum => false,
    }
}

fn class_chain(unit: &HirUnit, start: TypeDefId) -> Vec<TypeDefId> {
    let mut chain = Vec::new();
    let mut current = Some(start);
    while let Some(id) = current {
        if chain.contains(&id) {
            break;
        }
        chain.push(id);
        let Some(type_decl) = unit.type_decl(id) else {
            break;
        };
        current = if type_decl.kind == TypeDeclKind::Class {
            type_decl.extends.first().and_then(type_definition)
        } else {
            None
        };
    }
    chain
}

fn interface_ancestors(unit: &HirUnit, start: TypeDefId) -> Vec<TypeDefId> {
    let mut ancestors = Vec::new();
    let mut pending = vec![start];
    while let Some(id) = pending.pop() {
        if ancestors.contains(&id) {
            continue;
        }
        ancestors.push(id);
        let Some(type_decl) = unit.type_decl(id) else {
            continue;
        };
        if type_decl.kind == TypeDeclKind::Interface {
            for parent in type_decl.extends.iter().rev() {
                if let Some(parent_id) = type_definition(parent) {
                    pending.push(parent_id);
                }
            }
        }
    }
    ancestors
}

fn effective_class_method<'a>(
    unit: &'a HirUnit,
    class: TypeDefId,
    name: &str,
) -> Option<&'a HirFunction> {
    for current in class_chain(unit, class) {
        let Some(type_decl) = unit.type_decl(current) else {
            continue;
        };
        let mut effective = None;
        for function_id in &type_decl.functions {
            let Some(function) = unit.function(*function_id) else {
                continue;
            };
            if function.is_constructor || function.name != name {
                continue;
            }
            effective = Some(function);
            break;
        }
        let Some(function) = effective else {
            continue;
        };
        if current != class && function.visibility == MemberVisibility::Private {
            continue;
        }
        return Some(function);
    }
    None
}

/// Computes the set of functions proven not to allocate anywhere in their
/// transitive call graph (ADR 0019, ADR 0023). Explicit `@NoHeap` declarations
/// are trusted contracts; unannotated concrete methods and bodyless
/// abstract/interface declarations with effective concrete implementations are
/// inferred by a greatest fixed point, so pure recursion is accepted.
/// Constructors, `@Unsafe` methods, and declarations with no concrete
/// implementation are never inferred.
fn infer_no_heap(
    unit: &HirUnit,
    dispatch_targets: &HashMap<FunctionId, Vec<FunctionId>>,
    abstract_implementations: &HashMap<FunctionId, Vec<FunctionId>>,
) -> HashSet<FunctionId> {
    let mut summaries: HashMap<FunctionId, BodySummary> = HashMap::new();
    for function in &unit.functions {
        if let Some(body) = &function.body {
            let mut summary = BodySummary::default();
            summarize_block(body, &mut summary);
            summaries.insert(function.id, summary);
        }
    }

    let mut proven: HashSet<FunctionId> = unit
        .functions
        .iter()
        .filter(|function| function.is_no_heap)
        .map(|function| function.id)
        .collect();
    let mut inferred: HashSet<FunctionId> = unit
        .functions
        .iter()
        .filter(|function| {
            function.body.is_some()
                && !function.is_no_heap
                && !function.is_constructor
                && !function.is_unsafe
        })
        .map(|function| function.id)
        .collect();
    for function in &unit.functions {
        if !is_inferable_abstract_method(function) {
            continue;
        }
        let Some(implementations) = abstract_implementations.get(&function.id) else {
            continue;
        };
        if implementations.is_empty() {
            continue;
        }
        let summary = BodySummary {
            direct_violation: false,
            calls: implementations
                .iter()
                .map(|target| CallSite {
                    target: *target,
                    dispatched: false,
                })
                .collect(),
        };
        summaries.insert(function.id, summary);
        inferred.insert(function.id);
    }

    loop {
        let mut removed = Vec::new();
        for id in &inferred {
            let Some(summary) = summaries.get(id) else {
                removed.push(*id);
                continue;
            };
            if summary.direct_violation {
                removed.push(*id);
                continue;
            }
            let unproven = summary.calls.iter().any(|call| {
                let required = required_targets(
                    dispatch_targets,
                    abstract_implementations,
                    call.target,
                    call.dispatched,
                );
                required
                    .iter()
                    .any(|target| !proven.contains(target) && !inferred.contains(target))
            });
            if unproven {
                removed.push(*id);
            }
        }
        if removed.is_empty() {
            break;
        }
        for id in removed {
            inferred.remove(&id);
        }
    }
    proven.extend(inferred);
    proven
}

fn required_targets(
    dispatch_targets: &HashMap<FunctionId, Vec<FunctionId>>,
    abstract_implementations: &HashMap<FunctionId, Vec<FunctionId>>,
    target: FunctionId,
    dispatched: bool,
) -> Vec<FunctionId> {
    if let Some(implementations) = abstract_implementations.get(&target) {
        let mut required = Vec::with_capacity(implementations.len() + 1);
        required.push(target);
        required.extend(implementations.iter().copied());
        required.sort_by_key(|id| id.raw());
        required.dedup();
        return required;
    }
    if dispatched {
        dispatch_targets
            .get(&target)
            .cloned()
            .unwrap_or_else(|| vec![target])
    } else {
        vec![target]
    }
}

fn named_parents(type_decl: &tegal_hir::HirType) -> Vec<TypeDefId> {
    type_decl
        .extends
        .iter()
        .chain(type_decl.implements.iter())
        .filter_map(type_definition)
        .collect()
}

fn type_definition(ty: &Type) -> Option<TypeDefId> {
    match &ty.kind {
        TypeKind::Named {
            definition: Some(id),
            ..
        } => Some(*id),
        _ => None,
    }
}

fn summarize_block(block: &HirBlock, summary: &mut BodySummary) {
    for statement in &block.statements {
        summarize_statement(statement, summary);
    }
}

fn summarize_statement(statement: &HirStatement, summary: &mut BodySummary) {
    match statement {
        HirStatement::Block(block) => summarize_block(block, summary),
        HirStatement::Unsafe { .. } => summary.direct_violation = true,
        HirStatement::Local { initializer, .. } => {
            if let Some(initializer) = initializer {
                summarize_expr(initializer, summary);
            }
        }
        HirStatement::Expression { expression, .. } => summarize_expr(expression, summary),
        HirStatement::Return { value, .. } => {
            if let Some(value) = value {
                summarize_expr(value, summary);
            }
        }
        HirStatement::If {
            condition,
            then_branch,
            else_branch,
            ..
        } => {
            summarize_expr(condition, summary);
            summarize_statement(then_branch, summary);
            if let Some(else_branch) = else_branch {
                summarize_statement(else_branch, summary);
            }
        }
        HirStatement::While {
            condition, body, ..
        } => {
            summarize_expr(condition, summary);
            summarize_statement(body, summary);
        }
        HirStatement::Break { .. } | HirStatement::Continue { .. } | HirStatement::Empty { .. } => {
        }
    }
}

fn summarize_expr(expression: &HirExpr, summary: &mut BodySummary) {
    match &expression.kind {
        HirExprKind::Literal(_)
        | HirExprKind::Local(_)
        | HirExprKind::This
        | HirExprKind::Super
        | HirExprKind::EnumConstant { .. }
        | HirExprKind::Error => {}
        HirExprKind::Field { receiver, .. } => {
            if let Some(receiver) = receiver {
                summarize_expr(receiver, summary);
            }
        }
        HirExprKind::Call {
            target,
            receiver,
            arguments,
        } => {
            if let Some(receiver) = receiver {
                summarize_expr(receiver, summary);
            }
            match target {
                CallTarget::Function(id) => summary.calls.push(CallSite {
                    target: *id,
                    dispatched: receiver.is_some(),
                }),
                CallTarget::Builtin(_) => summary.direct_violation = true,
            }
            for argument in arguments {
                summarize_expr(argument, summary);
            }
        }
        HirExprKind::New { arguments, .. } | HirExprKind::SuperCall { arguments, .. } => {
            summary.direct_violation = true;
            for argument in arguments {
                summarize_expr(argument, summary);
            }
        }
        HirExprKind::Unary { operand, .. } => summarize_expr(operand, summary),
        HirExprKind::Binary { left, right, .. } => {
            summarize_expr(left, summary);
            summarize_expr(right, summary);
        }
        HirExprKind::Assignment { target, value, .. } => {
            summarize_expr(target, summary);
            summarize_expr(value, summary);
        }
        HirExprKind::Cast { expression, .. } => summarize_expr(expression, summary),
        HirExprKind::Move(inner) => summarize_expr(inner, summary),
        HirExprKind::WeakUpgrade { weak } => summarize_expr(weak, summary),
    }
}

fn verify_no_heap(
    unit: &HirUnit,
    function: &HirFunction,
    body: &HirBlock,
    proven_no_heap: &HashSet<FunctionId>,
    dispatch_targets: &HashMap<FunctionId, Vec<FunctionId>>,
    abstract_implementations: &HashMap<FunctionId, Vec<FunctionId>>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let mut verifier = NoHeapVerifier {
        unit,
        function,
        proven_no_heap,
        dispatch_targets,
        abstract_implementations,
        diagnostics,
    };
    verifier.block(body);
}

struct NoHeapVerifier<'a> {
    unit: &'a HirUnit,
    function: &'a HirFunction,
    proven_no_heap: &'a HashSet<FunctionId>,
    dispatch_targets: &'a HashMap<FunctionId, Vec<FunctionId>>,
    abstract_implementations: &'a HashMap<FunctionId, Vec<FunctionId>>,
    diagnostics: &'a mut Vec<Diagnostic>,
}

impl<'a> NoHeapVerifier<'a> {
    fn report(&mut self, message: String, span: tegal_source::SourceSpan) {
        let Ok(code) = DiagnosticCode::parse("TGL-E2027") else {
            return;
        };
        self.diagnostics
            .push(Diagnostic::new(code, Severity::Error, message).with_primary_span(span));
    }

    fn block(&mut self, block: &HirBlock) {
        for statement in &block.statements {
            self.statement(statement);
        }
    }

    fn statement(&mut self, statement: &HirStatement) {
        match statement {
            HirStatement::Block(block) => self.block(block),
            HirStatement::Unsafe { .. } => {
                self.report(
                    format!(
                        "unsafe block is not allowed in @NoHeap method '{}'",
                        self.function.name
                    ),
                    statement.span(),
                );
            }
            HirStatement::Local { initializer, .. } => {
                if let Some(initializer) = initializer {
                    self.expr(initializer);
                }
            }
            HirStatement::Expression { expression, .. } => self.expr(expression),
            HirStatement::Return { value, .. } => {
                if let Some(value) = value {
                    self.expr(value);
                }
            }
            HirStatement::If {
                condition,
                then_branch,
                else_branch,
                ..
            } => {
                self.expr(condition);
                self.statement(then_branch);
                if let Some(else_branch) = else_branch {
                    self.statement(else_branch);
                }
            }
            HirStatement::While {
                condition, body, ..
            } => {
                self.expr(condition);
                self.statement(body);
            }
            HirStatement::Break { .. }
            | HirStatement::Continue { .. }
            | HirStatement::Empty { .. } => {}
        }
    }

    fn expr(&mut self, expression: &HirExpr) {
        match &expression.kind {
            HirExprKind::Literal(_)
            | HirExprKind::Local(_)
            | HirExprKind::This
            | HirExprKind::Super
            | HirExprKind::EnumConstant { .. }
            | HirExprKind::Error => {}
            HirExprKind::Field { receiver, .. } => {
                if let Some(receiver) = receiver {
                    self.expr(receiver);
                }
            }
            HirExprKind::Call {
                target,
                receiver,
                arguments,
            } => {
                if let Some(receiver) = receiver {
                    self.expr(receiver);
                }
                match target {
                    CallTarget::Function(id) => {
                        let unproven: Vec<FunctionId> = required_targets(
                            self.dispatch_targets,
                            self.abstract_implementations,
                            *id,
                            receiver.is_some(),
                        )
                        .into_iter()
                        .filter(|target| !self.proven_no_heap.contains(target))
                        .collect();
                        if let Some(unproven_id) = unproven.first() {
                            let callee = self.unit.function(*unproven_id);
                            let name = callee.map_or_else(
                                || format!("function#{}", unproven_id.raw()),
                                |callee| callee.name.clone(),
                            );
                            self.report(
                                format!(
                                    "call to '{name}' from @NoHeap method '{}' is not proven no-heap",
                                    self.function.name
                                ),
                                expression.span,
                            );
                        }
                    }
                    CallTarget::Builtin(builtin) => {
                        self.report(
                            format!(
                                "call to builtin '{}' from @NoHeap method '{}' is not proven no-heap",
                                builtin.name(),
                                self.function.name
                            ),
                            expression.span,
                        );
                    }
                }
                for argument in arguments {
                    self.expr(argument);
                }
            }
            HirExprKind::New { .. } => {
                self.report(
                    format!(
                        "heap allocation with 'new' is not allowed in @NoHeap method '{}'",
                        self.function.name
                    ),
                    expression.span,
                );
            }
            HirExprKind::SuperCall { .. } => {
                self.report(
                    format!(
                        "constructor invocation is not allowed in @NoHeap method '{}'",
                        self.function.name
                    ),
                    expression.span,
                );
            }
            HirExprKind::Unary { operand, .. } => self.expr(operand),
            HirExprKind::Binary { left, right, .. } => {
                self.expr(left);
                self.expr(right);
            }
            HirExprKind::Assignment { target, value, .. } => {
                self.expr(target);
                self.expr(value);
            }
            HirExprKind::Cast { expression, .. } => self.expr(expression),
            HirExprKind::Move(inner) => self.expr(inner),
            HirExprKind::WeakUpgrade { weak } => self.expr(weak),
        }
    }
}
