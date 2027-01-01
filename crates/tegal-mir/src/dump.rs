//! Deterministic textual descriptions of MIR.
//!
//! The dump is intended for tests and debugging. It includes typed IDs and
//! types but omits source spans so output is stable across formatting-only
//! changes.

use std::fmt::Write as _;

use crate::{MirBlock, MirCallee, MirConst, MirFunction, MirInstruction, MirTerminator, MirUnit};

/// Returns a deterministic textual description of `unit`.
#[must_use]
pub fn unit(unit: &MirUnit) -> String {
    let mut out = String::from("mir\n");
    for global in &unit.globals {
        if global.extern_symbol.is_some() {
            let _ = writeln!(
                out,
                "  global #{} {} {}: {} extern",
                global.id.raw(),
                global.symbol,
                global.name,
                global.ty
            );
        } else {
            let _ = writeln!(
                out,
                "  global #{} {} {}: {} = {}",
                global.id.raw(),
                global.symbol,
                global.name,
                global.ty,
                constant_text(&global.initializer)
            );
        }
    }
    for external in &unit.externals {
        let parameters: Vec<String> = external
            .parameters
            .iter()
            .map(ToString::to_string)
            .collect();
        let _ = writeln!(
            out,
            "  extern #{} {} {} ({}) -> {}",
            external.id.raw(),
            external.symbol,
            external.name,
            parameters.join(", "),
            external.return_type
        );
    }
    for function in &unit.functions {
        write_function(&mut out, unit, function);
    }
    out
}

fn write_function(out: &mut String, unit: &MirUnit, function: &MirFunction) {
    let parameters: Vec<String> = function
        .parameters
        .iter()
        .map(|parameter| {
            let ty = function
                .local(*parameter)
                .map_or("?".to_owned(), |local| local.ty.to_string());
            format!("local#{}: {ty}", parameter.raw())
        })
        .collect();
    let exported = if function.exported { " exported" } else { "" };
    let _ = writeln!(
        out,
        "  function #{} {} {}({}): {}{}",
        function.id.raw(),
        function.symbol,
        function.name,
        parameters.join(", "),
        function.return_type,
        exported
    );
    for local in &function.locals {
        match &local.name {
            Some(name) => {
                let _ = writeln!(out, "    local#{} {name}: {}", local.id.raw(), local.ty);
            }
            None => {
                let _ = writeln!(out, "    local#{}: {}", local.id.raw(), local.ty);
            }
        }
    }
    for block in &function.blocks {
        write_block(out, unit, function, block);
    }
}

fn write_block(out: &mut String, unit: &MirUnit, function: &MirFunction, block: &MirBlock) {
    let _ = writeln!(out, "    block b{}", block.id.raw());
    for instruction in &block.instructions {
        write_instruction(out, unit, function, instruction);
    }
    write_terminator(out, &block.terminator);
}

fn write_instruction(
    out: &mut String,
    unit: &MirUnit,
    function: &MirFunction,
    instruction: &MirInstruction,
) {
    match instruction {
        MirInstruction::Const { dest, value, .. } => {
            let _ = writeln!(
                out,
                "      local#{} = const {}",
                dest.raw(),
                constant_text(value)
            );
        }
        MirInstruction::Copy { dest, source, .. } => {
            let _ = writeln!(
                out,
                "      local#{} = copy local#{}",
                dest.raw(),
                source.raw()
            );
        }
        MirInstruction::Cast { dest, source, .. } => {
            let dest_ty = function
                .local(*dest)
                .map_or("?".to_owned(), |local| local.ty.to_string());
            let source_ty = function
                .local(*source)
                .map_or("?".to_owned(), |local| local.ty.to_string());
            let _ = writeln!(
                out,
                "      local#{} = cast local#{} ({source_ty} -> {dest_ty})",
                dest.raw(),
                source.raw()
            );
        }
        MirInstruction::Unary {
            dest,
            operator,
            operand,
            ..
        } => {
            let _ = writeln!(
                out,
                "      local#{} = {} local#{}",
                dest.raw(),
                operator.mnemonic(),
                operand.raw()
            );
        }
        MirInstruction::Binary {
            dest,
            operator,
            left,
            right,
            ..
        } => {
            let _ = writeln!(
                out,
                "      local#{} = {} local#{}, local#{}",
                dest.raw(),
                operator.mnemonic(),
                left.raw(),
                right.raw()
            );
        }
        MirInstruction::Call {
            dest,
            callee,
            arguments,
            ..
        } => {
            let destination =
                dest.map_or_else(|| "_".to_owned(), |dest| format!("local#{}", dest.raw()));
            let callee_text = match callee {
                MirCallee::Function(id) => {
                    let symbol = unit
                        .function(*id)
                        .map_or("<unknown>", |function| function.symbol.as_str());
                    format!("fn#{} {symbol}", id.raw())
                }
                MirCallee::External(id) => {
                    let symbol = unit
                        .external(*id)
                        .map_or("<unknown>", |external| external.symbol.as_str());
                    format!("extern#{} {symbol}", id.raw())
                }
            };
            let args: Vec<String> = arguments
                .iter()
                .map(|argument| format!("local#{}", argument.raw()))
                .collect();
            let _ = writeln!(
                out,
                "      {destination} = call {callee_text}({})",
                args.join(", ")
            );
        }
        MirInstruction::Print { newline, value, .. } => {
            let name = if *newline { "println" } else { "print" };
            match value {
                Some(value) => {
                    let _ = writeln!(out, "      {name} local#{}", value.raw());
                }
                None => {
                    let _ = writeln!(out, "      {name}");
                }
            }
        }
        MirInstruction::NewObject {
            dest,
            type_id,
            size,
            storage,
            ..
        } => {
            let _ = writeln!(
                out,
                "      local#{} = new {} type#{type_id} size {size}",
                dest.raw(),
                storage.mnemonic()
            );
        }
        MirInstruction::LoadField {
            dest,
            object,
            offset,
            ..
        } => {
            let _ = writeln!(
                out,
                "      local#{} = loadfield local#{}, offset {offset}",
                dest.raw(),
                object.raw()
            );
        }
        MirInstruction::StoreField {
            object,
            offset,
            value,
            ..
        } => {
            let _ = writeln!(
                out,
                "      storefield local#{}, offset {offset}, local#{}",
                object.raw(),
                value.raw()
            );
        }
        MirInstruction::LoadGlobal { dest, global, .. } => {
            let symbol = unit
                .global(*global)
                .map_or("<unknown>", |global| global.symbol.as_str());
            let _ = writeln!(
                out,
                "      local#{} = loadglobal global#{} {symbol}",
                dest.raw(),
                global.raw()
            );
        }
        MirInstruction::StoreGlobal { global, value, .. } => {
            let symbol = unit
                .global(*global)
                .map_or("<unknown>", |global| global.symbol.as_str());
            let _ = writeln!(
                out,
                "      storeglobal global#{} {symbol}, local#{}",
                global.raw(),
                value.raw()
            );
        }
        MirInstruction::AddressOfLocal { dest, local, .. } => {
            let _ = writeln!(
                out,
                "      local#{} = addrof local#{}",
                dest.raw(),
                local.raw()
            );
        }
        MirInstruction::FieldAddress {
            dest,
            object,
            offset,
            ..
        } => {
            let _ = writeln!(
                out,
                "      local#{} = fieldaddr local#{}, offset {offset}",
                dest.raw(),
                object.raw()
            );
        }
        MirInstruction::GlobalAddress { dest, global, .. } => {
            let symbol = unit
                .global(*global)
                .map_or("<unknown>", |global| global.symbol.as_str());
            let _ = writeln!(
                out,
                "      local#{} = globaladdr global#{} {symbol}",
                dest.raw(),
                global.raw()
            );
        }
        MirInstruction::LoadIndirect { dest, pointer, .. } => {
            let _ = writeln!(
                out,
                "      local#{} = loadindirect local#{}",
                dest.raw(),
                pointer.raw()
            );
        }
        MirInstruction::StoreIndirect { pointer, value, .. } => {
            let _ = writeln!(
                out,
                "      storeindirect local#{}, local#{}",
                pointer.raw(),
                value.raw()
            );
        }
        MirInstruction::CheckNonNull { value, .. } => {
            let _ = writeln!(out, "      checknonnull local#{}", value.raw());
        }
        MirInstruction::DropObject {
            object, destructor, ..
        } => {
            let callee_text = match destructor {
                MirCallee::Function(destructor) => format!("fn#{}", destructor.raw()),
                MirCallee::External(external) => format!("extern#{}", external.raw()),
            };
            let _ = writeln!(out, "      drop local#{} via {callee_text}", object.raw());
        }
        MirInstruction::FreeObject { object, .. } => {
            let _ = writeln!(out, "      free local#{}", object.raw());
        }
        MirInstruction::NewSharedObject {
            dest,
            type_id,
            size,
            ..
        } => {
            let _ = writeln!(
                out,
                "      local#{} = newshared type#{type_id} size {size}",
                dest.raw()
            );
        }
        MirInstruction::RetainShared { dest, source, .. } => {
            let _ = writeln!(
                out,
                "      local#{} = retain local#{}",
                dest.raw(),
                source.raw()
            );
        }
        MirInstruction::ReleaseObject { object, kind, .. } => {
            let _ = writeln!(
                out,
                "      release {} local#{}",
                kind.mnemonic(),
                object.raw()
            );
        }
        MirInstruction::WeakDowngrade { dest, source, .. } => {
            let _ = writeln!(
                out,
                "      local#{} = weak local#{}",
                dest.raw(),
                source.raw()
            );
        }
        MirInstruction::WeakUpgrade { dest, weak, .. } => {
            let _ = writeln!(
                out,
                "      local#{} = upgrade local#{}",
                dest.raw(),
                weak.raw()
            );
        }
    }
}

fn constant_text(value: &MirConst) -> String {
    match value {
        MirConst::Integer(value) => format!("int({value})"),
        MirConst::Float(value) => format!("float({value})"),
        MirConst::Boolean(value) => format!("bool({value})"),
        MirConst::Char(value) => format!("char({value:?})"),
        MirConst::String(value) => format!("string({value:?})"),
        MirConst::Null => "null".to_owned(),
    }
}

fn write_terminator(out: &mut String, terminator: &MirTerminator) {
    match terminator {
        MirTerminator::Return { value, .. } => match value {
            Some(value) => {
                let _ = writeln!(out, "      return local#{}", value.raw());
            }
            None => out.push_str("      return\n"),
        },
        MirTerminator::Jump { target, .. } => {
            let _ = writeln!(out, "      jump b{}", target.raw());
        }
        MirTerminator::Branch {
            condition,
            then_block,
            else_block,
            ..
        } => {
            let _ = writeln!(
                out,
                "      branch local#{}, b{}, b{}",
                condition.raw(),
                then_block.raw(),
                else_block.raw()
            );
        }
        MirTerminator::Trap { .. } => out.push_str("      trap\n"),
    }
}
