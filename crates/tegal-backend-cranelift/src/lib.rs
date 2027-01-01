//! Cranelift native object-file backend for Tegal MIR.
//!
//! This crate lowers the backend-neutral MIR produced by `tegal-mir` into a
//! native relocatable object file for the host target using Cranelift. The
//! object file contains one exported C-ABI `main` wrapper for the Tegal entry
//! point and local symbols for the remaining lowered functions.
//!
//! The initial Phase 3 ABI maps:
//!
//! - `boolean` to `i8` with canonical values `0` and `1`;
//! - signed and unsigned integer types to `i8`/`i16`/`i32`/`i64`;
//! - `char` to `i32` holding a Unicode scalar value;
//! - `float`/`double` to `f32`/`f64`;
//! - `String`, arrays, and `null` to the target pointer type.
//!
//! `print`/`println` calls are emitted as calls to the C-ABI runtime helpers
//! in `runtime/tegal_runtime.c` (for example `tegal_print_i64` and
//! `tegal_print_str`). Exported entry points call `tegal_runtime_init` before
//! running Tegal code so standard output uses deterministic `\n` line endings
//! on every platform. The linker driver links that runtime source with the
//! generated object file.
//!
//! [`emit_object_with_debug`] additionally writes a DWARF 4 compilation
//! unit with a source-line table and one `DW_TAG_subprogram` DIE per lowered
//! function. Local-variable and parameter locations, type DIEs, and unwind
//! information are not emitted yet.

mod debug;

use std::collections::HashMap;
use std::fmt;

use cranelift_codegen::ir::condcodes::{FloatCC, IntCC};
use cranelift_codegen::ir::immediates::{Ieee32, Ieee64};
use cranelift_codegen::ir::{
    AbiParam, InstBuilder, MemFlagsData, Signature, SourceLoc, StackSlot, StackSlotData,
    StackSlotKind, TrapCode, Type as ClType, Value, types,
};
use cranelift_codegen::isa::TargetFrontendConfig;
use cranelift_codegen::settings;
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext, Variable};
use cranelift_module::{DataDescription, DataId, FuncId, Linkage, Module, default_libcall_names};
use cranelift_object::{ObjectBuilder, ObjectModule};
use tegal_mir::{
    MirBinaryOp, MirBlockId, MirCallee, MirConst, MirExternalFunctionId, MirFunction,
    MirFunctionId, MirGlobal, MirGlobalId, MirInstruction, MirLocalId, MirObjectStorage,
    MirReleaseKind, MirTerminator, MirType, MirUnaryOp, MirUnit,
};
use tegal_source::{SourceMap, SourceSpan};

/// A code-generation error reported by the Cranelift backend.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BackendError {
    message: String,
}

impl BackendError {
    fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for BackendError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for BackendError {}

/// Emits a native relocatable object file for `unit` for the host target.
///
/// The returned bytes are the object file contents. Linking the object with
/// `runtime/tegal_runtime.c` produces an executable whose exported `main`
/// symbol runs the Tegal entry wrapper. No debug sections are written; use
/// [`emit_object_with_debug`] when source mapping is needed.
///
/// # Errors
///
/// Returns an error when the unit contains references that are inconsistent
/// with its declared locals, blocks, or functions, or when Cranelift reports
/// a target, module, or object-emission failure.
pub fn emit_object(unit: &MirUnit) -> Result<Vec<u8>, BackendError> {
    emit_object_internal(unit, None)
}

/// Emits a native relocatable object file with DWARF debug information.
///
/// `sources` resolves MIR source spans into file paths, lines, and columns for
/// the emitted `.debug_line` table and `DW_TAG_subprogram` DIEs. Spans whose
/// file or offset is not present in `sources` are emitted without a source
/// location instead of producing a bogus row.
///
/// # Errors
///
/// Returns the same errors as [`emit_object`], plus DWARF assembly failures.
pub fn emit_object_with_debug(
    unit: &MirUnit,
    sources: &SourceMap,
) -> Result<Vec<u8>, BackendError> {
    emit_object_internal(unit, Some(sources))
}

fn emit_object_internal(
    unit: &MirUnit,
    sources: Option<&SourceMap>,
) -> Result<Vec<u8>, BackendError> {
    validate_unit(unit)?;

    let isa_builder = cranelift_native::builder()
        .map_err(|error| BackendError::new(format!("failed to detect host target: {error}")))?;
    let flags = settings::Flags::new(settings::builder());
    let isa = isa_builder
        .finish(flags)
        .map_err(|error| BackendError::new(format!("failed to initialize host target: {error}")))?;
    let builder = ObjectBuilder::new(isa, "tegal-object", default_libcall_names())
        .map_err(|error| BackendError::new(format!("failed to create object builder: {error}")))?;
    let mut module = ObjectModule::new(builder);
    let pointer_type = module.target_config().pointer_type();

    let signatures = unit
        .functions
        .iter()
        .map(|function| function_signature(&module, function, pointer_type))
        .collect::<Result<Vec<_>, _>>()?;

    let mut function_ids = Vec::with_capacity(unit.functions.len());
    for (function, signature) in unit.functions.iter().zip(&signatures) {
        let linkage = if function.exported {
            Linkage::Export
        } else {
            Linkage::Local
        };
        let id = module
            .declare_function(&function.symbol, linkage, signature)
            .map_err(|error| {
                BackendError::new(format!(
                    "failed to declare function '{}': {error}",
                    function.symbol
                ))
            })?;
        function_ids.push(id);
    }

    let external_ids = declare_unit_externals(&mut module, unit, pointer_type)?;
    let string_data = declare_string_data(&mut module, unit)?;
    let global_data = declare_global_data(&mut module, unit, pointer_type)?;

    let runtime = declare_runtime(&mut module, pointer_type)?;
    let target_config = module.target_config();

    let mut debug_functions = Vec::with_capacity(unit.functions.len());
    for (index, function) in unit.functions.iter().enumerate() {
        let mut context = module.make_context();
        context.func.signature = signatures[index].clone();
        let mut builder_context = FunctionBuilderContext::new();
        let builder = FunctionBuilder::new(&mut context.func, &mut builder_context);
        let source_locations;
        {
            let mut emitter = FunctionEmitter {
                module: &mut module,
                unit,
                function,
                function_ids: &function_ids,
                external_ids: &external_ids,
                string_data: &string_data,
                global_data: &global_data,
                runtime,
                pointer_type,
                variables: Vec::with_capacity(function.locals.len()),
                slots: Vec::with_capacity(function.locals.len()),
                blocks: Vec::with_capacity(function.blocks.len()),
                debug: sources.map(FunctionDebug::new),
            };
            emitter.emit_body(builder, target_config)?;
            source_locations = emitter.debug.map(|debug| debug.source_locations);
        }
        module
            .define_function(function_ids[index], &mut context)
            .map_err(|error| {
                BackendError::new(format!(
                    "failed to compile function '{}': {error}",
                    function.name
                ))
            })?;
        if let Some(sources) = sources {
            let compiled = context.compiled_code().ok_or_else(|| {
                BackendError::new(format!(
                    "function '{}' produced no compiled code for debug information",
                    function.name
                ))
            })?;
            let buffer = &compiled.buffer;
            let size = u64::try_from(buffer.data().len()).map_err(|_| {
                BackendError::new(format!(
                    "function '{}' is too large for debug information",
                    function.name
                ))
            })?;
            let source_locations = source_locations.unwrap_or_default();
            let mut rows = Vec::new();
            let mut last_offset = None;
            for entry in buffer.get_srclocs_sorted() {
                if entry.loc.is_default() {
                    continue;
                }
                let location =
                    source_locations
                        .get(entry.loc.bits() as usize)
                        .ok_or_else(|| {
                            BackendError::new(format!(
                                "function '{}' references unknown source location #{}",
                                function.name,
                                entry.loc.bits()
                            ))
                        })?;
                let offset = u64::from(entry.start);
                if last_offset == Some(offset) {
                    continue;
                }
                last_offset = Some(offset);
                rows.push(debug::DebugRow {
                    offset,
                    file: location.file,
                    line: location.line,
                    column: location.column,
                });
            }
            debug_functions.push(debug::DebugFunction {
                name: function.name.clone(),
                symbol: function.symbol.clone(),
                exported: function.exported,
                declaration: debug::resolve_span(sources, function.span),
                size,
                rows,
            });
        }
    }

    let mut product = module.finish();
    if let Some(sources) = sources {
        let symbols = function_ids
            .iter()
            .map(|id| product.function_symbol(*id))
            .collect::<Vec<_>>();
        let address_size = u8::try_from(pointer_type.bits() / 8)
            .map_err(|_| BackendError::new("pointer width cannot be represented in DWARF"))?;
        debug::write_dwarf(
            &mut product.object,
            address_size,
            sources,
            &debug_functions,
            &symbols,
        )?;
    }
    product
        .emit()
        .map_err(|error| BackendError::new(format!("failed to emit object file: {error}")))
}

#[derive(Clone, Copy)]
struct RuntimeFunctions {
    init: FuncId,
    print_bool: FuncId,
    print_char: FuncId,
    print_i64: FuncId,
    print_u64: FuncId,
    print_f32: FuncId,
    print_f64: FuncId,
    print_str: FuncId,
    print_newline: FuncId,
    alloc: FuncId,
    free: FuncId,
    null_check: FuncId,
    shared_new: FuncId,
    shared_retain: FuncId,
    shared_release: FuncId,
    weak_new: FuncId,
    weak_release: FuncId,
    weak_upgrade: FuncId,
}

fn declare_external(
    module: &mut ObjectModule,
    name: &str,
    parameters: &[ClType],
    results: &[ClType],
) -> Result<FuncId, BackendError> {
    let mut signature = module.make_signature();
    for parameter in parameters {
        signature.params.push(AbiParam::new(*parameter));
    }
    for result in results {
        signature.returns.push(AbiParam::new(*result));
    }
    module
        .declare_function(name, Linkage::Import, &signature)
        .map_err(|error| {
            BackendError::new(format!(
                "failed to declare runtime function '{name}': {error}"
            ))
        })
}

/// Declares every `@Extern("symbol")` function in `unit` as an imported
/// C ABI symbol (ADR 0022). `ObjectModule::make_signature` produces the
/// target's default C calling convention, which matches the platform ABI on
/// every supported host. Repeated declarations of the same C symbol with an
/// identical signature reuse the first declaration; conflicting signatures are
/// rejected.
fn declare_unit_externals(
    module: &mut ObjectModule,
    unit: &MirUnit,
    pointer_type: ClType,
) -> Result<Vec<FuncId>, BackendError> {
    let mut ids = Vec::with_capacity(unit.externals.len());
    let mut declared: HashMap<String, (FuncId, usize)> = HashMap::new();
    for (index, external) in unit.externals.iter().enumerate() {
        if external.id.raw() as usize != index {
            return Err(BackendError::new(format!(
                "extern function '{}' has non-sequential external ID #{}",
                external.name,
                external.id.raw()
            )));
        }
        if let Some(&(id, first_index)) = declared.get(&external.symbol) {
            let first = &unit.externals[first_index];
            if first.parameters != external.parameters || first.return_type != external.return_type
            {
                return Err(BackendError::new(format!(
                    "extern symbol '{}' is declared with conflicting signatures by '{}' and '{}'",
                    external.symbol, first.name, external.name
                )));
            }
            ids.push(id);
            continue;
        }
        let mut signature = module.make_signature();
        for parameter in &external.parameters {
            signature
                .params
                .push(AbiParam::new(mir_cl_type(*parameter, pointer_type)?));
        }
        if external.return_type != MirType::Void {
            signature.returns.push(AbiParam::new(mir_cl_type(
                external.return_type,
                pointer_type,
            )?));
        }
        let id = module
            .declare_function(&external.symbol, Linkage::Import, &signature)
            .map_err(|error| {
                BackendError::new(format!(
                    "failed to declare extern function '{}': {error}",
                    external.symbol
                ))
            })?;
        declared.insert(external.symbol.clone(), (id, index));
        ids.push(id);
    }
    Ok(ids)
}

fn declare_runtime(
    module: &mut ObjectModule,
    pointer_type: ClType,
) -> Result<RuntimeFunctions, BackendError> {
    Ok(RuntimeFunctions {
        init: declare_external(module, "tegal_runtime_init", &[], &[])?,
        print_bool: declare_external(module, "tegal_print_bool", &[types::I32], &[])?,
        print_char: declare_external(module, "tegal_print_char", &[types::I32], &[])?,
        print_i64: declare_external(module, "tegal_print_i64", &[types::I64], &[])?,
        print_u64: declare_external(module, "tegal_print_u64", &[types::I64], &[])?,
        print_f32: declare_external(module, "tegal_print_f32", &[types::F32], &[])?,
        print_f64: declare_external(module, "tegal_print_f64", &[types::F64], &[])?,
        print_str: declare_external(module, "tegal_print_str", &[pointer_type], &[])?,
        print_newline: declare_external(module, "tegal_print_newline", &[], &[])?,
        alloc: declare_external(module, "tegal_alloc", &[types::I64], &[pointer_type])?,
        free: declare_external(module, "tegal_free", &[pointer_type], &[])?,
        null_check: declare_external(module, "tegal_null_check", &[pointer_type], &[])?,
        shared_new: declare_external(
            module,
            "tegal_shared_new",
            &[types::I64, types::I64],
            &[pointer_type],
        )?,
        shared_retain: declare_external(
            module,
            "tegal_shared_retain",
            &[pointer_type],
            &[pointer_type],
        )?,
        shared_release: declare_external(module, "tegal_shared_release", &[pointer_type], &[])?,
        weak_new: declare_external(module, "tegal_weak_new", &[pointer_type], &[pointer_type])?,
        weak_release: declare_external(module, "tegal_weak_release", &[pointer_type], &[])?,
        weak_upgrade: declare_external(
            module,
            "tegal_weak_upgrade",
            &[pointer_type],
            &[pointer_type],
        )?,
    })
}

fn declare_string_data(
    module: &mut ObjectModule,
    unit: &MirUnit,
) -> Result<HashMap<String, DataId>, BackendError> {
    let mut strings = Vec::new();
    let mut seen = HashMap::new();
    for function in &unit.functions {
        for block in &function.blocks {
            for instruction in &block.instructions {
                if let MirInstruction::Const {
                    value: MirConst::String(value),
                    ..
                } = instruction
                {
                    if !seen.contains_key(value) {
                        seen.insert(value.clone(), ());
                        strings.push(value.clone());
                    }
                }
            }
        }
    }

    let mut data_ids = HashMap::with_capacity(strings.len());
    for (index, value) in strings.into_iter().enumerate() {
        let name = format!("tegal_str_{index}");
        let data_id = module
            .declare_data(&name, Linkage::Local, false, false)
            .map_err(|error| {
                BackendError::new(format!("failed to declare string data '{name}': {error}"))
            })?;
        let mut bytes = value.clone().into_bytes();
        bytes.push(0);
        let mut description = DataDescription::new();
        description.define(bytes.into_boxed_slice());
        description.set_align(1);
        module.define_data(data_id, &description).map_err(|error| {
            BackendError::new(format!("failed to define string data '{name}': {error}"))
        })?;
        data_ids.insert(value, data_id);
    }
    Ok(data_ids)
}

fn declare_global_data(
    module: &mut ObjectModule,
    unit: &MirUnit,
    pointer_type: ClType,
) -> Result<Vec<DataId>, BackendError> {
    let mut data_ids = Vec::with_capacity(unit.globals.len());
    for (index, global) in unit.globals.iter().enumerate() {
        if global.id.raw() as usize != index {
            return Err(BackendError::new(format!(
                "global '{}' has non-sequential global ID #{}",
                global.name,
                global.id.raw()
            )));
        }
        if let Some(symbol) = &global.extern_symbol {
            // ADR 0031: extern static fields refer to a C data symbol defined
            // by another object file; declare it as an import and never
            // define storage here.
            if symbol.is_empty() || symbol != &global.symbol {
                return Err(BackendError::new(format!(
                    "extern global '{}' has invalid external symbol '{symbol}'",
                    global.name
                )));
            }
            let data_id = module
                .declare_data(symbol, Linkage::Import, true, false)
                .map_err(|error| {
                    BackendError::new(format!(
                        "failed to declare external global data '{symbol}': {error}"
                    ))
                })?;
            data_ids.push(data_id);
            continue;
        }
        let data_id = module
            .declare_data(&global.symbol, Linkage::Local, true, false)
            .map_err(|error| {
                BackendError::new(format!(
                    "failed to declare global data '{}': {error}",
                    global.symbol
                ))
            })?;
        let bytes = global_initializer_bytes(global, pointer_type)?;
        let mut description = DataDescription::new();
        description.define(bytes.to_vec().into_boxed_slice());
        description.set_align(8);
        module.define_data(data_id, &description).map_err(|error| {
            BackendError::new(format!(
                "failed to define global data '{}': {error}",
                global.symbol
            ))
        })?;
        data_ids.push(data_id);
    }
    Ok(data_ids)
}

/// Encodes a static-field initializer into the 8-byte global slot described
/// by ADR 0011. Values are stored in the low bytes of the slot using the host
/// byte order, matching the scalar loads emitted by `LoadGlobal`.
fn global_initializer_bytes(
    global: &MirGlobal,
    pointer_type: ClType,
) -> Result<[u8; 8], BackendError> {
    let ty = global.ty;
    let mut bytes = [0u8; 8];
    match &global.initializer {
        MirConst::Null => {
            if !matches!(ty, MirType::Reference | MirType::Pointer) {
                return Err(BackendError::new(format!(
                    "null initializer cannot initialize global '{}' of type '{ty}'",
                    global.name
                )));
            }
        }
        MirConst::Boolean(value) => {
            if ty != MirType::Boolean {
                return Err(BackendError::new(format!(
                    "boolean initializer cannot initialize global '{}' of type '{ty}'",
                    global.name
                )));
            }
            bytes[0] = u8::from(*value);
        }
        MirConst::Integer(value) => {
            if !ty.is_integer() {
                return Err(BackendError::new(format!(
                    "integer initializer cannot initialize global '{}' of type '{ty}'",
                    global.name
                )));
            }
            encode_global_slot(
                &mut bytes,
                *value as u64,
                integer_slot_width(ty, pointer_type)?,
            )?;
        }
        MirConst::Char(value) => {
            if ty != MirType::Char {
                return Err(BackendError::new(format!(
                    "character initializer cannot initialize global '{}' of type '{ty}'",
                    global.name
                )));
            }
            encode_global_slot(&mut bytes, u64::from(u32::from(*value)), 4)?;
        }
        MirConst::Float(value) => match ty {
            MirType::Float => {
                encode_global_slot(&mut bytes, u64::from((*value as f32).to_bits()), 4)?;
            }
            MirType::Double => {
                encode_global_slot(&mut bytes, value.to_bits(), 8)?;
            }
            _ => {
                return Err(BackendError::new(format!(
                    "floating-point initializer cannot initialize global '{}' of type '{ty}'",
                    global.name
                )));
            }
        },
        MirConst::String(_) => {
            return Err(BackendError::new(format!(
                "string initializer is not supported for global '{}' in code generation yet",
                global.name
            )));
        }
    }
    Ok(bytes)
}

fn integer_slot_width(ty: MirType, pointer_type: ClType) -> Result<usize, BackendError> {
    let cl_type = mir_cl_type(ty, pointer_type)?;
    let width = usize::try_from(cl_type.bytes())
        .map_err(|_| BackendError::new("integer slot width is not representable"))?;
    if width > 8 {
        return Err(BackendError::new("integer slot width exceeds 8 bytes"));
    }
    Ok(width)
}

fn encode_global_slot(bytes: &mut [u8; 8], value: u64, width: usize) -> Result<(), BackendError> {
    if width == 0 || width > 8 {
        return Err(BackendError::new("invalid global slot width"));
    }
    #[cfg(target_endian = "little")]
    {
        bytes[..width].copy_from_slice(&value.to_le_bytes()[..width]);
    }
    #[cfg(target_endian = "big")]
    {
        let encoded = value.to_be_bytes();
        bytes[8 - width..].copy_from_slice(&encoded[..width]);
    }
    Ok(())
}

fn function_signature(
    module: &ObjectModule,
    function: &MirFunction,
    pointer_type: ClType,
) -> Result<Signature, BackendError> {
    let mut signature = module.make_signature();
    for parameter in &function.parameters {
        let local = function.local(*parameter).ok_or_else(|| {
            BackendError::new(format!(
                "parameter local #{} is missing in function '{}'",
                parameter.raw(),
                function.name
            ))
        })?;
        let cl_type = mir_cl_type(local.ty, pointer_type)?;
        signature.params.push(AbiParam::new(cl_type));
    }
    if function.return_type != MirType::Void {
        let cl_type = mir_cl_type(function.return_type, pointer_type)?;
        signature.returns.push(AbiParam::new(cl_type));
    }
    Ok(signature)
}

fn validate_unit(unit: &MirUnit) -> Result<(), BackendError> {
    for (index, function) in unit.functions.iter().enumerate() {
        if function.id.raw() as usize != index {
            return Err(BackendError::new(format!(
                "function '{}' has non-sequential function ID #{}",
                function.name,
                function.id.raw()
            )));
        }
        if function.blocks.is_empty() {
            return Err(BackendError::new(format!(
                "function '{}' has no basic blocks",
                function.name
            )));
        }
        for (local_index, local) in function.locals.iter().enumerate() {
            if local.id.raw() as usize != local_index {
                return Err(BackendError::new(format!(
                    "function '{}' has non-sequential local ID #{}",
                    function.name,
                    local.id.raw()
                )));
            }
            if local.ty == MirType::Void {
                return Err(BackendError::new(format!(
                    "local #{} in function '{}' has void type",
                    local.id.raw(),
                    function.name
                )));
            }
        }
        for parameter in &function.parameters {
            if function.local(*parameter).is_none() {
                return Err(BackendError::new(format!(
                    "parameter local #{} is missing in function '{}'",
                    parameter.raw(),
                    function.name
                )));
            }
        }
        for (block_index, block) in function.blocks.iter().enumerate() {
            if block.id.raw() as usize != block_index {
                return Err(BackendError::new(format!(
                    "function '{}' has non-sequential block ID #{}",
                    function.name,
                    block.id.raw()
                )));
            }
        }
    }
    for (index, external) in unit.externals.iter().enumerate() {
        if external.id.raw() as usize != index {
            return Err(BackendError::new(format!(
                "extern function '{}' has non-sequential external ID #{}",
                external.name,
                external.id.raw()
            )));
        }
        if external.symbol.is_empty() {
            return Err(BackendError::new(format!(
                "extern function '{}' has an empty symbol name",
                external.name
            )));
        }
    }
    Ok(())
}

fn mir_cl_type(ty: MirType, pointer_type: ClType) -> Result<ClType, BackendError> {
    match ty {
        MirType::Void => Err(BackendError::new(
            "void cannot be used as a value type in code generation",
        )),
        MirType::Boolean | MirType::Byte | MirType::U8 => Ok(types::I8),
        MirType::Short | MirType::U16 => Ok(types::I16),
        MirType::Int | MirType::U32 | MirType::Char => Ok(types::I32),
        MirType::Long | MirType::U64 => Ok(types::I64),
        MirType::Isize | MirType::Usize | MirType::Reference | MirType::Pointer => Ok(pointer_type),
        MirType::Float => Ok(types::F32),
        MirType::Double => Ok(types::F64),
    }
}

struct FunctionDebug<'a> {
    sources: &'a SourceMap,
    locations: HashMap<SourceSpan, u32>,
    source_locations: Vec<debug::SourceLocation>,
}

impl<'a> FunctionDebug<'a> {
    fn new(sources: &'a SourceMap) -> Self {
        Self {
            sources,
            locations: HashMap::new(),
            source_locations: Vec::new(),
        }
    }

    fn source_loc(&mut self, span: SourceSpan) -> SourceLoc {
        if let Some(&index) = self.locations.get(&span) {
            return SourceLoc::new(index);
        }
        let Some((file, line, column)) = debug::resolve_span(self.sources, span) else {
            return SourceLoc::default();
        };
        let Ok(index) = u32::try_from(self.source_locations.len()) else {
            return SourceLoc::default();
        };
        if index == u32::MAX {
            return SourceLoc::default();
        }
        self.locations.insert(span, index);
        self.source_locations
            .push(debug::SourceLocation { file, line, column });
        SourceLoc::new(index)
    }
}

struct FunctionEmitter<'a> {
    module: &'a mut ObjectModule,
    unit: &'a MirUnit,
    function: &'a MirFunction,
    function_ids: &'a [FuncId],
    external_ids: &'a [FuncId],
    string_data: &'a HashMap<String, DataId>,
    global_data: &'a [DataId],
    runtime: RuntimeFunctions,
    pointer_type: ClType,
    variables: Vec<Variable>,
    slots: Vec<Option<StackSlot>>,
    blocks: Vec<cranelift_codegen::ir::Block>,
    debug: Option<FunctionDebug<'a>>,
}

impl FunctionEmitter<'_> {
    fn emit_body(
        &mut self,
        mut builder: FunctionBuilder<'_>,
        target_config: TargetFrontendConfig,
    ) -> Result<(), BackendError> {
        let entry = self.declare_blocks(&mut builder)?;
        builder.append_block_params_for_function_params(entry);

        let mut address_taken = vec![false; self.function.locals.len()];
        for block in &self.function.blocks {
            for instruction in &block.instructions {
                if let MirInstruction::AddressOfLocal { local, .. } = instruction {
                    if let Some(slot) = address_taken.get_mut(local.raw() as usize) {
                        *slot = true;
                    }
                }
            }
        }
        for local in &self.function.locals {
            let cl_type = mir_cl_type(local.ty, self.pointer_type)?;
            let variable = builder.declare_var(cl_type);
            self.variables.push(variable);
            let slot = if address_taken
                .get(local.id.raw() as usize)
                .copied()
                .unwrap_or(false)
            {
                Some(builder.create_sized_stack_slot(StackSlotData::new(
                    StackSlotKind::ExplicitSlot,
                    8,
                    3,
                )))
            } else {
                None
            };
            self.slots.push(slot);
        }

        builder.switch_to_block(entry);
        let declaration_span = self.function.span;
        self.set_span_srcloc(&mut builder, declaration_span);
        if self.function.exported {
            self.call_runtime(&mut builder, self.runtime.init, &[]);
        }
        let entry_parameters: Vec<Value> = builder.block_params(entry).to_vec();
        if entry_parameters.len() != self.function.parameters.len() {
            return Err(BackendError::new(format!(
                "function '{}' parameter count does not match its signature",
                self.function.name
            )));
        }
        for (parameter_local, value) in self
            .function
            .parameters
            .iter()
            .zip(entry_parameters.iter().copied())
        {
            self.define_local(&mut builder, *parameter_local, value)?;
        }
        for local in &self.function.locals {
            if !self.function.parameters.contains(&local.id) {
                let value = self.zero_value(&mut builder, local.ty)?;
                self.define_local(&mut builder, local.id, value)?;
            }
        }

        for (index, block) in self.function.blocks.iter().enumerate() {
            if index != 0 {
                builder.switch_to_block(self.blocks[index]);
            }
            for instruction in &block.instructions {
                self.set_span_srcloc(&mut builder, instruction.span());
                self.emit_instruction(&mut builder, instruction)?;
            }
            self.set_span_srcloc(&mut builder, block.terminator.span());
            self.emit_terminator(&mut builder, &block.terminator)?;
        }

        builder.seal_all_blocks();
        builder.finalize(target_config);
        Ok(())
    }

    fn set_span_srcloc(&mut self, builder: &mut FunctionBuilder<'_>, span: SourceSpan) {
        let Some(debug) = self.debug.as_mut() else {
            return;
        };
        let srcloc = debug.source_loc(span);
        builder.set_srcloc(srcloc);
    }

    fn declare_blocks(
        &mut self,
        builder: &mut FunctionBuilder<'_>,
    ) -> Result<cranelift_codegen::ir::Block, BackendError> {
        let mut entry = None;
        for block in &self.function.blocks {
            let created = builder.create_block();
            if entry.is_none() {
                entry = Some(created);
            }
            let _ = block;
            self.blocks.push(created);
        }
        entry.ok_or_else(|| {
            BackendError::new(format!(
                "function '{}' has no entry block",
                self.function.name
            ))
        })
    }

    fn zero_value(
        &self,
        builder: &mut FunctionBuilder<'_>,
        ty: MirType,
    ) -> Result<Value, BackendError> {
        match mir_cl_type(ty, self.pointer_type)? {
            cl_type if cl_type == types::F32 => Ok(builder.ins().f32const(Ieee32::with_float(0.0))),
            cl_type if cl_type == types::F64 => Ok(builder.ins().f64const(Ieee64::with_float(0.0))),
            cl_type => Ok(builder.ins().iconst(cl_type, 0)),
        }
    }

    fn local_type(&self, id: MirLocalId) -> Result<MirType, BackendError> {
        let local = self.function.local(id).ok_or_else(|| {
            BackendError::new(format!(
                "unknown local #{} in function '{}'",
                id.raw(),
                self.function.name
            ))
        })?;
        Ok(local.ty)
    }

    fn local_variable(&self, id: MirLocalId) -> Result<Variable, BackendError> {
        let _ = self.local_type(id)?;
        self.variables
            .get(id.raw() as usize)
            .copied()
            .ok_or_else(|| {
                BackendError::new(format!(
                    "unknown variable for local #{} in function '{}'",
                    id.raw(),
                    self.function.name
                ))
            })
    }

    fn use_local(
        &self,
        builder: &mut FunctionBuilder<'_>,
        id: MirLocalId,
    ) -> Result<(Value, MirType), BackendError> {
        let ty = self.local_type(id)?;
        if let Some(Some(slot)) = self.slots.get(id.raw() as usize) {
            let cl_type = mir_cl_type(ty, self.pointer_type)?;
            let value = builder
                .ins()
                .stack_load(self.pointer_type, cl_type, *slot, 0);
            return Ok((value, ty));
        }
        let variable = self.local_variable(id)?;
        Ok((builder.use_var(variable), ty))
    }

    fn define_local(
        &self,
        builder: &mut FunctionBuilder<'_>,
        id: MirLocalId,
        value: Value,
    ) -> Result<(), BackendError> {
        let ty = self.local_type(id)?;
        let expected = mir_cl_type(ty, self.pointer_type)?;
        let actual = builder.func.dfg.value_type(value);
        if actual != expected {
            return Err(BackendError::new(format!(
                "value type mismatch when defining local #{} in function '{}': expected {expected}, found {actual}",
                id.raw(),
                self.function.name
            )));
        }
        if let Some(Some(slot)) = self.slots.get(id.raw() as usize) {
            builder
                .ins()
                .stack_store(self.pointer_type, value, *slot, 0);
            return Ok(());
        }
        let variable = self.local_variable(id)?;
        builder.def_var(variable, value);
        Ok(())
    }

    fn local_slot(&self, id: MirLocalId) -> Result<StackSlot, BackendError> {
        let _ = self.local_type(id)?;
        self.slots
            .get(id.raw() as usize)
            .and_then(|slot| *slot)
            .ok_or_else(|| {
                BackendError::new(format!(
                    "local #{} in function '{}' is not addressable",
                    id.raw(),
                    self.function.name
                ))
            })
    }

    fn block(&self, id: MirBlockId) -> Result<cranelift_codegen::ir::Block, BackendError> {
        self.blocks.get(id.raw() as usize).copied().ok_or_else(|| {
            BackendError::new(format!(
                "unknown block #{} in function '{}'",
                id.raw(),
                self.function.name
            ))
        })
    }

    fn emit_instruction(
        &mut self,
        builder: &mut FunctionBuilder<'_>,
        instruction: &MirInstruction,
    ) -> Result<(), BackendError> {
        match instruction {
            MirInstruction::Const { dest, value, .. } => {
                let dest_type = self.local_type(*dest)?;
                let constant = self.constant_value(builder, dest_type, value)?;
                self.define_local(builder, *dest, constant)
            }
            MirInstruction::Copy { dest, source, .. } => {
                let (value, source_type) = self.use_local(builder, *source)?;
                let dest_type = self.local_type(*dest)?;
                if source_type != dest_type {
                    return Err(BackendError::new(format!(
                        "copy type mismatch in function '{}': {source_type} to {dest_type}",
                        self.function.name
                    )));
                }
                self.define_local(builder, *dest, value)
            }
            MirInstruction::Cast { dest, source, .. } => {
                let (value, from) = self.use_local(builder, *source)?;
                let to = self.local_type(*dest)?;
                let cast = self.cast_value(builder, value, from, to)?;
                self.define_local(builder, *dest, cast)
            }
            MirInstruction::Unary {
                dest,
                operator,
                operand,
                ..
            } => {
                let (value, operand_type) = self.use_local(builder, *operand)?;
                let dest_type = self.local_type(*dest)?;
                let result = match operator {
                    MirUnaryOp::Negate => match dest_type {
                        MirType::Float => builder.ins().fneg(value),
                        MirType::Double => builder.ins().fneg(value),
                        ty if ty.is_integer() => builder.ins().ineg(value),
                        _ => {
                            return Err(BackendError::new(format!(
                                "negation is not defined for type '{dest_type}' in function '{}'",
                                self.function.name
                            )));
                        }
                    },
                    MirUnaryOp::Not => {
                        if operand_type != MirType::Boolean || dest_type != MirType::Boolean {
                            return Err(BackendError::new(format!(
                                "logical not requires boolean operands in function '{}'",
                                self.function.name
                            )));
                        }
                        let one = builder.ins().iconst(types::I8, 1);
                        builder.ins().bxor(value, one)
                    }
                    MirUnaryOp::BitNot => {
                        if !dest_type.is_integer() {
                            return Err(BackendError::new(format!(
                                "bitwise not requires an integer type in function '{}'",
                                self.function.name
                            )));
                        }
                        builder.ins().bnot(value)
                    }
                };
                self.define_local(builder, *dest, result)
            }
            MirInstruction::Binary {
                dest,
                operator,
                left,
                right,
                ..
            } => {
                let (left_value, left_type) = self.use_local(builder, *left)?;
                let (right_value, right_type) = self.use_local(builder, *right)?;
                if left_type != right_type {
                    return Err(BackendError::new(format!(
                        "binary operand type mismatch in function '{}': {left_type} and {right_type}",
                        self.function.name
                    )));
                }
                let dest_type = self.local_type(*dest)?;
                let result = self.binary_value(
                    builder,
                    *operator,
                    left_value,
                    right_value,
                    left_type,
                    dest_type,
                )?;
                self.define_local(builder, *dest, result)
            }
            MirInstruction::Call {
                dest,
                callee,
                arguments,
                ..
            } => self.emit_call(builder, *dest, *callee, arguments),
            MirInstruction::Print { newline, value, .. } => {
                if let Some(value) = value {
                    let (local_value, local_type) = self.use_local(builder, *value)?;
                    self.emit_print_value(builder, local_value, local_type)?;
                }
                if *newline {
                    self.call_runtime(builder, self.runtime.print_newline, &[]);
                }
                Ok(())
            }
            MirInstruction::NewObject {
                dest,
                type_id,
                size,
                storage,
                ..
            } => self.emit_new_object(builder, *dest, *type_id, *size, *storage),
            MirInstruction::LoadField {
                dest,
                object,
                offset,
                ..
            } => self.emit_load_field(builder, *dest, *object, *offset),
            MirInstruction::StoreField {
                object,
                offset,
                value,
                ..
            } => self.emit_store_field(builder, *object, *offset, *value),
            MirInstruction::LoadGlobal { dest, global, .. } => {
                self.emit_load_global(builder, *dest, *global)
            }
            MirInstruction::StoreGlobal { global, value, .. } => {
                self.emit_store_global(builder, *global, *value)
            }
            MirInstruction::AddressOfLocal { dest, local, .. } => {
                let slot = self.local_slot(*local)?;
                let address = builder.ins().stack_addr(self.pointer_type, slot, 0);
                self.define_local(builder, *dest, address)
            }
            MirInstruction::FieldAddress {
                dest,
                object,
                offset,
                ..
            } => self.emit_field_address(builder, *dest, *object, *offset),
            MirInstruction::GlobalAddress { dest, global, .. } => {
                self.emit_global_address(builder, *dest, *global)
            }
            MirInstruction::LoadIndirect { dest, pointer, .. } => {
                let (address, pointer_type) = self.use_local(builder, *pointer)?;
                if pointer_type != MirType::Pointer {
                    return Err(BackendError::new(format!(
                        "indirect load in function '{}' requires a raw pointer, found '{pointer_type}'",
                        self.function.name
                    )));
                }
                let dest_type = self.local_type(*dest)?;
                let cl_type = mir_cl_type(dest_type, self.pointer_type)?;
                let value = builder.ins().load(cl_type, MemFlagsData::new(), address, 0);
                self.define_local(builder, *dest, value)
            }
            MirInstruction::StoreIndirect { pointer, value, .. } => {
                let (address, pointer_type) = self.use_local(builder, *pointer)?;
                if pointer_type != MirType::Pointer {
                    return Err(BackendError::new(format!(
                        "indirect store in function '{}' requires a raw pointer, found '{pointer_type}'",
                        self.function.name
                    )));
                }
                let (stored, _) = self.use_local(builder, *value)?;
                builder.ins().store(MemFlagsData::new(), stored, address, 0);
                Ok(())
            }
            MirInstruction::CheckNonNull { value, .. } => {
                let (reference, reference_type) = self.use_local(builder, *value)?;
                if reference_type != MirType::Reference {
                    return Err(BackendError::new(format!(
                        "null check in function '{}' requires a reference, found '{reference_type}'",
                        self.function.name
                    )));
                }
                let null_check = self.runtime.null_check;
                self.call_runtime(builder, null_check, &[reference]);
                Ok(())
            }
            MirInstruction::DropObject {
                object, destructor, ..
            } => self.emit_call(builder, None, *destructor, &[*object]),
            MirInstruction::FreeObject { object, .. } => {
                let (reference, reference_type) = self.use_local(builder, *object)?;
                if reference_type != MirType::Reference {
                    return Err(BackendError::new(format!(
                        "object free in function '{}' requires a reference, found '{reference_type}'",
                        self.function.name
                    )));
                }
                let free = self.runtime.free;
                self.call_runtime(builder, free, &[reference]);
                Ok(())
            }
            MirInstruction::NewSharedObject {
                dest,
                type_id,
                size,
                ..
            } => {
                let dest_type = self.local_type(*dest)?;
                if dest_type != MirType::Reference {
                    return Err(BackendError::new(format!(
                        "shared allocation in function '{}' requires a reference destination, found '{dest_type}'",
                        self.function.name
                    )));
                }
                let size_value = builder.ins().iconst(types::I64, *size as i64);
                let type_value = builder.ins().iconst(types::I64, *type_id as i64);
                let helper = self.runtime.shared_new;
                let reference =
                    self.call_runtime_value(builder, helper, &[size_value, type_value])?;
                self.define_local(builder, *dest, reference)
            }
            MirInstruction::RetainShared { dest, source, .. } => {
                let (reference, reference_type) = self.use_local(builder, *source)?;
                if reference_type != MirType::Reference {
                    return Err(BackendError::new(format!(
                        "shared retain in function '{}' requires a reference source, found '{reference_type}'",
                        self.function.name
                    )));
                }
                let helper = self.runtime.shared_retain;
                let retained = self.call_runtime_value(builder, helper, &[reference])?;
                self.define_local(builder, *dest, retained)
            }
            MirInstruction::ReleaseObject { object, kind, .. } => {
                let (reference, reference_type) = self.use_local(builder, *object)?;
                if reference_type != MirType::Reference {
                    return Err(BackendError::new(format!(
                        "reference release in function '{}' requires a reference, found '{reference_type}'",
                        self.function.name
                    )));
                }
                let helper = match kind {
                    MirReleaseKind::Shared => self.runtime.shared_release,
                    MirReleaseKind::Weak => self.runtime.weak_release,
                };
                self.call_runtime(builder, helper, &[reference]);
                Ok(())
            }
            MirInstruction::WeakDowngrade { dest, source, .. } => {
                let (reference, reference_type) = self.use_local(builder, *source)?;
                if reference_type != MirType::Reference {
                    return Err(BackendError::new(format!(
                        "weak reference in function '{}' requires a reference source, found '{reference_type}'",
                        self.function.name
                    )));
                }
                let helper = self.runtime.weak_new;
                let weak = self.call_runtime_value(builder, helper, &[reference])?;
                self.define_local(builder, *dest, weak)
            }
            MirInstruction::WeakUpgrade { dest, weak, .. } => {
                let (reference, reference_type) = self.use_local(builder, *weak)?;
                if reference_type != MirType::Reference {
                    return Err(BackendError::new(format!(
                        "weak upgrade in function '{}' requires a reference, found '{reference_type}'",
                        self.function.name
                    )));
                }
                let helper = self.runtime.weak_upgrade;
                let upgraded = self.call_runtime_value(builder, helper, &[reference])?;
                self.define_local(builder, *dest, upgraded)
            }
        }
    }

    fn emit_new_object(
        &mut self,
        builder: &mut FunctionBuilder<'_>,
        dest: MirLocalId,
        type_id: u64,
        size: u64,
        storage: MirObjectStorage,
    ) -> Result<(), BackendError> {
        let dest_type = self.local_type(dest)?;
        if dest_type != MirType::Reference {
            return Err(BackendError::new(format!(
                "object allocation in function '{}' requires a reference destination, found '{dest_type}'",
                self.function.name
            )));
        }
        let reference =
            match storage {
                MirObjectStorage::Heap => {
                    let size_value = builder.ins().iconst(types::I64, size as i64);
                    let alloc = self.runtime.alloc;
                    let alloc_ref = self.module.declare_func_in_func(alloc, builder.func);
                    let call = builder.ins().call(alloc_ref, &[size_value]);
                    builder.inst_results(call).first().copied().ok_or_else(|| {
                        BackendError::new("tegal_alloc did not produce a reference")
                    })?
                }
                MirObjectStorage::Stack | MirObjectStorage::Inline => {
                    if size == 0 || size % 8 != 0 {
                        return Err(BackendError::new(format!(
                            "stack object in function '{}' has unsupported size {size}",
                            self.function.name
                        )));
                    }
                    let slot_size = u32::try_from(size).map_err(|_| {
                        BackendError::new(format!(
                            "stack object in function '{}' is too large for a stack slot",
                            self.function.name
                        ))
                    })?;
                    let slot = builder.create_sized_stack_slot(StackSlotData::new(
                        StackSlotKind::ExplicitSlot,
                        slot_size,
                        3,
                    ));
                    let pointer_type = self.pointer_type;
                    let reference = builder.ins().stack_addr(pointer_type, slot, 0);
                    let zero = builder.ins().iconst(types::I64, 0);
                    let mut offset: u64 = 0;
                    while offset < size {
                        let offset_value = i32::try_from(offset).map_err(|_| {
                            BackendError::new(format!(
                                "stack object in function '{}' exceeds the addressable slot offset",
                                self.function.name
                            ))
                        })?;
                        let address = builder.ins().stack_addr(pointer_type, slot, offset_value);
                        builder
                            .ins()
                            .store(MemFlagsData::trusted(), zero, address, 0);
                        offset += 8;
                    }
                    reference
                }
            };
        let type_id_value = builder.ins().iconst(types::I64, type_id as i64);
        builder
            .ins()
            .store(MemFlagsData::trusted(), type_id_value, reference, 0);
        self.define_local(builder, dest, reference)
    }

    fn emit_load_field(
        &mut self,
        builder: &mut FunctionBuilder<'_>,
        dest: MirLocalId,
        object: MirLocalId,
        offset: u64,
    ) -> Result<(), BackendError> {
        let (reference, reference_type) = self.use_local(builder, object)?;
        if reference_type != MirType::Reference {
            return Err(BackendError::new(format!(
                "field load in function '{}' requires a reference receiver, found '{reference_type}'",
                self.function.name
            )));
        }
        let dest_type = self.local_type(dest)?;
        let cl_type = mir_cl_type(dest_type, self.pointer_type)?;
        let offset = field_offset(offset)?;
        let value = builder
            .ins()
            .load(cl_type, MemFlagsData::trusted(), reference, offset);
        self.define_local(builder, dest, value)
    }

    fn emit_store_field(
        &mut self,
        builder: &mut FunctionBuilder<'_>,
        object: MirLocalId,
        offset: u64,
        value: MirLocalId,
    ) -> Result<(), BackendError> {
        let (reference, reference_type) = self.use_local(builder, object)?;
        if reference_type != MirType::Reference {
            return Err(BackendError::new(format!(
                "field store in function '{}' requires a reference receiver, found '{reference_type}'",
                self.function.name
            )));
        }
        let (stored, _) = self.use_local(builder, value)?;
        let offset = field_offset(offset)?;
        builder
            .ins()
            .store(MemFlagsData::trusted(), stored, reference, offset);
        Ok(())
    }

    fn emit_field_address(
        &mut self,
        builder: &mut FunctionBuilder<'_>,
        dest: MirLocalId,
        object: MirLocalId,
        offset: u64,
    ) -> Result<(), BackendError> {
        let (reference, reference_type) = self.use_local(builder, object)?;
        if reference_type != MirType::Reference {
            return Err(BackendError::new(format!(
                "field address in function '{}' requires a reference receiver, found '{reference_type}'",
                self.function.name
            )));
        }
        let dest_type = self.local_type(dest)?;
        if dest_type != MirType::Pointer {
            return Err(BackendError::new(format!(
                "field address destination in function '{}' requires a raw pointer, found '{dest_type}'",
                self.function.name
            )));
        }
        let offset = field_offset(offset)?;
        let delta = builder.ins().iconst(self.pointer_type, i64::from(offset));
        let address = builder.ins().iadd(reference, delta);
        self.define_local(builder, dest, address)
    }

    fn emit_load_global(
        &mut self,
        builder: &mut FunctionBuilder<'_>,
        dest: MirLocalId,
        global: MirGlobalId,
    ) -> Result<(), BackendError> {
        let data_id = self.global_data_id(global)?;
        let data_ref = self.module.declare_data_in_func(data_id, builder.func);
        let address = builder.ins().symbol_value(self.pointer_type, data_ref);
        let dest_type = self.local_type(dest)?;
        let cl_type = mir_cl_type(dest_type, self.pointer_type)?;
        let value = builder
            .ins()
            .load(cl_type, MemFlagsData::trusted(), address, 0);
        self.define_local(builder, dest, value)
    }

    fn emit_store_global(
        &mut self,
        builder: &mut FunctionBuilder<'_>,
        global: MirGlobalId,
        value: MirLocalId,
    ) -> Result<(), BackendError> {
        let data_id = self.global_data_id(global)?;
        let data_ref = self.module.declare_data_in_func(data_id, builder.func);
        let address = builder.ins().symbol_value(self.pointer_type, data_ref);
        let (stored, _) = self.use_local(builder, value)?;
        builder
            .ins()
            .store(MemFlagsData::trusted(), stored, address, 0);
        Ok(())
    }

    /// Defines `dest` with the symbol address of a static-field global slot
    /// (ADR 0030), without loading or storing the slot.
    fn emit_global_address(
        &mut self,
        builder: &mut FunctionBuilder<'_>,
        dest: MirLocalId,
        global: MirGlobalId,
    ) -> Result<(), BackendError> {
        let data_id = self.global_data_id(global)?;
        let data_ref = self.module.declare_data_in_func(data_id, builder.func);
        let address = builder.ins().symbol_value(self.pointer_type, data_ref);
        self.define_local(builder, dest, address)
    }

    fn global_data_id(&self, global: MirGlobalId) -> Result<DataId, BackendError> {
        self.global_data
            .get(global.raw() as usize)
            .copied()
            .ok_or_else(|| {
                BackendError::new(format!(
                    "unknown global #{} in function '{}'",
                    global.raw(),
                    self.function.name
                ))
            })
    }

    fn constant_value(
        &self,
        builder: &mut FunctionBuilder<'_>,
        dest_type: MirType,
        constant: &MirConst,
    ) -> Result<Value, BackendError> {
        match constant {
            MirConst::Integer(value) => {
                if !(dest_type.is_integer() || dest_type == MirType::Boolean) {
                    return Err(BackendError::new(format!(
                        "integer constant cannot initialize type '{dest_type}'"
                    )));
                }
                let cl_type = mir_cl_type(dest_type, self.pointer_type)?;
                let bits = integer_constant_bits(cl_type, *value as u64);
                Ok(builder.ins().iconst(cl_type, bits as i64))
            }
            MirConst::Float(value) => match dest_type {
                MirType::Float => Ok(builder.ins().f32const(Ieee32::with_float(*value as f32))),
                MirType::Double => Ok(builder.ins().f64const(Ieee64::with_float(*value))),
                _ => Err(BackendError::new(format!(
                    "floating-point constant cannot initialize type '{dest_type}'"
                ))),
            },
            MirConst::Boolean(value) => {
                if dest_type != MirType::Boolean {
                    return Err(BackendError::new(format!(
                        "boolean constant cannot initialize type '{dest_type}'"
                    )));
                }
                Ok(builder.ins().iconst(types::I8, i64::from(*value)))
            }
            MirConst::Char(value) => {
                if dest_type != MirType::Char {
                    return Err(BackendError::new(format!(
                        "character constant cannot initialize type '{dest_type}'"
                    )));
                }
                Ok(builder.ins().iconst(types::I32, u32::from(*value) as i64))
            }
            MirConst::String(value) => {
                if dest_type != MirType::Reference {
                    return Err(BackendError::new(format!(
                        "string constant cannot initialize type '{dest_type}'"
                    )));
                }
                let data_id = self.string_data.get(value).copied().ok_or_else(|| {
                    BackendError::new("string constant is missing its data object".to_owned())
                })?;
                let global = self.module.declare_data_in_func(data_id, builder.func);
                Ok(builder.ins().symbol_value(self.pointer_type, global))
            }
            MirConst::Null => {
                if !matches!(dest_type, MirType::Reference | MirType::Pointer) {
                    return Err(BackendError::new(format!(
                        "null constant cannot initialize type '{dest_type}'"
                    )));
                }
                Ok(builder.ins().iconst(self.pointer_type, 0))
            }
        }
    }

    fn cast_value(
        &self,
        builder: &mut FunctionBuilder<'_>,
        value: Value,
        from: MirType,
        to: MirType,
    ) -> Result<Value, BackendError> {
        if from == to {
            return Ok(value);
        }
        // A `null` literal is typed as an opaque reference in MIR and
        // converts directly to any raw pointer (ADR 0022).
        if from == MirType::Reference && to == MirType::Pointer {
            return Ok(value);
        }
        let to_cl = mir_cl_type(to, self.pointer_type)?;
        // Integer and raw-pointer conversions (ADR 0024): explicit casts may
        // widen with sign or zero extension, narrow, or reinterpret pointers
        // and pointer-width integers as each other.
        let from_scalar = from.is_integer() || from == MirType::Pointer;
        let to_scalar = to.is_integer() || to == MirType::Pointer;
        if from_scalar && to_scalar {
            let from_width = integer_width(from, self.pointer_type);
            let to_width = integer_width(to, self.pointer_type);
            if from_width == to_width {
                return Ok(value);
            }
            if to_width > from_width {
                if from.is_signed_integer() {
                    return Ok(builder.ins().sextend(to_cl, value));
                }
                return Ok(builder.ins().uextend(to_cl, value));
            }
            return Ok(builder.ins().ireduce(to_cl, value));
        }
        if from.is_signed_integer() && to.is_float() {
            return Ok(builder.ins().fcvt_from_sint(to_cl, value));
        }
        if from.is_unsigned_integer() && to.is_float() {
            return Ok(builder.ins().fcvt_from_uint(to_cl, value));
        }
        // Floating-point casts (ADR 0029): widening is exact, narrowing rounds
        // to nearest, and float-to-integer casts truncate toward zero and
        // saturate on out-of-range and NaN inputs (NaN converts to 0).
        if from == MirType::Float && to == MirType::Double {
            return Ok(builder.ins().fpromote(types::F64, value));
        }
        if from == MirType::Double && to == MirType::Float {
            return Ok(builder.ins().fdemote(types::F32, value));
        }
        if from.is_float() && to.is_signed_integer() {
            return Ok(builder.ins().fcvt_to_sint_sat(to_cl, value));
        }
        if from.is_float() && to.is_unsigned_integer() {
            return Ok(builder.ins().fcvt_to_uint_sat(to_cl, value));
        }
        Err(BackendError::new(format!(
            "unsupported conversion from '{from}' to '{to}'"
        )))
    }

    fn binary_value(
        &self,
        builder: &mut FunctionBuilder<'_>,
        operator: MirBinaryOp,
        left: Value,
        right: Value,
        operand_type: MirType,
        dest_type: MirType,
    ) -> Result<Value, BackendError> {
        let is_float = operand_type.is_float();
        let is_comparison = matches!(
            operator,
            MirBinaryOp::Equal
                | MirBinaryOp::NotEqual
                | MirBinaryOp::Less
                | MirBinaryOp::LessOrEqual
                | MirBinaryOp::Greater
                | MirBinaryOp::GreaterOrEqual
        );
        if is_comparison && dest_type != MirType::Boolean {
            return Err(BackendError::new(format!(
                "comparison result must be boolean, found '{dest_type}'"
            )));
        }
        if !is_comparison && dest_type != operand_type {
            return Err(BackendError::new(format!(
                "binary result type mismatch: expected '{operand_type}', found '{dest_type}'"
            )));
        }

        match operator {
            MirBinaryOp::Add => arithmetic(builder, is_float, operand_type).map(|kind| {
                apply_float_or_int(builder, kind, FloatKind::Add, IntKind::Add, left, right)
            }),
            MirBinaryOp::Subtract => arithmetic(builder, is_float, operand_type).map(|kind| {
                apply_float_or_int(
                    builder,
                    kind,
                    FloatKind::Subtract,
                    IntKind::Subtract,
                    left,
                    right,
                )
            }),
            MirBinaryOp::Multiply => arithmetic(builder, is_float, operand_type).map(|kind| {
                apply_float_or_int(
                    builder,
                    kind,
                    FloatKind::Multiply,
                    IntKind::Multiply,
                    left,
                    right,
                )
            }),
            MirBinaryOp::Divide => {
                arithmetic(builder, is_float, operand_type)?;
                if is_float {
                    Ok(apply_float(builder, FloatKind::Divide, left, right))
                } else if operand_type.is_signed_integer() {
                    Ok(builder.ins().sdiv(left, right))
                } else {
                    Ok(builder.ins().udiv(left, right))
                }
            }
            MirBinaryOp::Remainder => {
                if is_float || !operand_type.is_integer() {
                    return Err(BackendError::new(format!(
                        "remainder is only defined for integer types, found '{operand_type}'"
                    )));
                }
                if operand_type.is_signed_integer() {
                    Ok(builder.ins().srem(left, right))
                } else {
                    Ok(builder.ins().urem(left, right))
                }
            }
            MirBinaryOp::BitAnd | MirBinaryOp::BitOr | MirBinaryOp::BitXor => {
                if is_float || !operand_type.is_integer() {
                    return Err(BackendError::new(format!(
                        "bitwise operations require integer types, found '{operand_type}'"
                    )));
                }
                Ok(match operator {
                    MirBinaryOp::BitAnd => builder.ins().band(left, right),
                    MirBinaryOp::BitOr => builder.ins().bor(left, right),
                    MirBinaryOp::BitXor => builder.ins().bxor(left, right),
                    _ => unreachable!("bitwise match"),
                })
            }
            MirBinaryOp::Equal | MirBinaryOp::NotEqual => {
                if is_float {
                    let condition = if operator == MirBinaryOp::Equal {
                        FloatCC::Equal
                    } else {
                        FloatCC::NotEqual
                    };
                    Ok(builder.ins().fcmp(condition, left, right))
                } else if operand_type.is_integer()
                    || operand_type == MirType::Boolean
                    || operand_type == MirType::Reference
                    || operand_type == MirType::Pointer
                {
                    let condition = if operator == MirBinaryOp::Equal {
                        IntCC::Equal
                    } else {
                        IntCC::NotEqual
                    };
                    Ok(builder.ins().icmp(condition, left, right))
                } else {
                    Err(BackendError::new(format!(
                        "equality is not defined for type '{operand_type}'"
                    )))
                }
            }
            MirBinaryOp::Less
            | MirBinaryOp::LessOrEqual
            | MirBinaryOp::Greater
            | MirBinaryOp::GreaterOrEqual => {
                if is_float {
                    let condition = match operator {
                        MirBinaryOp::Less => FloatCC::LessThan,
                        MirBinaryOp::LessOrEqual => FloatCC::LessThanOrEqual,
                        MirBinaryOp::Greater => FloatCC::GreaterThan,
                        MirBinaryOp::GreaterOrEqual => FloatCC::GreaterThanOrEqual,
                        _ => unreachable!("comparison match"),
                    };
                    Ok(builder.ins().fcmp(condition, left, right))
                } else if operand_type.is_integer() || operand_type == MirType::Pointer {
                    let signed = operand_type.is_signed_integer();
                    let condition = match (operator, signed) {
                        (MirBinaryOp::Less, true) => IntCC::SignedLessThan,
                        (MirBinaryOp::LessOrEqual, true) => IntCC::SignedLessThanOrEqual,
                        (MirBinaryOp::Greater, true) => IntCC::SignedGreaterThan,
                        (MirBinaryOp::GreaterOrEqual, true) => IntCC::SignedGreaterThanOrEqual,
                        (MirBinaryOp::Less, false) => IntCC::UnsignedLessThan,
                        (MirBinaryOp::LessOrEqual, false) => IntCC::UnsignedLessThanOrEqual,
                        (MirBinaryOp::Greater, false) => IntCC::UnsignedGreaterThan,
                        (MirBinaryOp::GreaterOrEqual, false) => IntCC::UnsignedGreaterThanOrEqual,
                        _ => unreachable!("ordering match"),
                    };
                    Ok(builder.ins().icmp(condition, left, right))
                } else {
                    Err(BackendError::new(format!(
                        "ordering comparison is not defined for type '{operand_type}'"
                    )))
                }
            }
        }
    }

    fn emit_call(
        &mut self,
        builder: &mut FunctionBuilder<'_>,
        dest: Option<MirLocalId>,
        callee: MirCallee,
        arguments: &[MirLocalId],
    ) -> Result<(), BackendError> {
        match callee {
            MirCallee::Function(target_id) => {
                self.emit_direct_call(builder, dest, target_id, arguments)
            }
            MirCallee::External(external_id) => {
                self.emit_external_call(builder, dest, external_id, arguments)
            }
        }
    }

    fn emit_direct_call(
        &mut self,
        builder: &mut FunctionBuilder<'_>,
        dest: Option<MirLocalId>,
        target_id: MirFunctionId,
        arguments: &[MirLocalId],
    ) -> Result<(), BackendError> {
        let target_index = target_id.raw() as usize;
        let target =
            self.unit.functions.get(target_index).ok_or_else(|| {
                BackendError::new(format!("unknown callee function #{target_index}"))
            })?;
        if let Some(dest) = dest {
            let dest_type = self.local_type(dest)?;
            if target.return_type == MirType::Void {
                return Err(BackendError::new(format!(
                    "call to void function '{}' cannot produce a value",
                    target.name
                )));
            }
            if dest_type != target.return_type {
                return Err(BackendError::new(format!(
                    "call result type mismatch for '{}': expected '{dest_type}', found '{}'",
                    target.name, target.return_type
                )));
            }
        } else if target.return_type != MirType::Void {
            return Err(BackendError::new(format!(
                "call to function '{}' returns '{}' but has no destination",
                target.name, target.return_type
            )));
        }
        if arguments.len() != target.parameters.len() {
            return Err(BackendError::new(format!(
                "call to '{}' has {} argument(s), expected {}",
                target.name,
                arguments.len(),
                target.parameters.len()
            )));
        }
        let mut values = Vec::with_capacity(arguments.len());
        for (argument, parameter) in arguments.iter().zip(&target.parameters) {
            let (value, argument_type) = self.use_local(builder, *argument)?;
            let parameter_type = self.local_type_of(target, *parameter)?;
            if argument_type != parameter_type {
                return Err(BackendError::new(format!(
                    "argument type mismatch in call to '{}': expected '{parameter_type}', found '{argument_type}'",
                    target.name
                )));
            }
            values.push(value);
        }
        let function_id = *self.function_ids.get(target_index).ok_or_else(|| {
            BackendError::new(format!("missing function reference #{target_index}"))
        })?;
        let function_ref = self.module.declare_func_in_func(function_id, builder.func);
        let call = builder.ins().call(function_ref, &values);
        if let Some(dest) = dest {
            let result = builder
                .inst_results(call)
                .first()
                .copied()
                .ok_or_else(|| BackendError::new("function call did not produce a value"))?;
            self.define_local(builder, dest, result)?;
        }
        Ok(())
    }

    fn emit_external_call(
        &mut self,
        builder: &mut FunctionBuilder<'_>,
        dest: Option<MirLocalId>,
        external_id: MirExternalFunctionId,
        arguments: &[MirLocalId],
    ) -> Result<(), BackendError> {
        let index = external_id.raw() as usize;
        let external = self
            .unit
            .externals
            .get(index)
            .ok_or_else(|| BackendError::new(format!("unknown external function #{index}")))?;
        let symbol = external.symbol.clone();
        let parameters = external.parameters.clone();
        let return_type = external.return_type;
        if let Some(dest) = dest {
            let dest_type = self.local_type(dest)?;
            if return_type == MirType::Void {
                return Err(BackendError::new(format!(
                    "call to void extern function '{symbol}' cannot produce a value"
                )));
            }
            if dest_type != return_type {
                return Err(BackendError::new(format!(
                    "extern call result type mismatch for '{symbol}': expected '{dest_type}', found '{return_type}'"
                )));
            }
        } else if return_type != MirType::Void {
            return Err(BackendError::new(format!(
                "extern call to '{symbol}' returns '{return_type}' but has no destination"
            )));
        }
        if arguments.len() != parameters.len() {
            return Err(BackendError::new(format!(
                "extern call to '{symbol}' has {} argument(s), expected {}",
                arguments.len(),
                parameters.len()
            )));
        }
        let mut values = Vec::with_capacity(arguments.len());
        for (argument, parameter_type) in arguments.iter().zip(&parameters) {
            let (value, argument_type) = self.use_local(builder, *argument)?;
            if argument_type != *parameter_type {
                return Err(BackendError::new(format!(
                    "argument type mismatch in extern call to '{symbol}': expected '{parameter_type}', found '{argument_type}'"
                )));
            }
            values.push(value);
        }
        let function_id = *self.external_ids.get(index).ok_or_else(|| {
            BackendError::new(format!("missing external function reference #{index}"))
        })?;
        let function_ref = self.module.declare_func_in_func(function_id, builder.func);
        let call = builder.ins().call(function_ref, &values);
        if let Some(dest) = dest {
            let result =
                builder.inst_results(call).first().copied().ok_or_else(|| {
                    BackendError::new("extern function call did not produce a value")
                })?;
            self.define_local(builder, dest, result)?;
        }
        Ok(())
    }

    fn local_type_of(
        &self,
        function: &MirFunction,
        id: MirLocalId,
    ) -> Result<MirType, BackendError> {
        function.local(id).map(|local| local.ty).ok_or_else(|| {
            BackendError::new(format!(
                "unknown local #{} in function '{}'",
                id.raw(),
                function.name
            ))
        })
    }

    fn emit_print_value(
        &mut self,
        builder: &mut FunctionBuilder<'_>,
        value: Value,
        ty: MirType,
    ) -> Result<(), BackendError> {
        match ty {
            MirType::Boolean => {
                let extended = builder.ins().uextend(types::I32, value);
                self.call_runtime(builder, self.runtime.print_bool, &[extended]);
            }
            MirType::Char => {
                self.call_runtime(builder, self.runtime.print_char, &[value]);
            }
            MirType::Float => {
                self.call_runtime(builder, self.runtime.print_f32, &[value]);
            }
            MirType::Double => {
                self.call_runtime(builder, self.runtime.print_f64, &[value]);
            }
            MirType::Reference => {
                self.call_runtime(builder, self.runtime.print_str, &[value]);
            }
            MirType::Pointer => {
                return Err(BackendError::new(
                    "cannot print a raw pointer value in code generation",
                ));
            }
            ty if ty.is_signed_integer() => {
                let cl_type = mir_cl_type(ty, self.pointer_type)?;
                let extended = if cl_type == types::I64 {
                    value
                } else {
                    builder.ins().sextend(types::I64, value)
                };
                self.call_runtime(builder, self.runtime.print_i64, &[extended]);
            }
            ty if ty.is_unsigned_integer() => {
                let cl_type = mir_cl_type(ty, self.pointer_type)?;
                let extended = if cl_type == types::I64 {
                    value
                } else {
                    builder.ins().uextend(types::I64, value)
                };
                self.call_runtime(builder, self.runtime.print_u64, &[extended]);
            }
            MirType::Void => {
                return Err(BackendError::new("cannot print a void value"));
            }
            MirType::Int => unreachable!("handled by signed integer arm"),
            MirType::Short => unreachable!("handled by signed integer arm"),
            MirType::Byte => unreachable!("handled by signed integer arm"),
            MirType::Long => unreachable!("handled by signed integer arm"),
            MirType::Isize => unreachable!("handled by signed integer arm"),
            MirType::U8 => unreachable!("handled by unsigned integer arm"),
            MirType::U16 => unreachable!("handled by unsigned integer arm"),
            MirType::U32 => unreachable!("handled by unsigned integer arm"),
            MirType::U64 => unreachable!("handled by unsigned integer arm"),
            MirType::Usize => unreachable!("handled by unsigned integer arm"),
        }
        Ok(())
    }

    fn call_runtime(
        &mut self,
        builder: &mut FunctionBuilder<'_>,
        function_id: FuncId,
        arguments: &[Value],
    ) {
        let function_ref = self.module.declare_func_in_func(function_id, builder.func);
        builder.ins().call(function_ref, arguments);
    }

    fn call_runtime_value(
        &mut self,
        builder: &mut FunctionBuilder<'_>,
        function_id: FuncId,
        arguments: &[Value],
    ) -> Result<Value, BackendError> {
        let function_ref = self.module.declare_func_in_func(function_id, builder.func);
        let call = builder.ins().call(function_ref, arguments);
        builder
            .inst_results(call)
            .first()
            .copied()
            .ok_or_else(|| BackendError::new("runtime helper did not produce a value"))
    }

    fn emit_terminator(
        &mut self,
        builder: &mut FunctionBuilder<'_>,
        terminator: &MirTerminator,
    ) -> Result<(), BackendError> {
        match terminator {
            MirTerminator::Return { value, .. } => {
                if let Some(value) = value {
                    if self.function.return_type == MirType::Void {
                        return Err(BackendError::new(format!(
                            "void function '{}' cannot return a value",
                            self.function.name
                        )));
                    }
                    let (returned, returned_type) = self.use_local(builder, *value)?;
                    if returned_type != self.function.return_type {
                        return Err(BackendError::new(format!(
                            "return type mismatch in function '{}': expected '{}', found '{returned_type}'",
                            self.function.name, self.function.return_type
                        )));
                    }
                    builder.ins().return_(&[returned]);
                } else {
                    if self.function.return_type != MirType::Void {
                        return Err(BackendError::new(format!(
                            "non-void function '{}' must return a value",
                            self.function.name
                        )));
                    }
                    builder.ins().return_(&[]);
                }
            }
            MirTerminator::Jump { target, .. } => {
                let target_block = self.block(*target)?;
                builder.ins().jump(target_block, &[]);
            }
            MirTerminator::Branch {
                condition,
                then_block,
                else_block,
                ..
            } => {
                let (condition_value, condition_type) = self.use_local(builder, *condition)?;
                if condition_type != MirType::Boolean {
                    return Err(BackendError::new(format!(
                        "branch condition in function '{}' must be boolean, found '{condition_type}'",
                        self.function.name
                    )));
                }
                let then_block = self.block(*then_block)?;
                let else_block = self.block(*else_block)?;
                builder
                    .ins()
                    .brif(condition_value, then_block, &[], else_block, &[]);
            }
            MirTerminator::Trap { .. } => {
                let trap_code = TrapCode::user(1)
                    .ok_or_else(|| BackendError::new("failed to construct trap code"))?;
                builder.ins().trap(trap_code);
            }
        }
        Ok(())
    }
}

fn field_offset(offset: u64) -> Result<i32, BackendError> {
    i32::try_from(offset).map_err(|_| {
        BackendError::new(format!(
            "field offset {offset} cannot be represented as a memory displacement"
        ))
    })
}

fn integer_constant_bits(cl_type: ClType, value: u64) -> u64 {
    let mask = if cl_type == types::I8 {
        u64::from(u8::MAX)
    } else if cl_type == types::I16 {
        u64::from(u16::MAX)
    } else if cl_type == types::I32 {
        u64::from(u32::MAX)
    } else {
        u64::MAX
    };
    value & mask
}

fn integer_width(ty: MirType, pointer_type: ClType) -> u32 {
    if matches!(ty, MirType::Isize | MirType::Usize) {
        return pointer_type.bits();
    }
    match ty {
        MirType::Byte | MirType::U8 | MirType::Boolean => 8,
        MirType::Short | MirType::U16 => 16,
        MirType::Int | MirType::U32 | MirType::Char => 32,
        MirType::Long | MirType::U64 => 64,
        MirType::Isize | MirType::Usize | MirType::Reference | MirType::Pointer => {
            pointer_type.bits()
        }
        MirType::Float => 32,
        MirType::Double => 64,
        MirType::Void => 0,
    }
}

#[derive(Clone, Copy)]
enum ArithmeticKind {
    Float,
    IntegerSigned,
    IntegerUnsigned,
}

fn arithmetic(
    _builder: &FunctionBuilder<'_>,
    is_float: bool,
    operand_type: MirType,
) -> Result<ArithmeticKind, BackendError> {
    if is_float {
        return Ok(ArithmeticKind::Float);
    }
    // Raw pointers are pointer-width scalars; only the pointer arithmetic
    // emitted by MIR lowering reaches here (ADR 0024).
    if operand_type == MirType::Pointer {
        return Ok(ArithmeticKind::IntegerUnsigned);
    }
    if !operand_type.is_integer() {
        return Err(BackendError::new(format!(
            "arithmetic is not defined for type '{operand_type}'"
        )));
    }
    Ok(if operand_type.is_signed_integer() {
        ArithmeticKind::IntegerSigned
    } else {
        ArithmeticKind::IntegerUnsigned
    })
}

#[derive(Clone, Copy)]
enum FloatKind {
    Add,
    Subtract,
    Multiply,
    Divide,
}

#[derive(Clone, Copy)]
enum IntKind {
    Add,
    Subtract,
    Multiply,
}

fn apply_float_or_int(
    builder: &mut FunctionBuilder<'_>,
    kind: ArithmeticKind,
    float_kind: FloatKind,
    int_kind: IntKind,
    left: Value,
    right: Value,
) -> Value {
    match kind {
        ArithmeticKind::Float => apply_float(builder, float_kind, left, right),
        ArithmeticKind::IntegerSigned | ArithmeticKind::IntegerUnsigned => {
            apply_int(builder, int_kind, left, right)
        }
    }
}

fn apply_float(
    builder: &mut FunctionBuilder<'_>,
    kind: FloatKind,
    left: Value,
    right: Value,
) -> Value {
    match kind {
        FloatKind::Add => builder.ins().fadd(left, right),
        FloatKind::Subtract => builder.ins().fsub(left, right),
        FloatKind::Multiply => builder.ins().fmul(left, right),
        FloatKind::Divide => builder.ins().fdiv(left, right),
    }
}

fn apply_int(builder: &mut FunctionBuilder<'_>, kind: IntKind, left: Value, right: Value) -> Value {
    match kind {
        IntKind::Add => builder.ins().iadd(left, right),
        IntKind::Subtract => builder.ins().isub(left, right),
        IntKind::Multiply => builder.ins().imul(left, right),
    }
}
