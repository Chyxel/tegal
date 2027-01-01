//! Escape analysis and automatic stack placement for MIR object allocations.
//!
//! The analysis is deliberately conservative and operating on typed MIR:
//!
//! - A function parameter is marked escaping when its reference value is
//!   stored into a field or global, returned, or passed to a callee position
//!   that itself escapes. Parameter summaries are computed to a fixed point
//!   over the whole unit (including constructors and synthetic dispatchers).
//! - A `NewObject` allocation is eligible for stack placement when the
//!   allocated reference is only copied between locals, dereferenced for field
//!   loads/stores, checked for null, compared, or passed to parameter
//!   positions whose summaries do not escape. Allocations in blocks that may
//!   execute more than once per call (blocks on a control-flow cycle) remain
//!   on the heap because a frame slot is reserved once per invocation.
//!
//! Stack placement does not change source-level semantics: selected
//! allocations zero-initialize a frame slot with the same header and field
//! layout as a heap object. References that could outlive the frame remain
//! heap allocations through `tegal_alloc`.
//!
//! The pass also validates deterministic `FreeObject` markers that lowering
//! emits at every lexical scope exit of an explicit `heap` declaration. A
//! marker is kept only when the allocation cannot escape the function and
//! every local that may alias it stays inside the allocation's lexical scope;
//! all other markers are removed (the object is never freed). Functions that
//! take the address of a reference-typed local or perform reference-typed
//! indirect operations conservatively treat all references as escaping, so
//! explicit `heap` objects there are never freed and leak in this slice
//! (ADR 0022).
//!
//! `DropObject` markers are kept only when the allocation cannot escape and
//! every destructor in the allocation's chain has a receiver parameter
//! (`this`, position zero) that does not escape according to the same
//! interprocedural summaries; a destructor that may publish its receiver
//! removes destruction and release for the allocation (ADR 0035).

use crate::{
    MirCallee, MirFunction, MirInstruction, MirLocalId, MirObjectStorage, MirTerminator, MirType,
    MirUnit,
};
use tegal_diagnostics::Diagnostic;

/// Assigns stack, inline, or heap storage to every `NewObject` instruction in
/// `unit` and returns diagnostics for explicit storage requests that cannot be
/// honored (`TGL-E2030`).
pub(crate) fn assign_object_storage(unit: &mut MirUnit) -> Vec<Diagnostic> {
    let summaries = parameter_escape_summaries(unit);
    let mut diagnostics = Vec::new();
    validate_shared_allocations(unit, &summaries, &mut diagnostics);
    for function in &mut unit.functions {
        classify_function(function, &summaries, &mut diagnostics);
    }
    diagnostics
}

/// Rejects a `shared` allocation whose constructor could leak `this`
/// (ADR 0021). Constructors are instance functions whose first parameter is
/// `this`; the interprocedural parameter summaries already report whether a
/// parameter is stored into a field/global, passed to an escaping parameter,
/// or returned. A leaked `this` would outlive the automatic release of the
/// `shared` binding and become a dangling reference.
fn validate_shared_allocations(
    unit: &MirUnit,
    summaries: &[Vec<bool>],
    diagnostics: &mut Vec<Diagnostic>,
) {
    for function in &unit.functions {
        for block in &function.blocks {
            for (index, instruction) in block.instructions.iter().enumerate() {
                let MirInstruction::NewSharedObject { dest, span, .. } = instruction else {
                    continue;
                };
                let Some(MirInstruction::Call {
                    callee: MirCallee::Function(callee),
                    arguments,
                    ..
                }) = block.instructions.get(index + 1)
                else {
                    continue;
                };
                if arguments.first() != Some(dest) {
                    continue;
                }
                let escapes = summaries
                    .get(callee.raw() as usize)
                    .and_then(|summary| summary.first())
                    .copied()
                    .unwrap_or(true);
                if escapes {
                    if let Some(diagnostic) = crate::make_diagnostic(
                        "TGL-E2032",
                        "constructor of a 'shared' allocation may let 'this' escape; a 'shared' object is released automatically when its binding scope exits"
                            .to_owned(),
                        Some(*span),
                    ) {
                        diagnostics.push(diagnostic);
                    }
                }
            }
        }
    }
}

fn is_reference(function: &MirFunction, local: MirLocalId) -> bool {
    function
        .locals
        .get(local.raw() as usize)
        .is_some_and(|local| local.ty == MirType::Reference)
}

/// Whether passing an argument at `position` to `callee` may let the argument
/// value escape. Unknown callees, external C ABI functions, and missing
/// summaries count as escaping (ADR 0035).
fn callee_parameter_escapes(callee: MirCallee, position: usize, summaries: &[Vec<bool>]) -> bool {
    match callee {
        MirCallee::Function(function) => summaries
            .get(function.raw() as usize)
            .and_then(|summary| summary.get(position))
            .copied()
            .unwrap_or(true),
        MirCallee::External(_) => true,
    }
}

/// Whether `function` performs a raw-pointer operation on an object reference
/// (taking the address of a reference local, taking the address of an instance
/// or static field, loading a reference through a pointer, or storing a
/// reference through a pointer; ADR 0022, ADR 0027, ADR 0030). Raw pointers are
/// an `unsafe` boundary, so the analysis conservatively assumes that every
/// reference in such a function may escape through the pointer.
fn uses_reference_pointer(function: &MirFunction) -> bool {
    function.blocks.iter().any(|block| {
        block
            .instructions
            .iter()
            .any(|instruction| match instruction {
                MirInstruction::AddressOfLocal { local, .. } => is_reference(function, *local),
                MirInstruction::FieldAddress { .. } | MirInstruction::GlobalAddress { .. } => true,
                MirInstruction::LoadIndirect { dest, .. } => is_reference(function, *dest),
                MirInstruction::StoreIndirect { value, .. } => is_reference(function, *value),
                _ => false,
            })
    })
}

fn parameter_escape_summaries(unit: &MirUnit) -> Vec<Vec<bool>> {
    let mut summaries = vec![Vec::new(); unit.functions.len()];
    for function in &unit.functions {
        if let Some(slot) = summaries.get_mut(function.id.raw() as usize) {
            *slot = vec![false; function.parameters.len()];
        }
    }
    let aliases = unit
        .functions
        .iter()
        .map(parameter_aliases)
        .collect::<Vec<_>>();

    let mut changed = true;
    while changed {
        changed = false;
        for (index, function) in unit.functions.iter().enumerate() {
            let escaping = escaping_parameters(function, &aliases[index], &summaries);
            let Some(summary) = summaries.get_mut(function.id.raw() as usize) else {
                continue;
            };
            for (position, escapes) in escaping.into_iter().enumerate() {
                if escapes {
                    if let Some(flag) = summary.get_mut(position) {
                        if !*flag {
                            *flag = true;
                            changed = true;
                        }
                    }
                }
            }
        }
    }
    summaries
}

/// For each local, the parameter positions whose reference value it may hold.
fn parameter_aliases(function: &MirFunction) -> Vec<Vec<bool>> {
    let parameter_count = function.parameters.len();
    let mut aliases = vec![vec![false; parameter_count]; function.locals.len()];
    for (position, parameter) in function.parameters.iter().enumerate() {
        if let Some(row) = aliases.get_mut(parameter.raw() as usize) {
            row[position] = true;
        }
    }

    let mut changed = true;
    while changed {
        changed = false;
        for block in &function.blocks {
            for instruction in &block.instructions {
                let (target, source) = match instruction {
                    MirInstruction::Copy { dest, source, .. }
                    | MirInstruction::Cast { dest, source, .. }
                        if is_reference(function, *dest) && is_reference(function, *source) =>
                    {
                        (*dest, *source)
                    }
                    // A reference field may point back to its owner, so a
                    // loaded reference may alias the receiver.
                    MirInstruction::LoadField { dest, object, .. }
                        if is_reference(function, *dest) && is_reference(function, *object) =>
                    {
                        (*dest, *object)
                    }
                    _ => continue,
                };
                let Some(source_row) = aliases.get(source.raw() as usize).cloned() else {
                    continue;
                };
                let Some(target_row) = aliases.get_mut(target.raw() as usize) else {
                    continue;
                };
                for (position, aliased) in source_row.into_iter().enumerate() {
                    if aliased && !target_row[position] {
                        target_row[position] = true;
                        changed = true;
                    }
                }
            }
        }
    }
    aliases
}

fn escaping_parameters(
    function: &MirFunction,
    aliases: &[Vec<bool>],
    summaries: &[Vec<bool>],
) -> Vec<bool> {
    let count = function.parameters.len();
    if uses_reference_pointer(function) {
        return vec![true; count];
    }
    let mut escaping = vec![false; count];

    for block in &function.blocks {
        for instruction in &block.instructions {
            match instruction {
                MirInstruction::StoreField { value, .. }
                | MirInstruction::StoreGlobal { value, .. }
                    if is_reference(function, *value) =>
                {
                    mark_escapes(aliases, *value, &mut escaping);
                }
                MirInstruction::Call {
                    callee, arguments, ..
                } => {
                    for (position, argument) in arguments.iter().enumerate() {
                        if !is_reference(function, *argument) {
                            continue;
                        }
                        if callee_parameter_escapes(*callee, position, summaries) {
                            mark_escapes(aliases, *argument, &mut escaping);
                        }
                    }
                }
                _ => {}
            }
        }
        if let MirTerminator::Return {
            value: Some(value), ..
        } = &block.terminator
        {
            if is_reference(function, *value) {
                mark_escapes(aliases, *value, &mut escaping);
            }
        }
    }
    escaping
}

fn mark_escapes(aliases: &[Vec<bool>], local: MirLocalId, escaping: &mut [bool]) {
    let Some(row) = aliases.get(local.raw() as usize) else {
        return;
    };
    for (position, aliased) in row.iter().enumerate() {
        if *aliased {
            if let Some(flag) = escaping.get_mut(position) {
                *flag = true;
            }
        }
    }
}

/// Whether any `DropObject` marker that targets a local aliasing the
/// allocation invokes a destructor whose receiver parameter (`this`, position
/// zero) may escape the destructor (ADR 0035). Every class in the destructor
/// chain has its own marker, so any escaping destructor disqualifies the whole
/// chain. Unknown and external destructors count as escaping.
fn destructor_receiver_escapes(
    function: &MirFunction,
    aliases: &[bool],
    summaries: &[Vec<bool>],
) -> bool {
    for block in &function.blocks {
        for instruction in &block.instructions {
            let MirInstruction::DropObject {
                object, destructor, ..
            } = instruction
            else {
                continue;
            };
            if !aliases.get(object.raw() as usize).copied().unwrap_or(true) {
                continue;
            }
            if callee_parameter_escapes(*destructor, 0, summaries) {
                return true;
            }
        }
    }
    false
}

fn classify_function(
    function: &mut MirFunction,
    summaries: &[Vec<bool>],
    diagnostics: &mut Vec<Diagnostic>,
) {
    let cyclic = cyclic_blocks(function);
    let mut stack_sites = Vec::new();
    let mut violations = Vec::new();
    let mut freeable = Vec::new();
    let mut droppable = vec![false; function.locals.len()];
    for (block_index, block) in function.blocks.iter().enumerate() {
        let block_cyclic = cyclic.get(block_index).copied().unwrap_or(true);
        for (instruction_index, instruction) in block.instructions.iter().enumerate() {
            let MirInstruction::NewObject {
                dest,
                storage,
                pinned,
                span,
                ..
            } = instruction
            else {
                continue;
            };
            let aliases = allocation_aliases(function, *dest);
            let escapes = aliases_escape(function, &aliases, summaries);
            let escaping_destructor = destructor_receiver_escapes(function, &aliases, summaries);
            let confined = aliases_confined(function, *dest, &aliases);
            if let Some(slot) = droppable.get_mut(dest.raw() as usize) {
                *slot = !escapes && !escaping_destructor && confined;
            }
            if *pinned {
                if matches!(storage, MirObjectStorage::Stack | MirObjectStorage::Inline)
                    && (block_cyclic || escapes || escaping_destructor)
                {
                    violations.push((*storage, *span, block_cyclic, escapes, escaping_destructor));
                }
                if *storage == MirObjectStorage::Heap
                    && !escapes
                    && !escaping_destructor
                    && confined
                {
                    freeable.push(*dest);
                }
                continue;
            }
            if *storage != MirObjectStorage::Heap || block_cyclic || escapes || escaping_destructor
            {
                continue;
            }
            stack_sites.push((block_index, instruction_index));
        }
    }
    for (block_index, instruction_index) in stack_sites {
        if let MirInstruction::NewObject { storage, .. } =
            &mut function.blocks[block_index].instructions[instruction_index]
        {
            *storage = MirObjectStorage::Stack;
        }
    }
    // Lowering emits `DropObject` markers for allocations whose class declares
    // a destructor and `FreeObject` markers at every lexical scope exit of an
    // explicit `heap` declaration. Only allocations that stay confined to the
    // function and to their declaring scope may actually be destroyed or
    // released; everything else is left to the conservative no-destruction
    // path.
    for block in &mut function.blocks {
        block.instructions.retain(|instruction| match instruction {
            MirInstruction::DropObject { object, .. } => droppable
                .get(object.raw() as usize)
                .copied()
                .unwrap_or(false),
            MirInstruction::FreeObject { object, .. } => freeable.contains(object),
            _ => true,
        });
    }
    for (storage, span, cyclic, escapes, escaping_destructor) in violations {
        let keyword = storage.mnemonic();
        let reason = if escaping_destructor {
            "has a destructor that may let 'this' escape"
        } else if !escapes && cyclic {
            "is allocated in a block that may execute more than once"
        } else {
            "escapes the declaring function"
        };
        if let Some(diagnostic) = crate::make_diagnostic(
            "TGL-E2030",
            format!("object with explicit '{keyword}' storage {reason}"),
            Some(span),
        ) {
            diagnostics.push(diagnostic);
        }
    }
}

/// Marks basic blocks that sit on a control-flow cycle, including self-loops.
fn cyclic_blocks(function: &MirFunction) -> Vec<bool> {
    let count = function.blocks.len();
    let mut successors = vec![Vec::new(); count];
    for (index, block) in function.blocks.iter().enumerate() {
        let targets = match &block.terminator {
            MirTerminator::Jump { target, .. } => vec![*target],
            MirTerminator::Branch {
                then_block,
                else_block,
                ..
            } => vec![*then_block, *else_block],
            MirTerminator::Return { .. } | MirTerminator::Trap { .. } => Vec::new(),
        };
        for target in targets {
            let raw = target.raw() as usize;
            if raw < count {
                successors[index].push(raw);
            }
        }
    }

    let mut cyclic = vec![false; count];
    for start in 0..count {
        for &next in &successors[start] {
            if next == start || reaches(&successors, next, start) {
                cyclic[start] = true;
                break;
            }
        }
    }
    cyclic
}

fn reaches(successors: &[Vec<usize>], start: usize, target: usize) -> bool {
    let mut visited = vec![false; successors.len()];
    let mut stack = vec![start];
    while let Some(current) = stack.pop() {
        if current == target {
            return true;
        }
        if visited.get(current).copied().unwrap_or(true) {
            continue;
        }
        if let Some(slot) = visited.get_mut(current) {
            *slot = true;
        }
        if let Some(next) = successors.get(current) {
            stack.extend(next.iter().copied());
        }
    }
    false
}

/// For each local, whether it may hold the same reference as `allocation`.
/// The closure follows reference-typed copies, casts, and reference field
/// loads (a loaded reference field may point back to the object).
fn allocation_aliases(function: &MirFunction, allocation: MirLocalId) -> Vec<bool> {
    let mut aliases = vec![false; function.locals.len()];
    let Some(slot) = aliases.get_mut(allocation.raw() as usize) else {
        return aliases;
    };
    *slot = true;

    let mut changed = true;
    while changed {
        changed = false;
        for block in &function.blocks {
            for instruction in &block.instructions {
                let (target, source) = match instruction {
                    MirInstruction::Copy { dest, source, .. }
                    | MirInstruction::Cast { dest, source, .. }
                        if is_reference(function, *dest) && is_reference(function, *source) =>
                    {
                        (*dest, *source)
                    }
                    MirInstruction::LoadField { dest, object, .. }
                        if is_reference(function, *dest) && is_reference(function, *object) =>
                    {
                        (*dest, *object)
                    }
                    _ => continue,
                };
                if aliases.get(source.raw() as usize).copied().unwrap_or(false) {
                    if let Some(target_slot) = aliases.get_mut(target.raw() as usize) {
                        if !*target_slot {
                            *target_slot = true;
                            changed = true;
                        }
                    }
                }
            }
        }
    }
    aliases
}

/// Whether any reference that may alias the allocation escapes the function:
/// stored into a field or global, passed to an escaping parameter position, or
/// returned.
fn aliases_escape(function: &MirFunction, aliases: &[bool], summaries: &[Vec<bool>]) -> bool {
    if uses_reference_pointer(function) {
        return true;
    }
    for block in &function.blocks {
        for instruction in &block.instructions {
            match instruction {
                MirInstruction::StoreField { value, .. }
                | MirInstruction::StoreGlobal { value, .. }
                    if is_reference(function, *value) =>
                {
                    if aliases.get(value.raw() as usize).copied().unwrap_or(false) {
                        return true;
                    }
                }
                MirInstruction::Call {
                    callee, arguments, ..
                } => {
                    for (position, argument) in arguments.iter().enumerate() {
                        if !is_reference(function, *argument)
                            || !aliases
                                .get(argument.raw() as usize)
                                .copied()
                                .unwrap_or(false)
                        {
                            continue;
                        }
                        if callee_parameter_escapes(*callee, position, summaries) {
                            return true;
                        }
                    }
                }
                _ => {}
            }
        }
        if let MirTerminator::Return {
            value: Some(value), ..
        } = &block.terminator
        {
            if is_reference(function, *value)
                && aliases.get(value.raw() as usize).copied().unwrap_or(false)
            {
                return true;
            }
        }
    }
    false
}

/// Whether every local that may alias `allocation` lives in the allocation's
/// lexical scope or a nested scope. A reference copied into an outer-scope
/// local could outlive the allocation's scope exit and must stay unfreed.
fn aliases_confined(function: &MirFunction, allocation: MirLocalId, aliases: &[bool]) -> bool {
    let Some(scope) = function.local(allocation).map(|local| local.scope) else {
        return false;
    };
    for (index, aliased) in aliases.iter().enumerate() {
        if !*aliased {
            continue;
        }
        let Some(local) = function.locals.get(index) else {
            return false;
        };
        if !function.scope_within(local.scope, scope) {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::{assign_object_storage, parameter_escape_summaries};
    use crate::{
        MirBlock, MirBlockId, MirCallee, MirExternalFunction, MirExternalFunctionId, MirFunction,
        MirFunctionId, MirInstruction, MirLocal, MirLocalId, MirObjectStorage, MirTerminator,
        MirType, MirUnit,
    };
    use tegal_source::{FileId, SourceSpan};

    fn span() -> SourceSpan {
        SourceSpan::new(FileId::new(0), 0, 1).expect("valid test span")
    }

    fn destructor_function() -> MirFunction {
        let span = span();
        MirFunction {
            id: MirFunctionId::new(1),
            symbol: "tegal_fn_1".to_owned(),
            name: "Box.drop".to_owned(),
            exported: false,
            parameters: vec![MirLocalId::new(0)],
            locals: vec![MirLocal {
                id: MirLocalId::new(0),
                name: Some("this".to_owned()),
                ty: MirType::Reference,
                scope: 0,
            }],
            scope_parents: vec![0],
            return_type: MirType::Void,
            blocks: vec![MirBlock {
                id: MirBlockId::new(0),
                instructions: Vec::new(),
                terminator: MirTerminator::Return { value: None, span },
            }],
            span,
        }
    }

    fn allocation_unit(destructor: MirCallee, storage: MirObjectStorage, pinned: bool) -> MirUnit {
        let span = span();
        let function = MirFunction {
            id: MirFunctionId::new(0),
            symbol: "tegal_fn_0".to_owned(),
            name: "Main.main".to_owned(),
            exported: false,
            parameters: Vec::new(),
            locals: vec![MirLocal {
                id: MirLocalId::new(0),
                name: Some("box".to_owned()),
                ty: MirType::Reference,
                scope: 0,
            }],
            scope_parents: vec![0],
            return_type: MirType::Void,
            blocks: vec![MirBlock {
                id: MirBlockId::new(0),
                instructions: vec![
                    MirInstruction::NewObject {
                        dest: MirLocalId::new(0),
                        type_id: 1,
                        size: 8,
                        storage,
                        pinned,
                        span,
                    },
                    MirInstruction::DropObject {
                        object: MirLocalId::new(0),
                        destructor,
                        span,
                    },
                    MirInstruction::FreeObject {
                        object: MirLocalId::new(0),
                        span,
                    },
                ],
                terminator: MirTerminator::Return { value: None, span },
            }],
            span,
        };
        MirUnit {
            globals: Vec::new(),
            externals: vec![MirExternalFunction {
                id: MirExternalFunctionId::new(0),
                symbol: "external_release".to_owned(),
                name: "Native.external_release".to_owned(),
                parameters: vec![MirType::Reference],
                return_type: MirType::Void,
                span,
            }],
            functions: vec![function, destructor_function()],
        }
    }

    fn marker_counts(unit: &MirUnit) -> (usize, usize) {
        let main = &unit.functions[0];
        let drops = main
            .blocks
            .iter()
            .flat_map(|block| &block.instructions)
            .filter(|instruction| matches!(instruction, MirInstruction::DropObject { .. }))
            .count();
        let frees = main
            .blocks
            .iter()
            .flat_map(|block| &block.instructions)
            .filter(|instruction| matches!(instruction, MirInstruction::FreeObject { .. }))
            .count();
        (drops, frees)
    }

    #[test]
    fn unresolved_destructor_function_counts_as_escaping() {
        let mut unit = allocation_unit(
            MirCallee::Function(MirFunctionId::new(9)),
            MirObjectStorage::Heap,
            true,
        );
        let diagnostics = assign_object_storage(&mut unit);
        assert!(diagnostics.is_empty(), "pinned heap must not be rejected");
        assert_eq!(marker_counts(&unit), (0, 0));
    }

    #[test]
    fn external_destructor_counts_as_escaping() {
        let mut unit = allocation_unit(
            MirCallee::External(MirExternalFunctionId::new(0)),
            MirObjectStorage::Heap,
            true,
        );
        let diagnostics = assign_object_storage(&mut unit);
        assert!(diagnostics.is_empty(), "pinned heap must not be rejected");
        assert_eq!(marker_counts(&unit), (0, 0));
    }

    #[test]
    fn unresolved_destructor_rejects_pinned_frame_storage() {
        let mut unit = allocation_unit(
            MirCallee::Function(MirFunctionId::new(9)),
            MirObjectStorage::Stack,
            true,
        );
        let diagnostics = assign_object_storage(&mut unit);
        assert!(
            diagnostics.iter().any(|diagnostic| {
                diagnostic.code().as_str() == "TGL-E2030"
                    && diagnostic.message().contains("destructor")
            }),
            "expected destructive TGL-E2030 in {:?}",
            diagnostics
                .iter()
                .map(|diagnostic| (diagnostic.code().as_str(), diagnostic.message()))
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn confined_destructor_keeps_drop_and_free() {
        let mut unit = allocation_unit(
            MirCallee::Function(MirFunctionId::new(1)),
            MirObjectStorage::Heap,
            true,
        );
        let diagnostics = assign_object_storage(&mut unit);
        assert!(diagnostics.is_empty());
        assert_eq!(marker_counts(&unit), (1, 1));
    }

    #[test]
    fn reference_argument_passed_to_external_callee_escapes() {
        let span = span();
        let function = MirFunction {
            id: MirFunctionId::new(0),
            symbol: "tegal_fn_0".to_owned(),
            name: "Native.forward".to_owned(),
            exported: false,
            parameters: vec![MirLocalId::new(0)],
            locals: vec![MirLocal {
                id: MirLocalId::new(0),
                name: Some("box".to_owned()),
                ty: MirType::Reference,
                scope: 0,
            }],
            scope_parents: vec![0],
            return_type: MirType::Void,
            blocks: vec![MirBlock {
                id: MirBlockId::new(0),
                instructions: vec![MirInstruction::Call {
                    dest: None,
                    callee: MirCallee::External(MirExternalFunctionId::new(0)),
                    arguments: vec![MirLocalId::new(0)],
                    span,
                }],
                terminator: MirTerminator::Return { value: None, span },
            }],
            span,
        };
        let unit = MirUnit {
            globals: Vec::new(),
            externals: vec![MirExternalFunction {
                id: MirExternalFunctionId::new(0),
                symbol: "external_release".to_owned(),
                name: "Native.external_release".to_owned(),
                parameters: vec![MirType::Reference],
                return_type: MirType::Void,
                span,
            }],
            functions: vec![function],
        };
        let summaries = parameter_escape_summaries(&unit);
        assert_eq!(summaries[0], vec![true]);
    }
}
