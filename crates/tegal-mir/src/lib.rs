//! Backend-neutral mid-level intermediate representation for Tegal.
//!
//! MIR is lowered from typed HIR by `tegal-mir` and is the input contract for
//! native backends. It uses typed IDs, explicit control-flow blocks, explicit
//! conversion instructions, and keeps source spans for diagnostics and future
//! debug information. It contains no Cranelift, LLVM, or other backend types.
//!
//! The initial Phase 3 lowering subset covers static functions, primitive
//! values, `String` and other reference values as opaque pointers, locals,
//! assignment, unary and binary operations, short-circuit logical operators,
//! `if`/`else`, `while`, `break`, `continue`, `return`, calls between static
//! functions, and the `print`/`println` builtins. Instance methods,
//! constructors, fields, object construction, and arrays are not yet lowered.

use std::collections::HashMap;
use std::fmt;

use tegal_ast::{
    AssignmentOperator, BinaryOperator, Literal, PrimitiveType, TypeDeclKind, UnaryOperator,
};
use tegal_diagnostics::{Diagnostic, DiagnosticCode, Severity};
use tegal_hir::{
    BuiltinFunction, CallTarget, FunctionId, HirExpr, HirExprKind, HirFunction, HirStatement,
    HirUnit, LocalId, Type, TypeDefId, TypeKind,
};
use tegal_source::SourceSpan;

pub mod dump;

/// Identifies a function within one [`MirUnit`].
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct MirFunctionId(u32);

impl MirFunctionId {
    /// Creates an ID from its raw index.
    #[must_use]
    pub const fn new(raw: u32) -> Self {
        Self(raw)
    }

    /// Returns the raw index.
    #[must_use]
    pub const fn raw(self) -> u32 {
        self.0
    }
}

/// Identifies a local variable, parameter, or temporary within one
/// [`MirFunction`].
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct MirLocalId(u32);

impl MirLocalId {
    /// Creates an ID from its raw index.
    #[must_use]
    pub const fn new(raw: u32) -> Self {
        Self(raw)
    }

    /// Returns the raw index.
    #[must_use]
    pub const fn raw(self) -> u32 {
        self.0
    }
}

/// Identifies a basic block within one [`MirFunction`].
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct MirBlockId(u32);

impl MirBlockId {
    /// Creates an ID from its raw index.
    #[must_use]
    pub const fn new(raw: u32) -> Self {
        Self(raw)
    }

    /// Returns the raw index.
    #[must_use]
    pub const fn raw(self) -> u32 {
        self.0
    }
}

/// A backend-neutral Tegal value type.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum MirType {
    /// No value.
    Void,
    /// `boolean`
    Boolean,
    /// `byte`
    Byte,
    /// `short`
    Short,
    /// `int`
    Int,
    /// `long`
    Long,
    /// `u8`
    U8,
    /// `u16`
    U16,
    /// `u32`
    U32,
    /// `u64`
    U64,
    /// `isize`
    Isize,
    /// `usize`
    Usize,
    /// `float`
    Float,
    /// `double`
    Double,
    /// `char`
    Char,
    /// An opaque pointer to a reference value such as `String` or an array.
    Reference,
}

impl MirType {
    /// Returns whether this is a signed integer type.
    #[must_use]
    pub const fn is_signed_integer(self) -> bool {
        matches!(
            self,
            Self::Byte | Self::Short | Self::Int | Self::Long | Self::Isize
        )
    }

    /// Returns whether this is an unsigned integer type (including `char`).
    #[must_use]
    pub const fn is_unsigned_integer(self) -> bool {
        matches!(
            self,
            Self::U8 | Self::U16 | Self::U32 | Self::U64 | Self::Usize | Self::Char
        )
    }

    /// Returns whether this is any integer type.
    #[must_use]
    pub const fn is_integer(self) -> bool {
        self.is_signed_integer() || self.is_unsigned_integer()
    }

    /// Returns whether this is a floating-point type.
    #[must_use]
    pub const fn is_float(self) -> bool {
        matches!(self, Self::Float | Self::Double)
    }

    /// Returns whether this is an opaque reference type.
    #[must_use]
    pub const fn is_reference(self) -> bool {
        matches!(self, Self::Reference)
    }
}

impl fmt::Display for MirType {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Void => "void",
            Self::Boolean => "boolean",
            Self::Byte => "byte",
            Self::Short => "short",
            Self::Int => "int",
            Self::Long => "long",
            Self::U8 => "u8",
            Self::U16 => "u16",
            Self::U32 => "u32",
            Self::U64 => "u64",
            Self::Isize => "isize",
            Self::Usize => "usize",
            Self::Float => "float",
            Self::Double => "double",
            Self::Char => "char",
            Self::Reference => "ref",
        })
    }
}

/// A constant value in MIR.
#[derive(Clone, Debug, PartialEq)]
pub enum MirConst {
    /// An integer value; the destination local's type determines its width.
    Integer(i64),
    /// A floating-point value; the destination local's type determines its width.
    Float(f64),
    /// A boolean value.
    Boolean(bool),
    /// A character scalar value.
    Char(char),
    /// A string literal; stored as a null-terminated UTF-8 string by backends.
    String(String),
    /// The null reference.
    Null,
}

/// A unary MIR operation.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum MirUnaryOp {
    /// Arithmetic negation.
    Negate,
    /// Logical negation of a boolean.
    Not,
    /// Bitwise complement of an integer.
    BitNot,
}

impl MirUnaryOp {
    /// Returns a stable mnemonic for dumps and diagnostics.
    #[must_use]
    pub const fn mnemonic(self) -> &'static str {
        match self {
            Self::Negate => "neg",
            Self::Not => "not",
            Self::BitNot => "bitnot",
        }
    }
}

/// A binary MIR operation.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum MirBinaryOp {
    /// Arithmetic addition.
    Add,
    /// Arithmetic subtraction.
    Subtract,
    /// Arithmetic multiplication.
    Multiply,
    /// Arithmetic or floating-point division.
    Divide,
    /// Integer remainder.
    Remainder,
    /// Bitwise and.
    BitAnd,
    /// Bitwise or.
    BitOr,
    /// Bitwise xor.
    BitXor,
    /// Equality comparison.
    Equal,
    /// Inequality comparison.
    NotEqual,
    /// Less-than comparison.
    Less,
    /// Less-than-or-equal comparison.
    LessOrEqual,
    /// Greater-than comparison.
    Greater,
    /// Greater-than-or-equal comparison.
    GreaterOrEqual,
}

impl MirBinaryOp {
    /// Returns a stable mnemonic for dumps and diagnostics.
    #[must_use]
    pub const fn mnemonic(self) -> &'static str {
        match self {
            Self::Add => "add",
            Self::Subtract => "sub",
            Self::Multiply => "mul",
            Self::Divide => "div",
            Self::Remainder => "rem",
            Self::BitAnd => "and",
            Self::BitOr => "or",
            Self::BitXor => "xor",
            Self::Equal => "eq",
            Self::NotEqual => "ne",
            Self::Less => "lt",
            Self::LessOrEqual => "le",
            Self::Greater => "gt",
            Self::GreaterOrEqual => "ge",
        }
    }
}

/// The callee of a MIR call instruction.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum MirCallee {
    /// A function defined in the same unit.
    Function(MirFunctionId),
}

/// A MIR instruction. Instructions write their result to a local when they
/// produce a value.
#[derive(Clone, Debug, PartialEq)]
pub enum MirInstruction {
    /// Assigns a constant to `dest`.
    Const {
        /// The destination local.
        dest: MirLocalId,
        /// The constant value.
        value: MirConst,
        /// The originating source span.
        span: SourceSpan,
    },
    /// Copies a local into `dest`.
    Copy {
        /// The destination local.
        dest: MirLocalId,
        /// The source local.
        source: MirLocalId,
        /// The originating source span.
        span: SourceSpan,
    },
    /// Converts `source` to the type of `dest`.
    Cast {
        /// The destination local.
        dest: MirLocalId,
        /// The source local.
        source: MirLocalId,
        /// The originating source span.
        span: SourceSpan,
    },
    /// Applies a unary operation.
    Unary {
        /// The destination local.
        dest: MirLocalId,
        /// The operation.
        operator: MirUnaryOp,
        /// The operand local.
        operand: MirLocalId,
        /// The originating source span.
        span: SourceSpan,
    },
    /// Applies a binary operation. Both operands must already have the same
    /// type; comparison results have type [`MirType::Boolean`].
    Binary {
        /// The destination local.
        dest: MirLocalId,
        /// The operation.
        operator: MirBinaryOp,
        /// The left operand local.
        left: MirLocalId,
        /// The right operand local.
        right: MirLocalId,
        /// The originating source span.
        span: SourceSpan,
    },
    /// Calls a function.
    Call {
        /// The destination local for a non-void result.
        dest: Option<MirLocalId>,
        /// The callee.
        callee: MirCallee,
        /// Argument locals in source order.
        arguments: Vec<MirLocalId>,
        /// The originating source span.
        span: SourceSpan,
    },
    /// Writes a value (or just a newline) using the `print`/`println`
    /// builtins.
    Print {
        /// Whether to append a newline.
        newline: bool,
        /// The value local, or `None` for `println()`.
        value: Option<MirLocalId>,
        /// The originating source span.
        span: SourceSpan,
    },
}

impl MirInstruction {
    /// Returns the originating source span of this instruction.
    #[must_use]
    pub const fn span(&self) -> SourceSpan {
        match self {
            Self::Const { span, .. }
            | Self::Copy { span, .. }
            | Self::Cast { span, .. }
            | Self::Unary { span, .. }
            | Self::Binary { span, .. }
            | Self::Call { span, .. }
            | Self::Print { span, .. } => *span,
        }
    }
}

/// A MIR basic-block terminator.
#[derive(Clone, Debug, PartialEq)]
pub enum MirTerminator {
    /// Returns from the function.
    Return {
        /// The returned local, if any.
        value: Option<MirLocalId>,
        /// The originating source span.
        span: SourceSpan,
    },
    /// Jumps unconditionally to another block.
    Jump {
        /// The target block.
        target: MirBlockId,
        /// The originating source span.
        span: SourceSpan,
    },
    /// Branches on a boolean condition.
    Branch {
        /// The condition local.
        condition: MirLocalId,
        /// The block taken when the condition is true.
        then_block: MirBlockId,
        /// The block taken when the condition is false.
        else_block: MirBlockId,
        /// The originating source span.
        span: SourceSpan,
    },
    /// Deliberately traps; used for unreachable fallthrough.
    Trap {
        /// The originating source span.
        span: SourceSpan,
    },
}

impl MirTerminator {
    /// Returns the originating source span of this terminator.
    #[must_use]
    pub const fn span(&self) -> SourceSpan {
        match self {
            Self::Return { span, .. }
            | Self::Jump { span, .. }
            | Self::Branch { span, .. }
            | Self::Trap { span, .. } => *span,
        }
    }
}

/// A MIR basic block.
#[derive(Clone, Debug, PartialEq)]
pub struct MirBlock {
    /// The block ID.
    pub id: MirBlockId,
    /// Instructions in execution order.
    pub instructions: Vec<MirInstruction>,
    /// The block terminator.
    pub terminator: MirTerminator,
}

/// A MIR local variable, parameter, or temporary.
#[derive(Clone, Debug, PartialEq)]
pub struct MirLocal {
    /// The local ID.
    pub id: MirLocalId,
    /// The source-level name, when this local came from a parameter or local
    /// declaration. Temporaries have no name.
    pub name: Option<String>,
    /// The local type.
    pub ty: MirType,
}

/// A lowered MIR function.
#[derive(Clone, Debug, PartialEq)]
pub struct MirFunction {
    /// The function ID.
    pub id: MirFunctionId,
    /// The object-file symbol name.
    pub symbol: String,
    /// A deterministic display name for dumps and diagnostics.
    pub name: String,
    /// Whether the symbol is exported from the object file.
    pub exported: bool,
    /// Parameter locals in source order.
    pub parameters: Vec<MirLocalId>,
    /// All locals, parameters, and temporaries in declaration order.
    pub locals: Vec<MirLocal>,
    /// The return type.
    pub return_type: MirType,
    /// Basic blocks; block zero is the entry block.
    pub blocks: Vec<MirBlock>,
    /// The declaration source span.
    pub span: SourceSpan,
}

impl MirFunction {
    /// Looks up a local by ID.
    #[must_use]
    pub fn local(&self, id: MirLocalId) -> Option<&MirLocal> {
        self.locals.get(id.raw() as usize)
    }

    /// Looks up a block by ID.
    #[must_use]
    pub fn block(&self, id: MirBlockId) -> Option<&MirBlock> {
        self.blocks.get(id.raw() as usize)
    }
}

/// A lowered MIR unit.
#[derive(Clone, Debug, PartialEq)]
pub struct MirUnit {
    /// Functions in deterministic order.
    pub functions: Vec<MirFunction>,
}

impl MirUnit {
    /// Looks up a function by ID.
    #[must_use]
    pub fn function(&self, id: MirFunctionId) -> Option<&MirFunction> {
        self.functions.get(id.raw() as usize)
    }
}

/// Lowers a type-checked HIR unit into MIR.
///
/// Returns all code-generation diagnostics collected while lowering. The
/// initial Phase 3 subset is intentionally partial; unsupported constructs
/// produce `TGL-E3001`, and entry-point problems produce `TGL-E3002`.
pub fn lower(unit: &HirUnit) -> Result<MirUnit, Vec<Diagnostic>> {
    Lowerer::new(unit).run()
}

struct Lowerer<'a> {
    unit: &'a HirUnit,
    function_map: HashMap<FunctionId, MirFunctionId>,
    diagnostics: Vec<Diagnostic>,
}

impl<'a> Lowerer<'a> {
    fn new(unit: &'a HirUnit) -> Self {
        Self {
            unit,
            function_map: HashMap::new(),
            diagnostics: Vec::new(),
        }
    }

    fn run(mut self) -> Result<MirUnit, Vec<Diagnostic>> {
        self.check_unsupported_static_fields();

        for function in &self.unit.functions {
            if function.is_static
                && !function.is_constructor
                && !function.is_abstract
                && function.body.is_some()
            {
                let id = MirFunctionId::new(self.function_map.len() as u32);
                self.function_map.insert(function.id, id);
            }
        }

        let mut functions = Vec::new();
        for function in &self.unit.functions {
            let Some(id) = self.function_map.get(&function.id).copied() else {
                continue;
            };
            match self.lower_function(function, id) {
                Ok(lowered) => functions.push(lowered),
                Err(error) => {
                    if let Some(diagnostic) = error.into_diagnostic() {
                        self.diagnostics.push(diagnostic);
                    }
                }
            }
        }

        if let Some(entry_id) = self.validate_entry_point() {
            if let Some(wrapper) = self.lower_entry_wrapper(entry_id) {
                functions.push(wrapper);
            }
        }

        if self.diagnostics.is_empty() {
            Ok(MirUnit { functions })
        } else {
            Err(self.diagnostics)
        }
    }

    fn check_unsupported_static_fields(&mut self) {
        for type_decl in &self.unit.types {
            for field in &type_decl.fields {
                if field.is_static && field.initializer.is_some() {
                    if let Some(diagnostic) = make_diagnostic(
                        "TGL-E3001",
                        format!(
                            "static field '{}' initializers are not supported by code generation yet",
                            field.name
                        ),
                        Some(field.span),
                    ) {
                        self.diagnostics.push(diagnostic);
                    }
                }
            }
        }
    }

    fn lower_function(
        &mut self,
        function: &HirFunction,
        id: MirFunctionId,
    ) -> Result<MirFunction, LowerError> {
        let return_type = map_type(self.unit, &function.return_type).ok_or_else(|| {
            LowerError::new(
                "TGL-E3001",
                format!(
                    "return type '{}' of function '{}' is not supported by code generation yet",
                    function.return_type, function.name
                ),
                function.span,
            )
        })?;
        if return_type != MirType::Void && return_type == MirType::Reference {
            // Reference returns are allowed once reference values are supported;
            // keep them as opaque pointer values.
        }

        let owner_name = self
            .unit
            .type_decl(function.owner)
            .map_or("<unknown>", |type_decl| type_decl.name.as_str());

        let mut lower = FnLower::new(self.unit, function, &self.function_map, return_type)?;
        lower.lower_body(function)?;
        let (parameters, locals, blocks) = lower.finish(function)?;
        Ok(MirFunction {
            id,
            symbol: format!("tegal_fn_{}", id.raw()),
            name: format!("{owner_name}.{}", function.name),
            exported: false,
            parameters,
            locals,
            return_type,
            blocks,
            span: function.span,
        })
    }

    fn validate_entry_point(&mut self) -> Option<FunctionId> {
        let candidate_ids: Vec<FunctionId> = self
            .unit
            .functions
            .iter()
            .filter(|function| function.name == "main")
            .map(|function| function.id)
            .collect();
        let Some(&first_id) = candidate_ids.first() else {
            self.push_entry_error(
                "program has no 'main' function; expected 'static void main()' or 'static void main(String[] args)'"
                    .to_owned(),
                None,
            );
            return None;
        };
        if candidate_ids.len() > 1 {
            let span = self
                .unit
                .function(candidate_ids[1])
                .map(|function| function.span);
            self.push_entry_error(
                "multiple 'main' functions are not supported".to_owned(),
                span,
            );
            return None;
        }
        let candidate = self.unit.function(first_id)?;
        let span = candidate.span;
        let is_static = candidate.is_static;
        let is_constructor = candidate.is_constructor;
        let returns_void = is_void_type(&candidate.return_type);
        let valid_parameters = candidate.parameters.is_empty()
            || (candidate.parameters.len() == 1 && is_string_array(&candidate.parameters[0].ty));
        let has_body = candidate.body.is_some();
        let generated = self.function_map.contains_key(&first_id);
        if !is_static || is_constructor {
            self.push_entry_error(
                "entry point 'main' must be a static method".to_owned(),
                Some(span),
            );
            return None;
        }
        if !returns_void {
            self.push_entry_error("entry point 'main' must return void".to_owned(), Some(span));
            return None;
        }
        if !valid_parameters {
            self.push_entry_error(
                "entry point 'main' must take no parameters or one String[] parameter".to_owned(),
                Some(span),
            );
            return None;
        }
        if !has_body || !generated {
            self.push_entry_error(
                "entry point 'main' has no code generated".to_owned(),
                Some(span),
            );
            return None;
        }
        Some(first_id)
    }

    fn push_entry_error(&mut self, message: String, span: Option<SourceSpan>) {
        if let Some(diagnostic) = make_diagnostic("TGL-E3002", message, span) {
            self.diagnostics.push(diagnostic);
        }
    }

    fn lower_entry_wrapper(&self, entry_function_id: FunctionId) -> Option<MirFunction> {
        let entry = self.unit.function(entry_function_id)?;
        let entry_id = *self.function_map.get(&entry_function_id)?;
        let id = MirFunctionId::new(self.function_map.len() as u32);
        let mut locals = Vec::new();
        let mut instructions = Vec::new();
        let mut arguments = Vec::new();
        if !entry.parameters.is_empty() {
            let argument_local = MirLocalId::new(0);
            locals.push(MirLocal {
                id: argument_local,
                name: Some("args".to_owned()),
                ty: MirType::Reference,
            });
            instructions.push(MirInstruction::Const {
                dest: argument_local,
                value: MirConst::Null,
                span: entry.span,
            });
            arguments.push(argument_local);
        }
        let zero_local = MirLocalId::new(locals.len() as u32);
        locals.push(MirLocal {
            id: zero_local,
            name: None,
            ty: MirType::Int,
        });
        instructions.push(MirInstruction::Const {
            dest: zero_local,
            value: MirConst::Integer(0),
            span: entry.span,
        });
        instructions.push(MirInstruction::Call {
            dest: None,
            callee: MirCallee::Function(entry_id),
            arguments,
            span: entry.span,
        });
        Some(MirFunction {
            id,
            symbol: "main".to_owned(),
            name: "<entry wrapper>".to_owned(),
            exported: true,
            parameters: Vec::new(),
            locals,
            return_type: MirType::Int,
            blocks: vec![MirBlock {
                id: MirBlockId::new(0),
                instructions,
                terminator: MirTerminator::Return {
                    value: Some(zero_local),
                    span: entry.span,
                },
            }],
            span: entry.span,
        })
    }
}

fn is_void_type(ty: &Type) -> bool {
    ty.array_dimensions == 0 && matches!(ty.kind, TypeKind::Primitive(PrimitiveType::Void))
}

fn is_string_array(ty: &Type) -> bool {
    ty.array_dimensions == 1
        && matches!(
            &ty.kind,
            TypeKind::Named {
                definition: None,
                name,
                arguments,
            } if name == "String" && arguments.is_empty()
        )
}

fn map_type(unit: &HirUnit, ty: &Type) -> Option<MirType> {
    if ty.array_dimensions > 0 {
        let supported_element = match &ty.kind {
            TypeKind::Primitive(primitive) => *primitive != PrimitiveType::Void,
            TypeKind::Named {
                definition: None,
                name,
                arguments,
            } => name == "String" && arguments.is_empty(),
            TypeKind::Null | TypeKind::Error => false,
            _ => false,
        };
        return supported_element.then_some(MirType::Reference);
    }
    if let Some(primitive) = ty.primitive_type() {
        return match primitive {
            PrimitiveType::Void => Some(MirType::Void),
            PrimitiveType::Boolean => Some(MirType::Boolean),
            PrimitiveType::Byte => Some(MirType::Byte),
            PrimitiveType::Short => Some(MirType::Short),
            PrimitiveType::Int => Some(MirType::Int),
            PrimitiveType::Long => Some(MirType::Long),
            PrimitiveType::U8 => Some(MirType::U8),
            PrimitiveType::U16 => Some(MirType::U16),
            PrimitiveType::U32 => Some(MirType::U32),
            PrimitiveType::U64 => Some(MirType::U64),
            PrimitiveType::Isize => Some(MirType::Isize),
            PrimitiveType::Usize => Some(MirType::Usize),
            PrimitiveType::Float => Some(MirType::Float),
            PrimitiveType::Double => Some(MirType::Double),
            PrimitiveType::Char => Some(MirType::Char),
        };
    }
    match &ty.kind {
        TypeKind::Named {
            definition: Some(definition),
            arguments,
            ..
        } if arguments.is_empty() => {
            // Enum values are represented by their declaration-order ordinal.
            let is_enum = unit
                .type_decl(*definition)
                .is_some_and(|declaration| declaration.kind == TypeDeclKind::Enum);
            is_enum.then_some(MirType::Int)
        }
        TypeKind::Named {
            definition: None,
            name,
            arguments,
        } if name == "String" && arguments.is_empty() => Some(MirType::Reference),
        TypeKind::Null => Some(MirType::Reference),
        _ => None,
    }
}

/// Whether a value of `from` can be implicitly converted to `to`, matching
/// the Phase 2 widening rules in `tegal-typeck`.
fn can_convert(from: MirType, to: MirType) -> bool {
    use MirType::{Byte, Double, Float, Int, Long, Short, U8, U16, U32, U64};
    if from == to {
        return true;
    }
    if from == MirType::Reference && to == MirType::Reference {
        return true;
    }
    matches!(
        (to, from),
        (Short, Byte)
            | (Int, Byte | Short)
            | (Long, Byte | Short | Int)
            | (U16, U8)
            | (U32, U8 | U16)
            | (U64, U8 | U16 | U32)
            | (Double, Float)
            | (Float, Byte | Short | Int | Long | U8 | U16 | U32 | U64)
            | (Double, Byte | Short | Int | Long | U8 | U16 | U32 | U64)
    )
}

fn common_numeric_type(left: MirType, right: MirType) -> Option<MirType> {
    if left == right {
        return Some(left);
    }
    if can_convert(left, right) {
        return Some(right);
    }
    if can_convert(right, left) {
        return Some(left);
    }
    None
}

type LoweredBody = (Vec<MirLocalId>, Vec<MirLocal>, Vec<MirBlock>);

struct LowerError {
    code: &'static str,
    message: String,
    span: SourceSpan,
}

impl LowerError {
    fn new(code: &'static str, message: String, span: SourceSpan) -> Self {
        Self {
            code,
            message,
            span,
        }
    }

    fn into_diagnostic(self) -> Option<Diagnostic> {
        make_diagnostic(self.code, self.message, Some(self.span))
    }
}

fn make_diagnostic(code: &str, message: String, span: Option<SourceSpan>) -> Option<Diagnostic> {
    let code = DiagnosticCode::parse(code).ok()?;
    let mut diagnostic = Diagnostic::new(code, Severity::Error, message);
    if let Some(span) = span {
        diagnostic = diagnostic.with_primary_span(span);
    }
    Some(diagnostic)
}

struct LoopTargets {
    break_block: MirBlockId,
    continue_block: MirBlockId,
}

struct BlockBuilder {
    id: MirBlockId,
    instructions: Vec<MirInstruction>,
    terminator: Option<MirTerminator>,
}

struct FnLower<'a> {
    unit: &'a HirUnit,
    function_map: &'a HashMap<FunctionId, MirFunctionId>,
    return_type: MirType,
    locals: Vec<MirLocal>,
    local_map: HashMap<LocalId, MirLocalId>,
    blocks: Vec<BlockBuilder>,
    current: Option<MirBlockId>,
    loop_stack: Vec<LoopTargets>,
}

impl<'a> FnLower<'a> {
    fn new(
        unit: &'a HirUnit,
        function: &'a HirFunction,
        function_map: &'a HashMap<FunctionId, MirFunctionId>,
        return_type: MirType,
    ) -> Result<Self, LowerError> {
        let mut lower = Self {
            unit,
            function_map,
            return_type,
            locals: Vec::new(),
            local_map: HashMap::new(),
            blocks: Vec::new(),
            current: Some(MirBlockId::new(0)),
            loop_stack: Vec::new(),
        };
        lower.push_block();
        for parameter in &function.parameters {
            let ty = map_type(unit, &parameter.ty).ok_or_else(|| {
                LowerError::new(
                    "TGL-E3001",
                    format!(
                        "parameter '{}' has type '{}', which is not supported by code generation yet",
                        parameter.name, parameter.ty
                    ),
                    parameter.span,
                )
            })?;
            if ty == MirType::Void {
                return Err(LowerError::new(
                    "TGL-E3001",
                    format!("parameter '{}' cannot have type void", parameter.name),
                    parameter.span,
                ));
            }
            let local = lower.declare_local(Some(parameter.name.clone()), ty);
            lower.local_map.insert(parameter.local, local);
        }
        Ok(lower)
    }

    fn push_block(&mut self) -> MirBlockId {
        let id = MirBlockId::new(self.blocks.len() as u32);
        self.blocks.push(BlockBuilder {
            id,
            instructions: Vec::new(),
            terminator: None,
        });
        id
    }

    fn declare_local(&mut self, name: Option<String>, ty: MirType) -> MirLocalId {
        let id = MirLocalId::new(self.locals.len() as u32);
        self.locals.push(MirLocal { id, name, ty });
        id
    }

    fn emit(&mut self, instruction: MirInstruction) {
        if let Some(current) = self.current {
            self.blocks[current.raw() as usize]
                .instructions
                .push(instruction);
        }
    }

    fn terminate(&mut self, terminator: MirTerminator) {
        if let Some(current) = self.current.take() {
            self.blocks[current.raw() as usize].terminator = Some(terminator);
        }
    }

    fn lower_body(&mut self, function: &HirFunction) -> Result<(), LowerError> {
        let Some(body) = &function.body else {
            return Err(LowerError::new(
                "TGL-E3003",
                format!("function '{}' has no body", function.name),
                function.span,
            ));
        };
        for statement in &body.statements {
            if self.current.is_none() {
                break;
            }
            self.lower_statement(statement)?;
        }
        if let Some(current) = self.current.take() {
            let span = body.span;
            let terminator = if self.return_type == MirType::Void {
                MirTerminator::Return { value: None, span }
            } else {
                MirTerminator::Trap { span }
            };
            self.blocks[current.raw() as usize].terminator = Some(terminator);
        }
        Ok(())
    }

    fn finish(mut self, function: &HirFunction) -> Result<LoweredBody, LowerError> {
        let mut blocks = Vec::with_capacity(self.blocks.len());
        for block in self.blocks.drain(..) {
            let Some(terminator) = block.terminator else {
                return Err(LowerError::new(
                    "TGL-E3003",
                    format!(
                        "internal MIR lowering error: block {} in '{}' has no terminator",
                        block.id.raw(),
                        function.name
                    ),
                    function.span,
                ));
            };
            blocks.push(MirBlock {
                id: block.id,
                instructions: block.instructions,
                terminator,
            });
        }
        let parameters = function
            .parameters
            .iter()
            .filter_map(|parameter| self.local_map.get(&parameter.local).copied())
            .collect();
        Ok((parameters, self.locals, blocks))
    }

    fn lower_statement(&mut self, statement: &HirStatement) -> Result<(), LowerError> {
        match statement {
            HirStatement::Block(block) => {
                for nested in &block.statements {
                    if self.current.is_none() {
                        break;
                    }
                    self.lower_statement(nested)?;
                }
                Ok(())
            }
            HirStatement::Local {
                local,
                initializer,
                span,
            } => {
                let ty = map_type(self.unit, &local.ty).ok_or_else(|| {
                    LowerError::new(
                        "TGL-E3001",
                        format!(
                            "local variable '{}' has type '{}', which is not supported by code generation yet",
                            local.name, local.ty
                        ),
                        local.span,
                    )
                })?;
                if ty == MirType::Void {
                    return Err(LowerError::new(
                        "TGL-E3001",
                        format!("local variable '{}' cannot have type void", local.name),
                        local.span,
                    ));
                }
                let target = self.declare_local(Some(local.name.clone()), ty);
                self.local_map.insert(local.id, target);
                if let Some(initializer) = initializer {
                    let value = self.lower_value(initializer)?;
                    let value_ty = self.value_type(initializer)?;
                    let converted = self.convert(value, value_ty, ty, initializer.span)?;
                    self.emit(MirInstruction::Copy {
                        dest: target,
                        source: converted,
                        span: *span,
                    });
                }
                Ok(())
            }
            HirStatement::Expression { expression, .. } => {
                let _ = self.lower_expr(expression)?;
                Ok(())
            }
            HirStatement::Return { value, span } => {
                let converted = match value {
                    Some(expression) => {
                        if self.return_type == MirType::Void {
                            return Err(LowerError::new(
                                "TGL-E3003",
                                "internal MIR lowering error: return value in void function"
                                    .to_owned(),
                                expression.span,
                            ));
                        }
                        let value = self.lower_value(expression)?;
                        let value_ty = self.value_type(expression)?;
                        Some(self.convert(value, value_ty, self.return_type, expression.span)?)
                    }
                    None => {
                        if self.return_type != MirType::Void {
                            return Err(LowerError::new(
                                "TGL-E3003",
                                "internal MIR lowering error: missing return value".to_owned(),
                                *span,
                            ));
                        }
                        None
                    }
                };
                self.terminate(MirTerminator::Return {
                    value: converted,
                    span: *span,
                });
                Ok(())
            }
            HirStatement::If {
                condition,
                then_branch,
                else_branch,
                span,
            } => {
                let condition_value = self.lower_value(condition)?;
                let condition_ty = self.value_type(condition)?;
                let condition_value = self.convert(
                    condition_value,
                    condition_ty,
                    MirType::Boolean,
                    condition.span,
                )?;
                let then_block = self.push_block();
                let else_block = self.push_block();
                let join_block = self.push_block();
                self.terminate(MirTerminator::Branch {
                    condition: condition_value,
                    then_block,
                    else_block,
                    span: *span,
                });

                self.current = Some(then_block);
                self.lower_statement(then_branch)?;
                let then_open = self.current.is_some();
                if then_open {
                    self.terminate(MirTerminator::Jump {
                        target: join_block,
                        span: *span,
                    });
                }

                self.current = Some(else_block);
                if let Some(else_branch) = else_branch {
                    self.lower_statement(else_branch)?;
                }
                let else_open = self.current.is_some();
                if else_open {
                    self.terminate(MirTerminator::Jump {
                        target: join_block,
                        span: *span,
                    });
                }

                if then_open || else_open {
                    self.current = Some(join_block);
                } else {
                    self.blocks[join_block.raw() as usize].terminator =
                        Some(MirTerminator::Trap { span: *span });
                }
                Ok(())
            }
            HirStatement::While {
                condition,
                body,
                span,
            } => {
                let cond_block = self.push_block();
                let body_block = self.push_block();
                let exit_block = self.push_block();
                self.terminate(MirTerminator::Jump {
                    target: cond_block,
                    span: *span,
                });
                self.current = Some(cond_block);
                let condition_value = self.lower_value(condition)?;
                let condition_ty = self.value_type(condition)?;
                let condition_value = self.convert(
                    condition_value,
                    condition_ty,
                    MirType::Boolean,
                    condition.span,
                )?;
                self.terminate(MirTerminator::Branch {
                    condition: condition_value,
                    then_block: body_block,
                    else_block: exit_block,
                    span: *span,
                });
                self.current = Some(body_block);
                self.loop_stack.push(LoopTargets {
                    break_block: exit_block,
                    continue_block: cond_block,
                });
                self.lower_statement(body)?;
                self.loop_stack.pop();
                if self.current.is_some() {
                    self.terminate(MirTerminator::Jump {
                        target: cond_block,
                        span: *span,
                    });
                }
                self.current = Some(exit_block);
                Ok(())
            }
            HirStatement::Break { span } => {
                let Some(targets) = self.loop_stack.last() else {
                    return Err(LowerError::new(
                        "TGL-E3003",
                        "internal MIR lowering error: break outside loop".to_owned(),
                        *span,
                    ));
                };
                let target = targets.break_block;
                self.terminate(MirTerminator::Jump {
                    target,
                    span: *span,
                });
                Ok(())
            }
            HirStatement::Continue { span } => {
                let Some(targets) = self.loop_stack.last() else {
                    return Err(LowerError::new(
                        "TGL-E3003",
                        "internal MIR lowering error: continue outside loop".to_owned(),
                        *span,
                    ));
                };
                let target = targets.continue_block;
                self.terminate(MirTerminator::Jump {
                    target,
                    span: *span,
                });
                Ok(())
            }
            HirStatement::Empty { .. } => Ok(()),
        }
    }

    fn lower_value(&mut self, expression: &HirExpr) -> Result<MirLocalId, LowerError> {
        match self.lower_expr(expression)? {
            Some(local) => Ok(local),
            None => Err(LowerError::new(
                "TGL-E3003",
                "internal MIR lowering error: void value used in an expression".to_owned(),
                expression.span,
            )),
        }
    }

    fn value_type(&self, expression: &HirExpr) -> Result<MirType, LowerError> {
        let ty = map_type(self.unit, &expression.ty).ok_or_else(|| {
            LowerError::new(
                "TGL-E3001",
                format!(
                    "expression type '{}' is not supported by code generation yet",
                    expression.ty
                ),
                expression.span,
            )
        })?;
        if ty == MirType::Void {
            return Err(LowerError::new(
                "TGL-E3003",
                "internal MIR lowering error: void expression used as a value".to_owned(),
                expression.span,
            ));
        }
        Ok(ty)
    }

    fn convert(
        &mut self,
        source: MirLocalId,
        from: MirType,
        to: MirType,
        span: SourceSpan,
    ) -> Result<MirLocalId, LowerError> {
        if from == to {
            return Ok(source);
        }
        if !can_convert(from, to) {
            return Err(LowerError::new(
                "TGL-E3003",
                format!(
                    "internal MIR lowering error: unsupported conversion from '{from}' to '{to}'"
                ),
                span,
            ));
        }
        let dest = self.declare_local(None, to);
        self.emit(MirInstruction::Cast { dest, source, span });
        Ok(dest)
    }

    fn lower_expr(&mut self, expression: &HirExpr) -> Result<Option<MirLocalId>, LowerError> {
        match &expression.kind {
            HirExprKind::Literal(literal) => self.lower_literal(literal, expression),
            HirExprKind::Local(local_id) => {
                let Some(source) = self.local_map.get(local_id).copied() else {
                    return Err(LowerError::new(
                        "TGL-E3003",
                        "internal MIR lowering error: reference to undeclared local".to_owned(),
                        expression.span,
                    ));
                };
                let ty = self.locals[source.raw() as usize].ty;
                let dest = self.declare_local(None, ty);
                self.emit(MirInstruction::Copy {
                    dest,
                    source,
                    span: expression.span,
                });
                Ok(Some(dest))
            }
            HirExprKind::This => Err(LowerError::new(
                "TGL-E3001",
                "the 'this' value is not supported by code generation yet".to_owned(),
                expression.span,
            )),
            HirExprKind::Field { .. } => Err(LowerError::new(
                "TGL-E3001",
                "field access is not supported by code generation yet".to_owned(),
                expression.span,
            )),
            HirExprKind::Call {
                target,
                receiver,
                arguments,
            } => self.lower_call(expression, *target, receiver.as_deref(), arguments),
            HirExprKind::New { .. } => Err(LowerError::new(
                "TGL-E3001",
                "object construction with 'new' is not supported by code generation yet".to_owned(),
                expression.span,
            )),
            HirExprKind::EnumConstant { type_def, variant } => {
                self.lower_enum_constant(expression, *type_def, variant)
            }
            HirExprKind::Unary { operator, operand } => {
                self.lower_unary(expression, *operator, operand)
            }
            HirExprKind::Binary {
                left,
                operator,
                right,
            } => self.lower_binary(expression, left, *operator, right),
            HirExprKind::Assignment {
                target,
                operator,
                value,
            } => self.lower_assignment(expression, target, *operator, value),
            HirExprKind::Move(inner) => self.lower_expr(inner),
            HirExprKind::Error => Err(LowerError::new(
                "TGL-E3003",
                "internal MIR lowering error: error placeholder expression".to_owned(),
                expression.span,
            )),
        }
    }

    fn lower_enum_constant(
        &mut self,
        expression: &HirExpr,
        type_def: TypeDefId,
        variant: &str,
    ) -> Result<Option<MirLocalId>, LowerError> {
        let ordinal = self
            .unit
            .type_decl(type_def)
            .and_then(|declaration| {
                declaration
                    .variants
                    .iter()
                    .position(|candidate| candidate.name == variant)
            })
            .ok_or_else(|| {
                LowerError::new(
                    "TGL-E3003",
                    format!("internal MIR lowering error: unknown enum constant '{variant}'"),
                    expression.span,
                )
            })?;
        let ordinal = i64::try_from(ordinal).map_err(|_| {
            LowerError::new(
                "TGL-E3001",
                "enums with more than 2^63 constants are not supported".to_owned(),
                expression.span,
            )
        })?;
        let ty = self.value_type(expression)?;
        let dest = self.declare_local(None, ty);
        self.emit(MirInstruction::Const {
            dest,
            value: MirConst::Integer(ordinal),
            span: expression.span,
        });
        Ok(Some(dest))
    }

    fn lower_literal(
        &mut self,
        literal: &Literal,
        expression: &HirExpr,
    ) -> Result<Option<MirLocalId>, LowerError> {
        let ty = self.value_type(expression)?;
        let value = match literal {
            Literal::Integer(text) => MirConst::Integer(parse_integer_literal(text, expression)?),
            Literal::Float(text) => {
                let parsed = text.parse::<f64>().map_err(|_| {
                    LowerError::new(
                        "TGL-E3003",
                        format!("internal MIR lowering error: invalid float literal '{text}'"),
                        expression.span,
                    )
                })?;
                MirConst::Float(parsed)
            }
            Literal::String(text) => {
                if text.contains('\0') {
                    return Err(LowerError::new(
                        "TGL-E3001",
                        "string literals containing NUL characters are not supported by code generation yet"
                            .to_owned(),
                        expression.span,
                    ));
                }
                MirConst::String(text.clone())
            }
            Literal::Char(value) => MirConst::Char(*value),
            Literal::Boolean(value) => MirConst::Boolean(*value),
            Literal::Null => MirConst::Null,
        };
        let dest = self.declare_local(None, ty);
        self.emit(MirInstruction::Const {
            dest,
            value,
            span: expression.span,
        });
        Ok(Some(dest))
    }

    fn lower_call(
        &mut self,
        expression: &HirExpr,
        target: CallTarget,
        receiver: Option<&HirExpr>,
        arguments: &[HirExpr],
    ) -> Result<Option<MirLocalId>, LowerError> {
        if let Some(receiver) = receiver {
            let _ = receiver;
            return Err(LowerError::new(
                "TGL-E3001",
                "method calls with an explicit receiver are not supported by code generation yet"
                    .to_owned(),
                expression.span,
            ));
        }
        match target {
            CallTarget::Builtin(builtin) => self.lower_builtin_call(expression, builtin, arguments),
            CallTarget::Function(function_id) => {
                self.lower_function_call(expression, function_id, arguments)
            }
        }
    }

    fn lower_builtin_call(
        &mut self,
        expression: &HirExpr,
        builtin: BuiltinFunction,
        arguments: &[HirExpr],
    ) -> Result<Option<MirLocalId>, LowerError> {
        let newline = matches!(builtin, BuiltinFunction::Println);
        let value = match arguments {
            [] => {
                if builtin != BuiltinFunction::Println {
                    return Err(LowerError::new(
                        "TGL-E3003",
                        "internal MIR lowering error: print without an argument".to_owned(),
                        expression.span,
                    ));
                }
                None
            }
            [argument] => {
                let local = self.lower_value(argument)?;
                let _ = self.value_type(argument)?;
                Some(local)
            }
            _ => {
                return Err(LowerError::new(
                    "TGL-E3003",
                    "internal MIR lowering error: too many print arguments".to_owned(),
                    expression.span,
                ));
            }
        };
        self.emit(MirInstruction::Print {
            newline,
            value,
            span: expression.span,
        });
        Ok(None)
    }

    fn lower_function_call(
        &mut self,
        expression: &HirExpr,
        function_id: FunctionId,
        arguments: &[HirExpr],
    ) -> Result<Option<MirLocalId>, LowerError> {
        let Some(function) = self.unit.function(function_id) else {
            return Err(LowerError::new(
                "TGL-E3003",
                "internal MIR lowering error: call to unknown function".to_owned(),
                expression.span,
            ));
        };
        let Some(callee) = self.function_map.get(&function_id).copied() else {
            let message = if !function.is_static {
                "calls to instance methods are not supported by code generation yet".to_owned()
            } else if function.is_constructor {
                "calls to constructors are not supported by code generation yet".to_owned()
            } else {
                format!(
                    "function '{}' has no code generated (it has no body or an unsupported signature)",
                    function.name
                )
            };
            return Err(LowerError::new("TGL-E3001", message, expression.span));
        };
        if arguments.len() != function.parameters.len() {
            return Err(LowerError::new(
                "TGL-E3003",
                "internal MIR lowering error: argument count mismatch".to_owned(),
                expression.span,
            ));
        }
        let mut lowered_arguments = Vec::with_capacity(arguments.len());
        for (argument, parameter) in arguments.iter().zip(&function.parameters) {
            let value = self.lower_value(argument)?;
            let value_ty = self.value_type(argument)?;
            let parameter_ty = map_type(self.unit, &parameter.ty).ok_or_else(|| {
                LowerError::new(
                    "TGL-E3001",
                    format!(
                        "parameter type '{}' of function '{}' is not supported by code generation yet",
                        parameter.ty, function.name
                    ),
                    argument.span,
                )
            })?;
            let converted = self.convert(value, value_ty, parameter_ty, argument.span)?;
            lowered_arguments.push(converted);
        }
        let return_type = map_type(self.unit, &function.return_type).ok_or_else(|| {
            LowerError::new(
                "TGL-E3001",
                format!(
                    "return type '{}' of function '{}' is not supported by code generation yet",
                    function.return_type, function.name
                ),
                expression.span,
            )
        })?;
        if return_type == MirType::Void {
            self.emit(MirInstruction::Call {
                dest: None,
                callee: MirCallee::Function(callee),
                arguments: lowered_arguments,
                span: expression.span,
            });
            Ok(None)
        } else {
            let dest = self.declare_local(None, return_type);
            self.emit(MirInstruction::Call {
                dest: Some(dest),
                callee: MirCallee::Function(callee),
                arguments: lowered_arguments,
                span: expression.span,
            });
            Ok(Some(dest))
        }
    }

    fn lower_unary(
        &mut self,
        expression: &HirExpr,
        operator: UnaryOperator,
        operand: &HirExpr,
    ) -> Result<Option<MirLocalId>, LowerError> {
        let operand_value = self.lower_value(operand)?;
        let operand_ty = self.value_type(operand)?;
        let result_ty = self.value_type(expression)?;
        let operand_value = self.convert(operand_value, operand_ty, result_ty, operand.span)?;
        let dest = self.declare_local(None, result_ty);
        match operator {
            UnaryOperator::Plus => self.emit(MirInstruction::Copy {
                dest,
                source: operand_value,
                span: expression.span,
            }),
            UnaryOperator::Negate => self.emit(MirInstruction::Unary {
                dest,
                operator: MirUnaryOp::Negate,
                operand: operand_value,
                span: expression.span,
            }),
            UnaryOperator::Not => self.emit(MirInstruction::Unary {
                dest,
                operator: MirUnaryOp::Not,
                operand: operand_value,
                span: expression.span,
            }),
            UnaryOperator::BitNot => self.emit(MirInstruction::Unary {
                dest,
                operator: MirUnaryOp::BitNot,
                operand: operand_value,
                span: expression.span,
            }),
        }
        Ok(Some(dest))
    }

    fn lower_binary(
        &mut self,
        expression: &HirExpr,
        left: &HirExpr,
        operator: BinaryOperator,
        right: &HirExpr,
    ) -> Result<Option<MirLocalId>, LowerError> {
        match operator {
            BinaryOperator::LogicalAnd => self.lower_logical(expression, left, right, true),
            BinaryOperator::LogicalOr => self.lower_logical(expression, left, right, false),
            _ => {
                let left_value = self.lower_value(left)?;
                let left_ty = self.value_type(left)?;
                let right_value = self.lower_value(right)?;
                let right_ty = self.value_type(right)?;
                let is_comparison = matches!(
                    operator,
                    BinaryOperator::Equal
                        | BinaryOperator::NotEqual
                        | BinaryOperator::Less
                        | BinaryOperator::LessOrEqual
                        | BinaryOperator::Greater
                        | BinaryOperator::GreaterOrEqual
                );
                if is_comparison {
                    let common = common_numeric_type(left_ty, right_ty).ok_or_else(|| {
                        LowerError::new(
                            "TGL-E3003",
                            format!(
                                "internal MIR lowering error: cannot find a common type for comparison between '{left_ty}' and '{right_ty}'"
                            ),
                            expression.span,
                        )
                    })?;
                    let left_value = self.convert(left_value, left_ty, common, left.span)?;
                    let right_value = self.convert(right_value, right_ty, common, right.span)?;
                    let dest = self.declare_local(None, MirType::Boolean);
                    let operation = map_comparison(operator);
                    self.emit(MirInstruction::Binary {
                        dest,
                        operator: operation,
                        left: left_value,
                        right: right_value,
                        span: expression.span,
                    });
                    return Ok(Some(dest));
                }

                let result_ty = self.value_type(expression)?;
                if operator == BinaryOperator::Remainder && result_ty.is_float() {
                    return Err(LowerError::new(
                        "TGL-E3001",
                        "floating-point remainder is not supported by code generation yet"
                            .to_owned(),
                        expression.span,
                    ));
                }
                let left_value = self.convert(left_value, left_ty, result_ty, left.span)?;
                let right_value = self.convert(right_value, right_ty, result_ty, right.span)?;
                let dest = self.declare_local(None, result_ty);
                self.emit(MirInstruction::Binary {
                    dest,
                    operator: map_arithmetic(operator),
                    left: left_value,
                    right: right_value,
                    span: expression.span,
                });
                Ok(Some(dest))
            }
        }
    }

    fn lower_logical(
        &mut self,
        expression: &HirExpr,
        left: &HirExpr,
        right: &HirExpr,
        is_and: bool,
    ) -> Result<Option<MirLocalId>, LowerError> {
        let left_value = self.lower_value(left)?;
        let left_ty = self.value_type(left)?;
        let left_value = self.convert(left_value, left_ty, MirType::Boolean, left.span)?;
        let result = self.declare_local(None, MirType::Boolean);
        let rhs_block = self.push_block();
        let short_block = self.push_block();
        let join_block = self.push_block();
        let (then_block, else_block) = if is_and {
            (rhs_block, short_block)
        } else {
            (short_block, rhs_block)
        };
        self.terminate(MirTerminator::Branch {
            condition: left_value,
            then_block,
            else_block,
            span: expression.span,
        });

        self.current = Some(short_block);
        self.emit(MirInstruction::Const {
            dest: result,
            value: MirConst::Boolean(!is_and),
            span: expression.span,
        });
        self.terminate(MirTerminator::Jump {
            target: join_block,
            span: expression.span,
        });

        self.current = Some(rhs_block);
        let right_value = self.lower_value(right)?;
        let right_ty = self.value_type(right)?;
        let right_value = self.convert(right_value, right_ty, MirType::Boolean, right.span)?;
        self.emit(MirInstruction::Copy {
            dest: result,
            source: right_value,
            span: expression.span,
        });
        self.terminate(MirTerminator::Jump {
            target: join_block,
            span: expression.span,
        });
        self.current = Some(join_block);
        Ok(Some(result))
    }

    fn lower_assignment(
        &mut self,
        expression: &HirExpr,
        target: &HirExpr,
        operator: AssignmentOperator,
        value: &HirExpr,
    ) -> Result<Option<MirLocalId>, LowerError> {
        let target_local = match &target.kind {
            HirExprKind::Local(local_id) => {
                self.local_map.get(local_id).copied().ok_or_else(|| {
                    LowerError::new(
                        "TGL-E3003",
                        "internal MIR lowering error: assignment to undeclared local".to_owned(),
                        target.span,
                    )
                })?
            }
            HirExprKind::Field { .. } => {
                return Err(LowerError::new(
                    "TGL-E3001",
                    "assignments to fields are not supported by code generation yet".to_owned(),
                    expression.span,
                ));
            }
            _ => {
                return Err(LowerError::new(
                    "TGL-E3003",
                    "internal MIR lowering error: invalid assignment target".to_owned(),
                    target.span,
                ));
            }
        };
        let target_ty = self.locals[target_local.raw() as usize].ty;
        match operator {
            AssignmentOperator::Assign => {
                let value_local = self.lower_value(value)?;
                let value_ty = self.value_type(value)?;
                let converted = self.convert(value_local, value_ty, target_ty, value.span)?;
                let result = self.declare_local(None, target_ty);
                self.emit(MirInstruction::Copy {
                    dest: result,
                    source: converted,
                    span: expression.span,
                });
                self.emit(MirInstruction::Copy {
                    dest: target_local,
                    source: result,
                    span: expression.span,
                });
                Ok(Some(result))
            }
            _ => {
                let binary_operator = match operator {
                    AssignmentOperator::AddAssign => MirBinaryOp::Add,
                    AssignmentOperator::SubtractAssign => MirBinaryOp::Subtract,
                    AssignmentOperator::MultiplyAssign => MirBinaryOp::Multiply,
                    AssignmentOperator::DivideAssign => MirBinaryOp::Divide,
                    AssignmentOperator::RemainderAssign => MirBinaryOp::Remainder,
                    AssignmentOperator::BitAndAssign => MirBinaryOp::BitAnd,
                    AssignmentOperator::BitOrAssign => MirBinaryOp::BitOr,
                    AssignmentOperator::BitXorAssign => MirBinaryOp::BitXor,
                    AssignmentOperator::Assign => {
                        return Err(LowerError::new(
                            "TGL-E3003",
                            "internal MIR lowering error: unexpected assignment operator"
                                .to_owned(),
                            expression.span,
                        ));
                    }
                };
                if binary_operator == MirBinaryOp::Remainder && target_ty.is_float() {
                    return Err(LowerError::new(
                        "TGL-E3001",
                        "floating-point remainder is not supported by code generation yet"
                            .to_owned(),
                        expression.span,
                    ));
                }
                let old = self.declare_local(None, target_ty);
                self.emit(MirInstruction::Copy {
                    dest: old,
                    source: target_local,
                    span: expression.span,
                });
                let value_local = self.lower_value(value)?;
                let value_ty = self.value_type(value)?;
                let converted = self.convert(value_local, value_ty, target_ty, value.span)?;
                let result = self.declare_local(None, target_ty);
                self.emit(MirInstruction::Binary {
                    dest: result,
                    operator: binary_operator,
                    left: old,
                    right: converted,
                    span: expression.span,
                });
                self.emit(MirInstruction::Copy {
                    dest: target_local,
                    source: result,
                    span: expression.span,
                });
                Ok(Some(result))
            }
        }
    }
}

fn map_comparison(operator: BinaryOperator) -> MirBinaryOp {
    match operator {
        BinaryOperator::Equal => MirBinaryOp::Equal,
        BinaryOperator::NotEqual => MirBinaryOp::NotEqual,
        BinaryOperator::Less => MirBinaryOp::Less,
        BinaryOperator::LessOrEqual => MirBinaryOp::LessOrEqual,
        BinaryOperator::Greater => MirBinaryOp::Greater,
        BinaryOperator::GreaterOrEqual => MirBinaryOp::GreaterOrEqual,
        _ => MirBinaryOp::Equal,
    }
}

fn map_arithmetic(operator: BinaryOperator) -> MirBinaryOp {
    match operator {
        BinaryOperator::Add => MirBinaryOp::Add,
        BinaryOperator::Subtract => MirBinaryOp::Subtract,
        BinaryOperator::Multiply => MirBinaryOp::Multiply,
        BinaryOperator::Divide => MirBinaryOp::Divide,
        BinaryOperator::Remainder => MirBinaryOp::Remainder,
        BinaryOperator::BitAnd => MirBinaryOp::BitAnd,
        BinaryOperator::BitOr => MirBinaryOp::BitOr,
        BinaryOperator::BitXor => MirBinaryOp::BitXor,
        _ => MirBinaryOp::Add,
    }
}

fn parse_integer_literal(text: &str, expression: &HirExpr) -> Result<i64, LowerError> {
    let value = if let Some(hex) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        u128::from_str_radix(hex, 16)
    } else if let Some(binary) = text.strip_prefix("0b").or_else(|| text.strip_prefix("0B")) {
        u128::from_str_radix(binary, 2)
    } else {
        text.parse::<u128>()
    }
    .map_err(|_| {
        LowerError::new(
            "TGL-E3003",
            format!("internal MIR lowering error: invalid integer literal '{text}'"),
            expression.span,
        )
    })?;
    i64::try_from(value).map_err(|_| {
        LowerError::new(
            "TGL-E3001",
            format!("integer literal '{text}' is not supported by code generation yet"),
            expression.span,
        )
    })
}
