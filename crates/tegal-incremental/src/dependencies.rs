//! Direct dependencies between definitions (ADR 0039).
//!
//! An edge means that type checked HIR mentions the target. Signature and body
//! uses are not yet separated, and implicit uses such as destructor calls are
//! not recorded, so the graph alone cannot justify reusing a result.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use tegal_hir::identity::{DefPath, DefinitionRef, DefinitionTable, IdentityError};
use tegal_hir::{
    CallTarget, HirBlock, HirExpr, HirExprKind, HirStatement, HirUnit, Type, TypeDefId, TypeKind,
};

/// Each definition's direct dependencies, in deterministic order.
pub type DependencyGraph = BTreeMap<DefPath, BTreeSet<DefPath>>;

/// Builds the graph for a unit that type checked without errors.
///
/// # Errors
///
/// Returns [`IdentityError`] if definitions cannot be named, or a reference
/// points to a definition that is not in the unit.
pub fn dependency_graph(unit: &HirUnit) -> Result<DependencyGraph, IdentityError> {
    let table = DefinitionTable::build(unit)?;
    let mut collector = Collector::default();
    for (path, definition) in table.iter() {
        collector.paths.insert(key(definition), path.clone());
    }
    let mut graph = DependencyGraph::new();
    for (path, definition) in table.iter() {
        collector.found.clear();
        match definition {
            DefinitionRef::Type(id) => {
                let declaration = unit.type_decl(id).ok_or(IdentityError::Dangling)?;
                for ty in declaration.extends.iter().chain(&declaration.implements) {
                    collector.ty(ty);
                }
            }
            DefinitionRef::Field(id) => {
                let field = unit.field(id).ok_or(IdentityError::Dangling)?;
                collector.type_def(field.owner);
                collector.ty(&field.ty);
                if let Some(initializer) = &field.initializer {
                    collector.expression(initializer);
                }
            }
            DefinitionRef::Function(id) => {
                let function = unit.function(id).ok_or(IdentityError::Dangling)?;
                collector.type_def(function.owner);
                collector.ty(&function.return_type);
                for parameter in &function.parameters {
                    collector.ty(&parameter.ty);
                }
                if let Some(body) = &function.body {
                    collector.block(body);
                }
            }
        }
        let mut dependencies = BTreeSet::new();
        for reference in &collector.found {
            let target = collector.paths.get(reference);
            let target = target.ok_or(IdentityError::Dangling)?;
            if target != path {
                dependencies.insert(target.clone());
            }
        }
        graph.insert(path.clone(), dependencies);
    }
    Ok(graph)
}

/// A hashable form of [`DefinitionRef`]: the kind and the raw ID.
type Key = (u8, u32);

fn key(definition: DefinitionRef) -> Key {
    match definition {
        DefinitionRef::Type(id) => (0, id.raw()),
        DefinitionRef::Field(id) => (1, id.raw()),
        DefinitionRef::Function(id) => (2, id.raw()),
    }
}

#[derive(Default)]
struct Collector {
    paths: HashMap<Key, DefPath>,
    found: Vec<Key>,
}

impl Collector {
    fn type_def(&mut self, id: TypeDefId) {
        self.found.push(key(DefinitionRef::Type(id)));
    }

    fn ty(&mut self, ty: &Type) {
        match &ty.kind {
            TypeKind::Named {
                definition,
                arguments,
                ..
            } => {
                if let Some(id) = definition {
                    self.type_def(*id);
                }
                for argument in arguments {
                    self.ty(argument);
                }
            }
            TypeKind::Pointer { target, .. } => self.ty(target),
            TypeKind::Primitive(_) | TypeKind::Null | TypeKind::Error => {}
        }
    }

    fn block(&mut self, block: &HirBlock) {
        for statement in &block.statements {
            self.statement(statement);
        }
    }

    // Both matches are exhaustive on purpose: a new HIR node must not compile
    // until its dependencies are handled here.
    fn statement(&mut self, statement: &HirStatement) {
        match statement {
            HirStatement::Block(block) | HirStatement::Unsafe { block, .. } => self.block(block),
            HirStatement::Local {
                local, initializer, ..
            } => {
                self.ty(&local.ty);
                if let Some(initializer) = initializer {
                    self.expression(initializer);
                }
            }
            HirStatement::Expression { expression, .. } => self.expression(expression),
            HirStatement::Return { value, .. } => {
                if let Some(value) = value {
                    self.expression(value);
                }
            }
            HirStatement::If {
                condition,
                then_branch,
                else_branch,
                ..
            } => {
                self.expression(condition);
                self.statement(then_branch);
                if let Some(else_branch) = else_branch {
                    self.statement(else_branch);
                }
            }
            HirStatement::While {
                condition, body, ..
            } => {
                self.expression(condition);
                self.statement(body);
            }
            HirStatement::Break { .. }
            | HirStatement::Continue { .. }
            | HirStatement::Empty { .. } => {}
        }
    }

    fn expression(&mut self, expression: &HirExpr) {
        self.ty(&expression.ty);
        match &expression.kind {
            HirExprKind::Literal(_)
            | HirExprKind::Local(_)
            | HirExprKind::This
            | HirExprKind::Super
            | HirExprKind::Error => {}
            HirExprKind::Field { receiver, field } => {
                self.found.push(key(DefinitionRef::Field(*field)));
                if let Some(receiver) = receiver {
                    self.expression(receiver);
                }
            }
            HirExprKind::Call {
                target,
                receiver,
                arguments,
            } => {
                if let CallTarget::Function(id) = target {
                    self.found.push(key(DefinitionRef::Function(*id)));
                }
                if let Some(receiver) = receiver {
                    self.expression(receiver);
                }
                for argument in arguments {
                    self.expression(argument);
                }
            }
            HirExprKind::New {
                type_def,
                arguments,
            } => {
                self.type_def(*type_def);
                // `New` does not name its constructor, so look it up by path.
                let constructor = self.constructor_of(*type_def);
                self.found.extend(constructor);
                for argument in arguments {
                    self.expression(argument);
                }
            }
            HirExprKind::SuperCall {
                type_def,
                constructor,
                arguments,
            } => {
                self.type_def(*type_def);
                if let Some(id) = constructor {
                    self.found.push(key(DefinitionRef::Function(*id)));
                }
                for argument in arguments {
                    self.expression(argument);
                }
            }
            HirExprKind::EnumConstant { type_def, .. } => self.type_def(*type_def),
            HirExprKind::Unary { operand, .. } => self.expression(operand),
            HirExprKind::Binary { left, right, .. } => {
                self.expression(left);
                self.expression(right);
            }
            HirExprKind::Assignment { target, value, .. } => {
                self.expression(target);
                self.expression(value);
            }
            HirExprKind::Cast {
                expression: inner,
                ty,
            } => {
                self.ty(ty);
                self.expression(inner);
            }
            HirExprKind::Move(inner) | HirExprKind::WeakUpgrade { weak: inner } => {
                self.expression(inner);
            }
        }
    }

    fn constructor_of(&self, id: TypeDefId) -> Option<Key> {
        let owner = self.paths.get(&key(DefinitionRef::Type(id)))?;
        let wanted = DefPath {
            member: Some(tegal_hir::identity::MemberPath::Constructor),
            ..owner.clone()
        };
        self.paths
            .iter()
            .find_map(|(key, path)| (*path == wanted).then_some(*key))
    }
}
