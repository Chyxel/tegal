//! Backend-neutral mid-level intermediate representation for Tegal.
//!
//! MIR is lowered from typed HIR by `tegal-mir` and is the input contract for
//! native backends. It uses typed IDs, explicit control-flow blocks, explicit
//! conversion instructions, and keeps source spans for diagnostics and future
//! debug information. It contains no Cranelift, LLVM, or other backend types.
//!
//! The lowering subset covers static and instance functions, constructors,
//! primitive values, `String` and class values as opaque reference pointers,
//! locals, assignment, unary and binary operations, short-circuit logical
//! operators, `if`/`else`, `while`, `break`, `continue`, `return`, calls between
//! functions, instance fields, static fields, object construction with `new`,
//! `this`/`super`, the `print`/`println` builtins, and deterministic synthetic
//! method dispatchers (ADR 0011). Arrays, structs, and enum payloads are not
//! yet lowered.

use std::collections::{BTreeMap, HashMap};
use std::fmt;

use tegal_ast::{
    AssignmentOperator, BinaryOperator, Literal, OwnershipKind, PrimitiveType, StorageClass,
    TypeDeclKind, UnaryOperator,
};
use tegal_diagnostics::{Diagnostic, DiagnosticCode, Severity};
use tegal_hir::{
    BuiltinFunction, CallTarget, FieldId, FunctionId, HirBlock, HirExpr, HirExprKind, HirFunction,
    HirParameter, HirStatement, HirType, HirUnit, LocalId, MemberVisibility, Type, TypeDefId,
    TypeKind,
};
use tegal_source::SourceSpan;

pub mod dump;

mod escape;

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

/// Identifies a static-field global within one [`MirUnit`].
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct MirGlobalId(u32);

impl MirGlobalId {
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

/// Identifies an external C ABI function within one [`MirUnit`].
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct MirExternalFunctionId(u32);

impl MirExternalFunctionId {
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

/// A declaration of an external C ABI function bound with `@Extern`
/// (ADR 0022).
#[derive(Clone, Debug, PartialEq)]
pub struct MirExternalFunction {
    /// The external function ID.
    pub id: MirExternalFunctionId,
    /// The external C symbol name supplied in `@Extern("symbol")`.
    pub symbol: String,
    /// A deterministic display name such as `Native.add`.
    pub name: String,
    /// Parameter types in source order.
    pub parameters: Vec<MirType>,
    /// Return type; [`MirType::Void`] for no result.
    pub return_type: MirType,
    /// The declaration source span.
    pub span: SourceSpan,
}

/// A static-field global variable.
#[derive(Clone, Debug, PartialEq)]
pub struct MirGlobal {
    /// The global ID.
    pub id: MirGlobalId,
    /// The object-file symbol name.
    pub symbol: String,
    /// A deterministic display name for dumps and diagnostics.
    pub name: String,
    /// The scalar type stored in the global slot.
    pub ty: MirType,
    /// The compile-time initial value; absent initializers are zero/null.
    /// Extern globals ignore this placeholder value because the symbol is
    /// imported from an object file (ADR 0031).
    pub initializer: MirConst,
    /// The external C symbol for an `@Extern("symbol")` static field (ADR 0031);
    /// `None` for module-local static fields.
    pub extern_symbol: Option<String>,
    /// The declaration source span.
    pub span: SourceSpan,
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
    /// A raw pointer value such as `ptr<int>` or `ptr<const User>`
    /// (ADR 0022). Pointer pointee constness is a source-level distinction
    /// erased in MIR; every pointer has the target pointer width.
    Pointer,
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
            Self::Pointer => "ptr",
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

/// The storage class chosen for an object allocation.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum MirObjectStorage {
    /// Dynamically allocated storage from the runtime `tegal_alloc` helper.
    Heap,
    /// Frame-local storage inside the allocating function's stack frame.
    Stack,
    /// Frame-embedded storage with no separate heap allocation; treated as a
    /// frame slot by backends and required by explicit `inline` storage.
    Inline,
}

impl MirObjectStorage {
    /// Returns a stable mnemonic for dumps and diagnostics.
    #[must_use]
    pub const fn mnemonic(self) -> &'static str {
        match self {
            Self::Heap => "heap",
            Self::Stack => "stack",
            Self::Inline => "inline",
        }
    }
}

/// The reference kind released by [`MirInstruction::ReleaseObject`].
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum MirReleaseKind {
    /// A strong `shared` reference; the object is destroyed at zero strong references.
    Shared,
    /// A `weak` reference; the control block is freed when no strong or weak
    /// references remain.
    Weak,
}

impl MirReleaseKind {
    /// Returns a stable mnemonic for dumps and diagnostics.
    #[must_use]
    pub const fn mnemonic(self) -> &'static str {
        match self {
            Self::Shared => "shared",
            Self::Weak => "weak",
        }
    }
}

/// The callee of a MIR call instruction.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum MirCallee {
    /// A function defined in the same unit.
    Function(MirFunctionId),
    /// An external C ABI function declared with `@Extern` (ADR 0022).
    External(MirExternalFunctionId),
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
    /// Allocates a new zero-initialized object, stores the runtime type id in
    /// the object header, and writes the reference to `dest`.
    ///
    /// Heap allocations call the runtime `tegal_alloc` helper; stack and
    /// inline allocations reserve a frame slot sized for the object and never
    /// call the heap allocator. Escape analysis in `tegal-mir` selects stack
    /// storage only when the reference provably cannot outlive the frame.
    NewObject {
        /// The destination local of type [`MirType::Reference`].
        dest: MirLocalId,
        /// The runtime type id stored at byte offset 0.
        type_id: u64,
        /// The object size in bytes, including the header.
        size: u64,
        /// Whether the object lives in the heap, the current frame, or is
        /// embedded in the current frame (`inline`).
        storage: MirObjectStorage,
        /// Whether the storage class was requested explicitly in source.
        /// Pinned allocations are not moved by escape analysis, and explicit
        /// `stack`/`inline` allocations that escape are rejected (`TGL-E2030`).
        pinned: bool,
        /// The originating source span.
        span: SourceSpan,
    },
    /// Loads a scalar field from an object at `offset` bytes.
    LoadField {
        /// The destination local; its type selects the load width.
        dest: MirLocalId,
        /// The object reference local.
        object: MirLocalId,
        /// The byte offset from the start of the object.
        offset: u64,
        /// The originating source span.
        span: SourceSpan,
    },
    /// Stores a scalar field into an object at `offset` bytes.
    StoreField {
        /// The object reference local.
        object: MirLocalId,
        /// The byte offset from the start of the object.
        offset: u64,
        /// The value local; its type selects the store width.
        value: MirLocalId,
        /// The originating source span.
        span: SourceSpan,
    },
    /// Loads a static-field global into `dest`.
    LoadGlobal {
        /// The destination local; its type selects the load width.
        dest: MirLocalId,
        /// The global to load.
        global: MirGlobalId,
        /// The originating source span.
        span: SourceSpan,
    },
    /// Stores `value` into a static-field global.
    StoreGlobal {
        /// The global to store.
        global: MirGlobalId,
        /// The value local; its type selects the store width.
        value: MirLocalId,
        /// The originating source span.
        span: SourceSpan,
    },
    /// Takes the address of the storage slot of a local variable into
    /// `dest` (a [`MirType::Pointer`] local; ADR 0022).
    AddressOfLocal {
        /// The destination local of type [`MirType::Pointer`].
        dest: MirLocalId,
        /// The addressable local variable or parameter.
        local: MirLocalId,
        /// The originating source span.
        span: SourceSpan,
    },
    /// Computes the raw address of an instance field at `offset` bytes from
    /// the object reference in `object` into `dest` (a [`MirType::Pointer`]
    /// local; ADR 0027).
    FieldAddress {
        /// The destination local of type [`MirType::Pointer`].
        dest: MirLocalId,
        /// The object reference local.
        object: MirLocalId,
        /// The byte offset from the start of the object.
        offset: u64,
        /// The originating source span.
        span: SourceSpan,
    },
    /// Computes the raw address of a static-field global slot into `dest` (a
    /// [`MirType::Pointer`] local; ADR 0030). The slot is neither loaded nor
    /// stored.
    GlobalAddress {
        /// The destination local of type [`MirType::Pointer`].
        dest: MirLocalId,
        /// The static-field global whose slot is addressed.
        global: MirGlobalId,
        /// The originating source span.
        span: SourceSpan,
    },
    /// Loads a value of the destination local's type from the raw address
    /// held in `pointer`.
    LoadIndirect {
        /// The destination local; its type selects the load width.
        dest: MirLocalId,
        /// The local of type [`MirType::Pointer`] holding the address.
        pointer: MirLocalId,
        /// The originating source span.
        span: SourceSpan,
    },
    /// Stores `value` at the raw address held in `pointer`; the value
    /// local's type selects the store width.
    StoreIndirect {
        /// The local of type [`MirType::Pointer`] holding the address.
        pointer: MirLocalId,
        /// The value local to store.
        value: MirLocalId,
        /// The originating source span.
        span: SourceSpan,
    },
    /// Traps with a runtime diagnostic through `tegal_null_check` when
    /// `value` is the null reference.
    CheckNonNull {
        /// The reference local to check.
        value: MirLocalId,
        /// The originating source span.
        span: SourceSpan,
    },
    /// Invokes a class destructor (`drop()`) for an owned object when its
    /// lexical scope exits (ADR 0020).
    ///
    /// Lowering emits this marker for explicit `heap` allocations with a
    /// destructor (before `FreeObject`) and for frame-local `stack`/`inline`
    /// and automatic allocations with a destructor. Escape analysis keeps the
    /// marker only when the allocation cannot escape the function and every
    /// alias stays inside the declaring lexical scope.
    DropObject {
        /// The local holding the reference to destroy.
        object: MirLocalId,
        /// The destructor method invoked with `object` as its receiver.
        destructor: MirCallee,
        /// The originating source span.
        span: SourceSpan,
    },
    /// Deterministically releases a heap object through the runtime
    /// `tegal_free` helper.
    ///
    /// Lowering emits this instruction at every lexical scope exit (including
    /// `return`, `break`, and `continue` paths) for an explicit `heap` local
    /// allocation. Escape analysis removes markers for allocations that escape
    /// the function, escape their declaring lexical scope, or are not pinned
    /// explicit `heap` allocations, so only provably confined objects are
    /// released. Automatic heap placements are never released in this slice.
    FreeObject {
        /// The local holding the reference to release.
        object: MirLocalId,
        /// The originating allocation span.
        span: SourceSpan,
    },
    /// Allocates a reference-counted `shared` object with strong count one
    /// through the runtime `tegal_shared_new` helper (ADR 0021).
    NewSharedObject {
        /// The destination local receiving the object payload reference.
        dest: MirLocalId,
        /// The runtime type id stored at byte offset 0 of the payload.
        type_id: u64,
        /// The payload size in bytes, including the type-id header.
        size: u64,
        /// The originating source span.
        span: SourceSpan,
    },
    /// Retains a strong reference to a shared object into `dest`.
    RetainShared {
        /// The destination local holding the retained reference.
        dest: MirLocalId,
        /// The source local holding the existing shared reference.
        source: MirLocalId,
        /// The originating source span.
        span: SourceSpan,
    },
    /// Releases a `shared` strong reference or a `weak` reference when a
    /// binding's lexical scope exits or a shared binding is reassigned.
    ReleaseObject {
        /// The local holding the reference to release.
        object: MirLocalId,
        /// Whether a strong or weak reference is released.
        kind: MirReleaseKind,
        /// The originating source span.
        span: SourceSpan,
    },
    /// Creates a weak reference handle for a shared object payload.
    WeakDowngrade {
        /// The destination local holding the weak handle.
        dest: MirLocalId,
        /// The source local holding the shared payload reference.
        source: MirLocalId,
        /// The originating source span.
        span: SourceSpan,
    },
    /// Upgrades a weak handle into a retained strong reference, or null when
    /// the object is no longer strongly referenced.
    WeakUpgrade {
        /// The destination local receiving the payload reference or null.
        dest: MirLocalId,
        /// The local holding the weak handle.
        weak: MirLocalId,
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
            | Self::Print { span, .. }
            | Self::NewObject { span, .. }
            | Self::LoadField { span, .. }
            | Self::StoreField { span, .. }
            | Self::LoadGlobal { span, .. }
            | Self::StoreGlobal { span, .. }
            | Self::AddressOfLocal { span, .. }
            | Self::FieldAddress { span, .. }
            | Self::GlobalAddress { span, .. }
            | Self::LoadIndirect { span, .. }
            | Self::StoreIndirect { span, .. }
            | Self::CheckNonNull { span, .. }
            | Self::DropObject { span, .. }
            | Self::FreeObject { span, .. }
            | Self::NewSharedObject { span, .. }
            | Self::RetainShared { span, .. }
            | Self::ReleaseObject { span, .. }
            | Self::WeakDowngrade { span, .. }
            | Self::WeakUpgrade { span, .. } => *span,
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
    /// The lexical scope index of the local; scope `0` is the function scope.
    /// Escaping analysis uses this to prove that a reference cannot outlive
    /// its declaring scope before releasing it deterministically.
    pub scope: u32,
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
    /// Parent scope index for each lexical scope; scope `0` is the function
    /// scope and is its own parent. A scope's parent is always allocated first
    /// by lowering.
    pub scope_parents: Vec<u32>,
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

    /// Returns whether lexical scope `inner` is `outer` or nested inside it.
    #[must_use]
    pub fn scope_within(&self, inner: u32, outer: u32) -> bool {
        let mut current = inner;
        let limit = self.scope_parents.len().saturating_add(1);
        for _ in 0..limit {
            if current == outer {
                return true;
            }
            if current == 0 {
                return false;
            }
            let Some(&parent) = self.scope_parents.get(current as usize) else {
                return false;
            };
            if parent == current {
                return false;
            }
            current = parent;
        }
        false
    }
}

/// A lowered MIR unit.
#[derive(Clone, Debug, PartialEq)]
pub struct MirUnit {
    /// Static-field globals in deterministic order.
    pub globals: Vec<MirGlobal>,
    /// External C ABI function declarations in deterministic order.
    pub externals: Vec<MirExternalFunction>,
    /// Functions in deterministic order.
    pub functions: Vec<MirFunction>,
}

impl MirUnit {
    /// Looks up a function by ID.
    #[must_use]
    pub fn function(&self, id: MirFunctionId) -> Option<&MirFunction> {
        self.functions.get(id.raw() as usize)
    }

    /// Looks up an external function by ID.
    #[must_use]
    pub fn external(&self, id: MirExternalFunctionId) -> Option<&MirExternalFunction> {
        self.externals.get(id.raw() as usize)
    }

    /// Looks up a global by ID.
    #[must_use]
    pub fn global(&self, id: MirGlobalId) -> Option<&MirGlobal> {
        self.globals.get(id.raw() as usize)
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

/// Static-field globals, class layouts, and function IDs shared by MIR
/// lowering.
struct LoweringContext {
    function_map: HashMap<FunctionId, MirFunctionId>,
    external_map: HashMap<FunctionId, MirExternalFunctionId>,
    default_constructors: HashMap<TypeDefId, MirFunctionId>,
    dispatchers: HashMap<(TypeDefId, String), MirFunctionId>,
    field_offsets: HashMap<FieldId, u64>,
    static_fields: HashMap<FieldId, MirGlobalId>,
    object_sizes: HashMap<TypeDefId, u64>,
}

struct Lowerer<'a> {
    unit: &'a HirUnit,
    context: LoweringContext,
    dispatcher_keys: Vec<((TypeDefId, String), SourceSpan)>,
    globals: Vec<MirGlobal>,
    externals: Vec<MirExternalFunction>,
    diagnostics: Vec<Diagnostic>,
    next_function_id: u32,
}

impl<'a> Lowerer<'a> {
    fn new(unit: &'a HirUnit) -> Self {
        Self {
            unit,
            context: LoweringContext {
                function_map: HashMap::new(),
                external_map: HashMap::new(),
                default_constructors: HashMap::new(),
                dispatchers: HashMap::new(),
                field_offsets: HashMap::new(),
                static_fields: HashMap::new(),
                object_sizes: HashMap::new(),
            },
            dispatcher_keys: Vec::new(),
            globals: Vec::new(),
            externals: Vec::new(),
            diagnostics: Vec::new(),
            next_function_id: 0,
        }
    }

    fn run(mut self) -> Result<MirUnit, Vec<Diagnostic>> {
        self.collect_fields();
        self.compute_layouts();
        self.assign_function_ids();
        self.collect_externals();
        self.assign_dispatcher_ids();

        let mut functions = Vec::new();
        for function in &self.unit.functions {
            let Some(id) = self.context.function_map.get(&function.id).copied() else {
                continue;
            };
            match self.lower_function(function, id) {
                Ok(lowered) => functions.push(lowered),
                Err(error) => self.push_error(error),
            }
        }

        for declaration in &self.unit.types {
            let Some(id) = self
                .context
                .default_constructors
                .get(&declaration.id)
                .copied()
            else {
                continue;
            };
            match self.lower_default_constructor(declaration, id) {
                Ok(lowered) => functions.push(lowered),
                Err(error) => self.push_error(error),
            }
        }

        let dispatcher_keys = std::mem::take(&mut self.dispatcher_keys);
        for (key, span) in dispatcher_keys {
            let Some(id) = self.context.dispatchers.get(&key).copied() else {
                continue;
            };
            match self.lower_dispatcher(&key, span, id) {
                Ok(lowered) => functions.push(lowered),
                Err(error) => self.push_error(error),
            }
        }

        if let Some(entry_id) = self.validate_entry_point() {
            let wrapper_id = MirFunctionId::new(self.next_function_id);
            self.next_function_id += 1;
            if let Some(wrapper) = self.lower_entry_wrapper(entry_id, wrapper_id) {
                functions.push(wrapper);
            }
        }

        if !self.diagnostics.is_empty() {
            return Err(self.diagnostics);
        }
        let mut unit = MirUnit {
            globals: self.globals,
            externals: self.externals,
            functions,
        };
        let diagnostics = escape::assign_object_storage(&mut unit);
        if diagnostics.is_empty() {
            Ok(unit)
        } else {
            Err(diagnostics)
        }
    }

    fn push_error(&mut self, error: LowerError) {
        if let Some(diagnostic) = error.into_diagnostic() {
            self.diagnostics.push(diagnostic);
        }
    }

    fn push_diagnostic(&mut self, code: &str, message: String, span: SourceSpan) {
        if let Some(diagnostic) = make_diagnostic(code, message, Some(span)) {
            self.diagnostics.push(diagnostic);
        }
    }

    /// Collects static fields as globals and validates instance field types.
    fn collect_fields(&mut self) {
        let unit = self.unit;
        for declaration in &unit.types {
            for field in &declaration.fields {
                if field.is_static {
                    let Some(ty) = map_type(unit, &field.ty) else {
                        self.push_diagnostic(
                            "TGL-E3001",
                            format!(
                                "static field '{}.{}' has type '{}', which is not supported by code generation yet",
                                declaration.name, field.name, field.ty
                            ),
                            field.span,
                        );
                        continue;
                    };
                    let id = MirGlobalId::new(self.globals.len() as u32);
                    let extern_symbol = field.extern_symbol.clone();
                    let symbol = match &extern_symbol {
                        Some(symbol) => symbol.clone(),
                        None => format!("tegal_global_{}", id.raw()),
                    };
                    let initializer = if extern_symbol.is_some() {
                        zero_const(ty)
                    } else {
                        match &field.initializer {
                            Some(expression) => {
                                match evaluate_static_initializer(expression, ty, &field.name) {
                                    Ok(value) => value,
                                    Err(error) => {
                                        self.push_error(error);
                                        zero_const(ty)
                                    }
                                }
                            }
                            None => zero_const(ty),
                        }
                    };
                    self.globals.push(MirGlobal {
                        id,
                        symbol,
                        name: format!("{}.{}", declaration.name, field.name),
                        ty,
                        initializer,
                        extern_symbol,
                        span: field.span,
                    });
                    self.context.static_fields.insert(field.id, id);
                } else if declaration.kind == TypeDeclKind::Class
                    && map_type(unit, &field.ty).is_none()
                {
                    self.push_diagnostic(
                        "TGL-E3001",
                        format!(
                            "field '{}' of type '{}' is not supported by code generation yet",
                            field.name, field.ty
                        ),
                        field.span,
                    );
                }
            }
        }
    }

    /// Lays out every class's instance fields: base-class fields first, then
    /// derived fields, each in declaration order inside 8-byte slots after the
    /// 8-byte type-id header.
    fn compute_layouts(&mut self) {
        let unit = self.unit;
        for declaration in &unit.types {
            if declaration.kind != TypeDeclKind::Class {
                continue;
            }
            let chain = class_chain(unit, declaration.id);
            let mut index: u64 = 0;
            for id in chain.iter().rev() {
                let Some(ancestor) = unit.type_decl(*id) else {
                    continue;
                };
                for field in &ancestor.fields {
                    if field.is_static {
                        continue;
                    }
                    self.context.field_offsets.insert(field.id, 8 + 8 * index);
                    index += 1;
                }
            }
            self.context
                .object_sizes
                .insert(declaration.id, 8 + 8 * index);
        }
    }

    fn assign_function_ids(&mut self) {
        let unit = self.unit;
        for function in &unit.functions {
            if is_lowerable_function(unit, function) {
                let id = MirFunctionId::new(self.next_function_id);
                self.next_function_id += 1;
                self.context.function_map.insert(function.id, id);
            }
        }
        for declaration in &unit.types {
            if declaration.kind != TypeDeclKind::Class
                || explicit_constructor(unit, declaration).is_some()
            {
                continue;
            }
            let id = MirFunctionId::new(self.next_function_id);
            self.next_function_id += 1;
            self.context.default_constructors.insert(declaration.id, id);
        }
    }

    fn collect_externals(&mut self) {
        let unit = self.unit;
        for function in &unit.functions {
            let Some(symbol) = &function.extern_symbol else {
                continue;
            };
            let owner_name = unit
                .type_decl(function.owner)
                .map_or("<unknown>", |declaration| declaration.name.as_str());
            let name = format!("{owner_name}.{}", function.name);
            let Some(return_type) = map_type(unit, &function.return_type) else {
                self.push_error(LowerError::new(
                    "TGL-E3001",
                    format!(
                        "return type '{}' of extern function '{}' is not supported by code generation yet",
                        function.return_type, function.name
                    ),
                    function.span,
                ));
                continue;
            };
            let mut parameters = Vec::with_capacity(function.parameters.len());
            let mut supported = true;
            for parameter in &function.parameters {
                match map_type(unit, &parameter.ty) {
                    Some(ty) if ty != MirType::Void => parameters.push(ty),
                    _ => {
                        self.push_error(LowerError::new(
                            "TGL-E3001",
                            format!(
                                "parameter '{}' of extern function '{}' has type '{}', which is not supported by code generation yet",
                                parameter.name, function.name, parameter.ty
                            ),
                            parameter.span,
                        ));
                        supported = false;
                        break;
                    }
                }
            }
            if !supported {
                continue;
            }
            let id = MirExternalFunctionId::new(self.externals.len() as u32);
            self.context.external_map.insert(function.id, id);
            self.externals.push(MirExternalFunction {
                id,
                symbol: symbol.clone(),
                name,
                parameters,
                return_type,
                span: function.span,
            });
        }
    }

    fn assign_dispatcher_ids(&mut self) {
        let mut requests: BTreeMap<(u32, String), SourceSpan> = BTreeMap::new();
        collect_dispatch_requests(self.unit, &self.context.function_map, &mut requests);
        for ((raw, name), span) in requests {
            let type_id = TypeDefId::new(raw);
            let id = MirFunctionId::new(self.next_function_id);
            self.next_function_id += 1;
            self.context.dispatchers.insert((type_id, name.clone()), id);
            self.dispatcher_keys.push(((type_id, name), span));
        }
    }

    fn lower_function(
        &mut self,
        function: &HirFunction,
        id: MirFunctionId,
    ) -> Result<MirFunction, LowerError> {
        let unit = self.unit;
        let return_type = map_type(unit, &function.return_type).ok_or_else(|| {
            LowerError::new(
                "TGL-E3001",
                format!(
                    "return type '{}' of function '{}' is not supported by code generation yet",
                    function.return_type, function.name
                ),
                function.span,
            )
        })?;
        let owner_name = unit
            .type_decl(function.owner)
            .map_or("<unknown>", |type_decl| type_decl.name.as_str());
        let is_instance = !function.is_static;
        let mut lower = FnLower::new(
            unit,
            &self.context,
            function.owner,
            &function.parameters,
            is_instance,
            return_type,
        )?;
        lower.lower_body(function)?;
        let (parameters, locals, blocks, scope_parents) =
            lower.finish(&function.name, function.span)?;
        Ok(MirFunction {
            id,
            symbol: format!("tegal_fn_{}", id.raw()),
            name: format!("{owner_name}.{}", function.name),
            exported: false,
            parameters,
            locals,
            scope_parents,
            return_type,
            blocks,
            span: function.span,
        })
    }

    fn lower_default_constructor(
        &mut self,
        declaration: &HirType,
        id: MirFunctionId,
    ) -> Result<MirFunction, LowerError> {
        let unit = self.unit;
        let mut lower = FnLower::new(
            unit,
            &self.context,
            declaration.id,
            &[],
            true,
            MirType::Void,
        )?;
        lower.emit_default_constructor_prologue(declaration)?;
        lower.terminate(MirTerminator::Return {
            value: None,
            span: declaration.span,
        });
        let name = format!("{}.<default constructor>", declaration.name);
        let (parameters, locals, blocks, scope_parents) = lower.finish(&name, declaration.span)?;
        Ok(MirFunction {
            id,
            symbol: format!("tegal_fn_{}", id.raw()),
            name,
            exported: false,
            parameters,
            locals,
            scope_parents,
            return_type: MirType::Void,
            blocks,
            span: declaration.span,
        })
    }

    fn lower_dispatcher(
        &mut self,
        key: &(TypeDefId, String),
        span: SourceSpan,
        id: MirFunctionId,
    ) -> Result<MirFunction, LowerError> {
        let unit = self.unit;
        let (declared, name) = key;
        let method_id = lookup_method(unit, *declared, name).ok_or_else(|| {
            LowerError::new(
                "TGL-E3003",
                format!("internal MIR lowering error: cannot resolve dispatch method '{name}'"),
                span,
            )
        })?;
        let method = unit.function(method_id).ok_or_else(|| {
            LowerError::new(
                "TGL-E3003",
                "internal MIR lowering error: unknown dispatch method".to_owned(),
                span,
            )
        })?;
        let return_type = map_type(unit, &method.return_type).ok_or_else(|| {
            LowerError::new(
                "TGL-E3001",
                format!(
                    "return type '{}' of method '{}' is not supported by code generation yet",
                    method.return_type, method.name
                ),
                method.span,
            )
        })?;
        let declared_name = unit
            .type_decl(*declared)
            .map_or("<unknown>", |declaration| declaration.name.as_str());

        let mut locals = Vec::new();
        let this_local = MirLocalId::new(0);
        locals.push(MirLocal {
            id: this_local,
            name: Some("this".to_owned()),
            ty: MirType::Reference,
            scope: 0,
        });
        let mut parameters = vec![this_local];
        for parameter in &method.parameters {
            let ty = map_type(unit, &parameter.ty).ok_or_else(|| {
                LowerError::new(
                    "TGL-E3001",
                    format!(
                        "parameter '{}' of method '{}' has type '{}', which is not supported by code generation yet",
                        parameter.name, method.name, parameter.ty
                    ),
                    parameter.span,
                )
            })?;
            let local = MirLocalId::new(locals.len() as u32);
            locals.push(MirLocal {
                id: local,
                name: Some(parameter.name.clone()),
                ty,
                scope: 0,
            });
            parameters.push(local);
        }

        let mut cases: Vec<(u32, MirFunctionId)> = Vec::new();
        for declaration in &unit.types {
            if declaration.kind != TypeDeclKind::Class || declaration.is_abstract {
                continue;
            }
            if !is_named_subtype(unit, declaration.id, *declared) {
                continue;
            }
            let Some(implementation) = effective_method(unit, declaration.id, name) else {
                return Err(LowerError::new(
                    "TGL-E3003",
                    format!(
                        "internal MIR lowering error: type '{}' has no implementation of '{name}'",
                        declaration.name
                    ),
                    span,
                ));
            };
            let Some(callee) = self.context.function_map.get(&implementation).copied() else {
                return Err(LowerError::new(
                    "TGL-E3003",
                    format!("internal MIR lowering error: implementation of '{name}' has no code"),
                    span,
                ));
            };
            cases.push((declaration.id.raw(), callee));
        }

        let tid = MirLocalId::new(locals.len() as u32);
        locals.push(MirLocal {
            id: tid,
            name: None,
            ty: MirType::U64,
            scope: 0,
        });
        let mut blocks = Vec::new();
        if cases.is_empty() {
            blocks.push(MirBlock {
                id: MirBlockId::new(0),
                instructions: vec![MirInstruction::LoadField {
                    dest: tid,
                    object: this_local,
                    offset: 0,
                    span,
                }],
                terminator: MirTerminator::Trap { span },
            });
        } else {
            let count = cases.len() as u32;
            let fail_block = MirBlockId::new(count * 2);
            let mut check_blocks = Vec::with_capacity(cases.len());
            let mut call_blocks = Vec::with_capacity(cases.len());
            for (index, (type_id, callee)) in cases.iter().enumerate() {
                let index = index as u32;
                let check_block = MirBlockId::new(index);
                let call_block = MirBlockId::new(count + index);
                let type_local = MirLocalId::new(locals.len() as u32);
                locals.push(MirLocal {
                    id: type_local,
                    name: None,
                    ty: MirType::U64,
                    scope: 0,
                });
                let condition_local = MirLocalId::new(locals.len() as u32);
                locals.push(MirLocal {
                    id: condition_local,
                    name: None,
                    ty: MirType::Boolean,
                    scope: 0,
                });
                let mut instructions = Vec::new();
                if index == 0 {
                    instructions.push(MirInstruction::LoadField {
                        dest: tid,
                        object: this_local,
                        offset: 0,
                        span,
                    });
                }
                instructions.push(MirInstruction::Const {
                    dest: type_local,
                    value: MirConst::Integer(i64::from(*type_id)),
                    span,
                });
                instructions.push(MirInstruction::Binary {
                    dest: condition_local,
                    operator: MirBinaryOp::Equal,
                    left: tid,
                    right: type_local,
                    span,
                });
                let else_block = if index + 1 < count {
                    MirBlockId::new(index + 1)
                } else {
                    fail_block
                };
                check_blocks.push(MirBlock {
                    id: check_block,
                    instructions,
                    terminator: MirTerminator::Branch {
                        condition: condition_local,
                        then_block: call_block,
                        else_block,
                        span,
                    },
                });
                let result = if return_type == MirType::Void {
                    None
                } else {
                    let result = MirLocalId::new(locals.len() as u32);
                    locals.push(MirLocal {
                        id: result,
                        name: None,
                        ty: return_type,
                        scope: 0,
                    });
                    Some(result)
                };
                call_blocks.push(MirBlock {
                    id: call_block,
                    instructions: vec![MirInstruction::Call {
                        dest: result,
                        callee: MirCallee::Function(*callee),
                        arguments: parameters.clone(),
                        span,
                    }],
                    terminator: MirTerminator::Return {
                        value: result,
                        span,
                    },
                });
            }
            blocks.extend(check_blocks);
            blocks.extend(call_blocks);
            blocks.push(MirBlock {
                id: fail_block,
                instructions: Vec::new(),
                terminator: MirTerminator::Trap { span },
            });
        }

        Ok(MirFunction {
            id,
            symbol: format!("tegal_fn_{}", id.raw()),
            name: format!("{declared_name}.{name} <dispatch>"),
            exported: false,
            parameters,
            locals,
            scope_parents: vec![0],
            return_type,
            blocks,
            span,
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
        let generated = self.context.function_map.contains_key(&first_id);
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

    fn lower_entry_wrapper(
        &self,
        entry_function_id: FunctionId,
        id: MirFunctionId,
    ) -> Option<MirFunction> {
        let entry = self.unit.function(entry_function_id)?;
        let entry_id = *self.context.function_map.get(&entry_function_id)?;
        let mut locals = Vec::new();
        let mut instructions = Vec::new();
        let mut arguments = Vec::new();
        if !entry.parameters.is_empty() {
            let argument_local = MirLocalId::new(0);
            locals.push(MirLocal {
                id: argument_local,
                name: Some("args".to_owned()),
                ty: MirType::Reference,
                scope: 0,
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
            scope: 0,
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
            scope_parents: vec![0],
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
            let declaration = unit.type_decl(*definition)?;
            match declaration.kind {
                // Enum values are represented by their declaration-order ordinal.
                TypeDeclKind::Enum => Some(MirType::Int),
                // Class and interface values are opaque object references.
                TypeDeclKind::Class | TypeDeclKind::Interface => Some(MirType::Reference),
                TypeDeclKind::Struct => None,
            }
        }
        TypeKind::Named {
            definition: None,
            name,
            arguments,
        } if name == "String" && arguments.is_empty() => Some(MirType::Reference),
        TypeKind::Pointer { .. } => Some(MirType::Pointer),
        TypeKind::Null => Some(MirType::Reference),
        _ => None,
    }
}

fn is_lowerable_function(unit: &HirUnit, function: &HirFunction) -> bool {
    if function.is_abstract || function.body.is_none() {
        return false;
    }
    if function.is_static || function.is_constructor {
        return true;
    }
    unit.type_decl(function.owner)
        .is_some_and(|declaration| declaration.kind == TypeDeclKind::Class)
}

fn explicit_constructor(unit: &HirUnit, declaration: &HirType) -> Option<FunctionId> {
    declaration.functions.iter().copied().find(|id| {
        unit.function(*id)
            .is_some_and(|function| function.is_constructor)
    })
}

fn declared_type_id(ty: &Type) -> Option<TypeDefId> {
    if ty.array_dimensions > 0 {
        return None;
    }
    match &ty.kind {
        TypeKind::Named {
            definition: Some(id),
            arguments,
            ..
        } if arguments.is_empty() => Some(*id),
        _ => None,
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
        let Some(declaration) = unit.type_decl(id) else {
            break;
        };
        current = if declaration.kind == TypeDeclKind::Class {
            declaration.extends.first().and_then(declared_type_id)
        } else {
            None
        };
    }
    chain
}

fn interface_ancestors(unit: &HirUnit, start: TypeDefId) -> Vec<TypeDefId> {
    let mut result = Vec::new();
    let mut stack = vec![start];
    while let Some(id) = stack.pop() {
        if result.contains(&id) {
            continue;
        }
        result.push(id);
        let Some(declaration) = unit.type_decl(id) else {
            continue;
        };
        if declaration.kind == TypeDeclKind::Interface {
            for parent in declaration.extends.iter().rev() {
                if let Some(parent) = declared_type_id(parent) {
                    stack.push(parent);
                }
            }
        }
    }
    result
}

fn implemented_interfaces(unit: &HirUnit, class: TypeDefId) -> Vec<TypeDefId> {
    let mut result = Vec::new();
    for class_id in class_chain(unit, class) {
        let Some(declaration) = unit.type_decl(class_id) else {
            continue;
        };
        if declaration.kind != TypeDeclKind::Class {
            continue;
        }
        for interface in &declaration.implements {
            let Some(interface) = declared_type_id(interface) else {
                continue;
            };
            for ancestor in interface_ancestors(unit, interface) {
                if !result.contains(&ancestor) {
                    result.push(ancestor);
                }
            }
        }
    }
    result
}

fn is_named_subtype(unit: &HirUnit, sub: TypeDefId, sup: TypeDefId) -> bool {
    if sub == sup {
        return true;
    }
    let Some(declaration) = unit.type_decl(sub) else {
        return false;
    };
    match declaration.kind {
        TypeDeclKind::Class => {
            class_chain(unit, sub).contains(&sup)
                || implemented_interfaces(unit, sub).contains(&sup)
        }
        TypeDeclKind::Interface => interface_ancestors(unit, sub).contains(&sup),
        TypeDeclKind::Struct | TypeDeclKind::Enum => false,
    }
}

fn find_own_method(unit: &HirUnit, type_id: TypeDefId, name: &str) -> Option<FunctionId> {
    let declaration = unit.type_decl(type_id)?;
    declaration.functions.iter().copied().find(|function_id| {
        unit.function(*function_id)
            .is_some_and(|function| !function.is_constructor && function.name == name)
    })
}

fn lookup_method_in_chain(unit: &HirUnit, start: TypeDefId, name: &str) -> Option<FunctionId> {
    for id in class_chain(unit, start) {
        if let Some(method) = find_own_method(unit, id, name) {
            return Some(method);
        }
    }
    None
}

fn lookup_method(unit: &HirUnit, start: TypeDefId, name: &str) -> Option<FunctionId> {
    let declaration = unit.type_decl(start)?;
    if declaration.kind == TypeDeclKind::Interface {
        for id in interface_ancestors(unit, start) {
            if let Some(method) = find_own_method(unit, id, name) {
                return Some(method);
            }
        }
        return None;
    }
    if let Some(method) = lookup_method_in_chain(unit, start, name) {
        return Some(method);
    }
    for interface in implemented_interfaces(unit, start) {
        if let Some(method) = find_own_method(unit, interface, name) {
            return Some(method);
        }
    }
    None
}

fn effective_method(unit: &HirUnit, class: TypeDefId, name: &str) -> Option<FunctionId> {
    for current in class_chain(unit, class) {
        let Some(method) = find_own_method(unit, current, name) else {
            continue;
        };
        if current != class {
            let Some(function) = unit.function(method) else {
                continue;
            };
            if function.visibility == MemberVisibility::Private {
                continue;
            }
        }
        return Some(method);
    }
    None
}

/// Returns whether an instance call to `method_id` with a receiver declared as
/// `declared` must go through a synthetic dispatcher. Direct calls are used
/// whenever every concrete subtype resolves to the same implementation.
fn method_requires_dispatch(unit: &HirUnit, declared: TypeDefId, method_id: FunctionId) -> bool {
    let Some(function) = unit.function(method_id) else {
        return false;
    };
    if function.is_static || function.visibility == MemberVisibility::Private {
        return false;
    }
    if function.is_abstract || function.body.is_none() {
        return true;
    }
    for declaration in &unit.types {
        if declaration.kind != TypeDeclKind::Class || declaration.is_abstract {
            continue;
        }
        if !is_named_subtype(unit, declaration.id, declared) {
            continue;
        }
        match effective_method(unit, declaration.id, &function.name) {
            Some(implementation) if implementation == method_id => {}
            _ => return true,
        }
    }
    false
}

fn collect_dispatch_requests(
    unit: &HirUnit,
    function_map: &HashMap<FunctionId, MirFunctionId>,
    requests: &mut BTreeMap<(u32, String), SourceSpan>,
) {
    for function in &unit.functions {
        if !function_map.contains_key(&function.id) {
            continue;
        }
        let Some(body) = &function.body else {
            continue;
        };
        collect_block_requests(unit, body, requests);
    }
    for declaration in &unit.types {
        if declaration.kind != TypeDeclKind::Class {
            continue;
        }
        for field in &declaration.fields {
            if field.is_static {
                continue;
            }
            if let Some(initializer) = &field.initializer {
                collect_expr_requests(unit, initializer, requests);
            }
        }
    }
}

fn collect_block_requests(
    unit: &HirUnit,
    body: &HirBlock,
    requests: &mut BTreeMap<(u32, String), SourceSpan>,
) {
    for statement in &body.statements {
        collect_statement_requests(unit, statement, requests);
    }
}

fn collect_statement_requests(
    unit: &HirUnit,
    statement: &HirStatement,
    requests: &mut BTreeMap<(u32, String), SourceSpan>,
) {
    match statement {
        HirStatement::Block(block) => collect_block_requests(unit, block, requests),
        HirStatement::Unsafe { block, .. } => collect_block_requests(unit, block, requests),
        HirStatement::Local { initializer, .. } => {
            if let Some(initializer) = initializer {
                collect_expr_requests(unit, initializer, requests);
            }
        }
        HirStatement::Expression { expression, .. } => {
            collect_expr_requests(unit, expression, requests);
        }
        HirStatement::Return { value, .. } => {
            if let Some(value) = value {
                collect_expr_requests(unit, value, requests);
            }
        }
        HirStatement::If {
            condition,
            then_branch,
            else_branch,
            ..
        } => {
            collect_expr_requests(unit, condition, requests);
            collect_statement_requests(unit, then_branch, requests);
            if let Some(else_branch) = else_branch {
                collect_statement_requests(unit, else_branch, requests);
            }
        }
        HirStatement::While {
            condition, body, ..
        } => {
            collect_expr_requests(unit, condition, requests);
            collect_statement_requests(unit, body, requests);
        }
        HirStatement::Break { .. } | HirStatement::Continue { .. } | HirStatement::Empty { .. } => {
        }
    }
}

fn collect_expr_requests(
    unit: &HirUnit,
    expression: &HirExpr,
    requests: &mut BTreeMap<(u32, String), SourceSpan>,
) {
    match &expression.kind {
        HirExprKind::Literal(_)
        | HirExprKind::Local(_)
        | HirExprKind::This
        | HirExprKind::Super
        | HirExprKind::EnumConstant { .. }
        | HirExprKind::Error => {}
        HirExprKind::Field { receiver, .. } => {
            if let Some(receiver) = receiver {
                collect_expr_requests(unit, receiver, requests);
            }
        }
        HirExprKind::Call {
            target,
            receiver,
            arguments,
        } => {
            if let Some(receiver) = receiver {
                collect_expr_requests(unit, receiver, requests);
                if let CallTarget::Function(function_id) = target {
                    if !matches!(receiver.kind, HirExprKind::Super) {
                        if let Some(function) = unit.function(*function_id) {
                            if !function.is_static {
                                if let Some(declared) = declared_type_id(&receiver.ty) {
                                    if method_requires_dispatch(unit, declared, *function_id) {
                                        requests
                                            .entry((declared.raw(), function.name.clone()))
                                            .or_insert(expression.span);
                                    }
                                }
                            }
                        }
                    }
                }
            }
            for argument in arguments {
                collect_expr_requests(unit, argument, requests);
            }
        }
        HirExprKind::New { arguments, .. } | HirExprKind::SuperCall { arguments, .. } => {
            for argument in arguments {
                collect_expr_requests(unit, argument, requests);
            }
        }
        HirExprKind::Unary { operand, .. } => collect_expr_requests(unit, operand, requests),
        HirExprKind::Binary { left, right, .. } => {
            collect_expr_requests(unit, left, requests);
            collect_expr_requests(unit, right, requests);
        }
        HirExprKind::Assignment { target, value, .. } => {
            collect_expr_requests(unit, target, requests);
            collect_expr_requests(unit, value, requests);
        }
        HirExprKind::Cast { expression, .. } => collect_expr_requests(unit, expression, requests),
        HirExprKind::Move(inner) => collect_expr_requests(unit, inner, requests),
        HirExprKind::WeakUpgrade { weak } => collect_expr_requests(unit, weak, requests),
    }
}

fn zero_const(ty: MirType) -> MirConst {
    match ty {
        MirType::Float | MirType::Double => MirConst::Float(0.0),
        MirType::Boolean => MirConst::Boolean(false),
        MirType::Char => MirConst::Char('\0'),
        MirType::Reference | MirType::Pointer => MirConst::Null,
        _ => MirConst::Integer(0),
    }
}

/// Size in bytes of the MIR representation of a value type (ADR 0024). Returns
/// `None` for `void`, which has no storage representation.
fn mir_type_size(ty: MirType) -> Option<i64> {
    match ty {
        MirType::Void => None,
        MirType::Boolean | MirType::Byte | MirType::U8 => Some(1),
        MirType::Short | MirType::U16 => Some(2),
        MirType::Int | MirType::U32 | MirType::Char | MirType::Float => Some(4),
        MirType::Long | MirType::U64 | MirType::Double => Some(8),
        MirType::Isize | MirType::Usize | MirType::Reference | MirType::Pointer => Some(8),
    }
}

fn unsupported_static_initializer(field_name: &str, span: SourceSpan) -> LowerError {
    LowerError::new(
        "TGL-E3001",
        format!(
            "static field '{field_name}' initializer is not a compile-time constant supported by code generation yet"
        ),
        span,
    )
}

fn evaluate_static_initializer(
    expression: &HirExpr,
    target: MirType,
    field_name: &str,
) -> Result<MirConst, LowerError> {
    match &expression.kind {
        HirExprKind::Literal(literal) => {
            literal_static_const(literal, target, expression, field_name)
        }
        HirExprKind::Unary { operator, operand } => {
            let value = evaluate_static_initializer(operand, target, field_name)?;
            match operator {
                UnaryOperator::Plus => Ok(value),
                UnaryOperator::Negate => match value {
                    MirConst::Integer(value) => {
                        value.checked_neg().map(MirConst::Integer).ok_or_else(|| {
                            LowerError::new(
                                "TGL-E3001",
                                format!("static field '{field_name}' initializer overflows"),
                                expression.span,
                            )
                        })
                    }
                    MirConst::Float(value) => Ok(MirConst::Float(-value)),
                    _ => Err(unsupported_static_initializer(field_name, expression.span)),
                },
                UnaryOperator::Not
                | UnaryOperator::BitNot
                | UnaryOperator::AddressOf
                | UnaryOperator::AddressOfMut
                | UnaryOperator::Dereference => {
                    Err(unsupported_static_initializer(field_name, expression.span))
                }
            }
        }
        _ => Err(unsupported_static_initializer(field_name, expression.span)),
    }
}

fn literal_static_const(
    literal: &Literal,
    target: MirType,
    expression: &HirExpr,
    field_name: &str,
) -> Result<MirConst, LowerError> {
    match literal {
        Literal::Integer(text) => {
            let value = parse_integer_literal(text, expression)?;
            if target.is_float() {
                Ok(MirConst::Float(value as f64))
            } else if target.is_integer() {
                Ok(MirConst::Integer(value))
            } else {
                Err(unsupported_static_initializer(field_name, expression.span))
            }
        }
        Literal::Float(text) => {
            let value = text.parse::<f64>().map_err(|_| {
                LowerError::new(
                    "TGL-E3003",
                    format!("internal MIR lowering error: invalid float literal '{text}'"),
                    expression.span,
                )
            })?;
            if target.is_float() {
                Ok(MirConst::Float(value))
            } else {
                Err(unsupported_static_initializer(field_name, expression.span))
            }
        }
        Literal::Boolean(value) if target == MirType::Boolean => Ok(MirConst::Boolean(*value)),
        Literal::Char(value) if target == MirType::Char => Ok(MirConst::Char(*value)),
        Literal::Null if matches!(target, MirType::Reference | MirType::Pointer) => {
            Ok(MirConst::Null)
        }
        _ => Err(unsupported_static_initializer(field_name, expression.span)),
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
    // A null literal has the MIR type `Reference` and is assignable to any
    // raw pointer type (ADR 0022).
    if from == MirType::Reference && to == MirType::Pointer {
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

type LoweredBody = (Vec<MirLocalId>, Vec<MirLocal>, Vec<MirBlock>, Vec<u32>);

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
    /// Number of active lexical scopes when the loop body started; `break`
    /// and `continue` release drop scopes nested deeper than this.
    scope_depth: usize,
}

struct BlockBuilder {
    id: MirBlockId,
    instructions: Vec<MirInstruction>,
    terminator: Option<MirTerminator>,
}

/// A pending deterministic destruction queued for a lexical scope exit.
#[derive(Clone)]
struct PendingDrop {
    /// The reference local produced by the allocation.
    object: MirLocalId,
    /// The allocation source span.
    span: SourceSpan,
    /// Destructor methods to invoke in order (most derived class first).
    destructors: Vec<MirFunctionId>,
    /// Whether the allocation is also released through `tegal_free`.
    free: bool,
    /// Explicit shared or weak reference release emitted at scope exit.
    release: Option<MirReleaseKind>,
}

/// A lowered operand of raw-pointer arithmetic: the HIR expression for pointee
/// inspection plus its MIR local and type (ADR 0024).
struct PointerOperand<'a> {
    expression: &'a HirExpr,
    value: MirLocalId,
    ty: MirType,
}

struct FnLower<'a> {
    unit: &'a HirUnit,
    context: &'a LoweringContext,
    owner: TypeDefId,
    this_local: Option<MirLocalId>,
    parameter_locals: Vec<MirLocalId>,
    return_type: MirType,
    locals: Vec<MirLocal>,
    local_map: HashMap<LocalId, MirLocalId>,
    blocks: Vec<BlockBuilder>,
    current: Option<MirBlockId>,
    loop_stack: Vec<LoopTargets>,
    /// Parent scope index for each allocated lexical scope.
    scope_parents: Vec<u32>,
    /// Pending owned allocations per lexical scope, in declaration order;
    /// scope `0` is the function scope.
    scope_drops: Vec<Vec<PendingDrop>>,
    /// Stack of currently active lexical scope indices (innermost last).
    active_scopes: Vec<u32>,
    /// Explicit ownership kind for lowered `shared`/`weak` bindings.
    owned_locals: HashMap<MirLocalId, OwnershipKind>,
    /// Temporaries holding a retained strong reference produced by
    /// `weak.upgrade()`; they are released after the enclosing statement.
    temp_releases: Vec<(MirLocalId, SourceSpan)>,
}

impl<'a> FnLower<'a> {
    fn new(
        unit: &'a HirUnit,
        context: &'a LoweringContext,
        owner: TypeDefId,
        parameters: &[HirParameter],
        is_instance: bool,
        return_type: MirType,
    ) -> Result<Self, LowerError> {
        let mut lower = Self {
            unit,
            context,
            owner,
            this_local: None,
            parameter_locals: Vec::new(),
            return_type,
            locals: Vec::new(),
            local_map: HashMap::new(),
            blocks: Vec::new(),
            current: Some(MirBlockId::new(0)),
            loop_stack: Vec::new(),
            scope_parents: vec![0],
            scope_drops: vec![Vec::new()],
            active_scopes: vec![0],
            owned_locals: HashMap::new(),
            temp_releases: Vec::new(),
        };
        lower.push_block();
        if is_instance {
            let this = lower.declare_local(Some("this".to_owned()), MirType::Reference);
            lower.this_local = Some(this);
            lower.parameter_locals.push(this);
        }
        for parameter in parameters {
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
            lower.parameter_locals.push(local);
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
        let scope = self.current_scope();
        self.locals.push(MirLocal {
            id,
            name,
            ty,
            scope,
        });
        id
    }

    fn current_scope(&self) -> u32 {
        self.active_scopes.last().copied().unwrap_or(0)
    }

    /// Enters a new lexical scope nested in the current one.
    fn push_scope(&mut self) {
        let parent = self.current_scope();
        let id = self.scope_parents.len() as u32;
        self.scope_parents.push(parent);
        self.scope_drops.push(Vec::new());
        self.active_scopes.push(id);
    }

    /// Leaves the innermost lexical scope, emitting `FreeObject` markers for
    /// its pending explicit `heap` allocations when the current block is still
    /// open. A terminated block (a `return`, `break`, or `continue` path) has
    /// already emitted its own markers while unwinding.
    fn exit_scope(&mut self) {
        let Some(id) = self.active_scopes.pop() else {
            return;
        };
        self.emit_pending_drops(id);
        if let Some(drops) = self.scope_drops.get_mut(id as usize) {
            drops.clear();
        }
    }

    /// Queues an owned allocation for deterministic destruction when its
    /// declaring lexical scope exits.
    fn record_drop(
        &mut self,
        object: MirLocalId,
        span: SourceSpan,
        destructors: Vec<MirFunctionId>,
        free: bool,
    ) {
        if destructors.is_empty() && !free {
            return;
        }
        let scope = self.current_scope() as usize;
        if let Some(drops) = self.scope_drops.get_mut(scope) {
            drops.push(PendingDrop {
                object,
                span,
                destructors,
                free,
                release: None,
            });
        }
    }

    /// Queues an explicit shared or weak release for a binding when its
    /// declaring lexical scope exits (ADR 0021).
    fn record_release(&mut self, object: MirLocalId, span: SourceSpan, kind: MirReleaseKind) {
        let scope = self.current_scope() as usize;
        if let Some(drops) = self.scope_drops.get_mut(scope) {
            drops.push(PendingDrop {
                object,
                span,
                destructors: Vec::new(),
                free: false,
                release: Some(kind),
            });
        }
    }

    /// Releases temporary strong references produced by `weak.upgrade()` in
    /// the current block (ADR 0021).
    fn emit_temp_releases(&mut self) {
        let pending = std::mem::take(&mut self.temp_releases);
        for (object, span) in pending {
            self.emit(MirInstruction::ReleaseObject {
                object,
                kind: MirReleaseKind::Shared,
                span,
            });
        }
    }

    /// Emits `DropObject` and `FreeObject` markers for `scope` in reverse
    /// declaration order without consuming the pending entries, so sibling
    /// control-flow paths still release the same allocations independently.
    fn emit_pending_drops(&mut self, scope: u32) {
        if self.current.is_none() {
            return;
        }
        let pending: Vec<PendingDrop> = self
            .scope_drops
            .get(scope as usize)
            .cloned()
            .unwrap_or_default();
        for drop in pending.into_iter().rev() {
            for destructor in &drop.destructors {
                self.emit(MirInstruction::DropObject {
                    object: drop.object,
                    destructor: MirCallee::Function(*destructor),
                    span: drop.span,
                });
            }
            if drop.free {
                self.emit(MirInstruction::FreeObject {
                    object: drop.object,
                    span: drop.span,
                });
            }
            if let Some(kind) = drop.release {
                self.emit(MirInstruction::ReleaseObject {
                    object: drop.object,
                    kind,
                    span: drop.span,
                });
            }
        }
    }

    /// Releases every active scope, innermost first, before a `return` or an
    /// implicit end-of-function return.
    fn emit_all_pending_drops(&mut self) {
        if self.current.is_none() {
            return;
        }
        let active = self.active_scopes.clone();
        for scope in active.into_iter().rev() {
            self.emit_pending_drops(scope);
        }
    }

    /// Releases scopes entered inside the innermost loop body before a `break`
    /// or `continue` jump, leaving outer scopes alive.
    fn emit_loop_exit_drops(&mut self, scope_depth: usize) {
        if self.current.is_none() {
            return;
        }
        let active: Vec<u32> = self
            .active_scopes
            .iter()
            .skip(scope_depth)
            .copied()
            .collect();
        for scope in active.into_iter().rev() {
            self.emit_pending_drops(scope);
        }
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
        let mut first_statement = 0;
        if function.is_constructor {
            let starts_with_super_call = matches!(
                body.statements.first(),
                Some(HirStatement::Expression { expression, .. })
                    if matches!(expression.kind, HirExprKind::SuperCall { .. })
            );
            if starts_with_super_call {
                let Some(HirStatement::Expression { expression, .. }) = body.statements.first()
                else {
                    return Err(LowerError::new(
                        "TGL-E3003",
                        "internal MIR lowering error: malformed constructor prologue".to_owned(),
                        function.span,
                    ));
                };
                self.lower_super_call_expression(expression)?;
                first_statement = 1;
            } else {
                self.emit_implicit_super_call(self.owner, function.span)?;
            }
            self.emit_field_initializers(self.owner)?;
        }
        for statement in &body.statements[first_statement..] {
            if self.current.is_none() {
                break;
            }
            self.lower_statement(statement)?;
        }
        self.emit_all_pending_drops();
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

    fn finish(mut self, function_name: &str, span: SourceSpan) -> Result<LoweredBody, LowerError> {
        let mut blocks = Vec::with_capacity(self.blocks.len());
        for block in self.blocks.drain(..) {
            let Some(terminator) = block.terminator else {
                return Err(LowerError::new(
                    "TGL-E3003",
                    format!(
                        "internal MIR lowering error: block {} in '{function_name}' has no terminator",
                        block.id.raw()
                    ),
                    span,
                ));
            };
            blocks.push(MirBlock {
                id: block.id,
                instructions: block.instructions,
                terminator,
            });
        }
        Ok((
            self.parameter_locals,
            self.locals,
            blocks,
            self.scope_parents,
        ))
    }

    fn emit_implicit_super_call(
        &mut self,
        class: TypeDefId,
        span: SourceSpan,
    ) -> Result<(), LowerError> {
        let unit = self.unit;
        let parent = unit
            .type_decl(class)
            .and_then(|declaration| declaration.extends.first())
            .and_then(declared_type_id);
        let Some(parent) = parent else {
            return Ok(());
        };
        let Some(this) = self.this_local else {
            return Err(LowerError::new(
                "TGL-E3003",
                "internal MIR lowering error: superclass constructor call outside an instance context"
                    .to_owned(),
                span,
            ));
        };
        let callee = if let Some(declaration) = unit.type_decl(parent) {
            if let Some(constructor_id) = explicit_constructor(unit, declaration) {
                let has_parameters = unit
                    .function(constructor_id)
                    .is_some_and(|constructor| !constructor.parameters.is_empty());
                if has_parameters {
                    return Err(LowerError::new(
                        "TGL-E3003",
                        "internal MIR lowering error: superclass has no no-argument constructor"
                            .to_owned(),
                        span,
                    ));
                }
                self.context.function_map.get(&constructor_id).copied()
            } else {
                self.context.default_constructors.get(&parent).copied()
            }
        } else {
            None
        };
        let Some(callee) = callee else {
            return Err(LowerError::new(
                "TGL-E3003",
                "internal MIR lowering error: superclass constructor has no code generated"
                    .to_owned(),
                span,
            ));
        };
        self.emit(MirInstruction::Call {
            dest: None,
            callee: MirCallee::Function(callee),
            arguments: vec![this],
            span,
        });
        Ok(())
    }

    fn emit_field_initializers(&mut self, class: TypeDefId) -> Result<(), LowerError> {
        let unit = self.unit;
        let Some(declaration) = unit.type_decl(class) else {
            return Ok(());
        };
        let Some(this) = self.this_local else {
            return Err(LowerError::new(
                "TGL-E3003",
                "internal MIR lowering error: field initializers outside an instance context"
                    .to_owned(),
                declaration.span,
            ));
        };
        for field in &declaration.fields {
            if field.is_static {
                continue;
            }
            let Some(initializer) = &field.initializer else {
                continue;
            };
            let field_ty = map_type(unit, &field.ty).ok_or_else(|| {
                LowerError::new(
                    "TGL-E3001",
                    format!(
                        "field '{}' has type '{}', which is not supported by code generation yet",
                        field.name, field.ty
                    ),
                    field.span,
                )
            })?;
            let offset = self
                .context
                .field_offsets
                .get(&field.id)
                .copied()
                .ok_or_else(|| {
                    LowerError::new(
                        "TGL-E3003",
                        "internal MIR lowering error: field has no layout offset".to_owned(),
                        field.span,
                    )
                })?;
            let value = self.lower_value(initializer)?;
            let value_ty = self.value_type(initializer)?;
            let converted = self.convert(value, value_ty, field_ty, initializer.span)?;
            self.emit(MirInstruction::StoreField {
                object: this,
                offset,
                value: converted,
                span: initializer.span,
            });
        }
        Ok(())
    }

    fn emit_default_constructor_prologue(
        &mut self,
        declaration: &HirType,
    ) -> Result<(), LowerError> {
        self.emit_implicit_super_call(declaration.id, declaration.span)?;
        self.emit_field_initializers(declaration.id)
    }

    fn lower_super_call_expression(&mut self, expression: &HirExpr) -> Result<(), LowerError> {
        let HirExprKind::SuperCall {
            type_def,
            constructor,
            arguments,
        } = &expression.kind
        else {
            return Err(LowerError::new(
                "TGL-E3003",
                "internal MIR lowering error: expected a 'super(...)' call".to_owned(),
                expression.span,
            ));
        };
        let unit = self.unit;
        let Some(this) = self.this_local else {
            return Err(LowerError::new(
                "TGL-E3003",
                "internal MIR lowering error: 'super(...)' outside a constructor".to_owned(),
                expression.span,
            ));
        };
        let (callee, parameters): (MirFunctionId, &[HirParameter]) = if let Some(constructor_id) =
            constructor
        {
            let Some(function) = unit.function(*constructor_id) else {
                return Err(LowerError::new(
                    "TGL-E3003",
                    "internal MIR lowering error: unknown superclass constructor".to_owned(),
                    expression.span,
                ));
            };
            let Some(callee) = self.context.function_map.get(constructor_id).copied() else {
                return Err(LowerError::new(
                    "TGL-E3003",
                    "internal MIR lowering error: superclass constructor has no code generated"
                        .to_owned(),
                    expression.span,
                ));
            };
            (callee, function.parameters.as_slice())
        } else {
            let Some(callee) = self.context.default_constructors.get(type_def).copied() else {
                return Err(LowerError::new(
                        "TGL-E3003",
                        "internal MIR lowering error: superclass default constructor has no code generated"
                            .to_owned(),
                        expression.span,
                    ));
            };
            (callee, &[])
        };
        if arguments.len() != parameters.len() {
            return Err(LowerError::new(
                "TGL-E3003",
                "internal MIR lowering error: constructor argument count mismatch".to_owned(),
                expression.span,
            ));
        }
        let mut lowered_arguments = Vec::with_capacity(arguments.len() + 1);
        lowered_arguments.push(this);
        for (argument, parameter) in arguments.iter().zip(parameters) {
            let value = self.lower_value(argument)?;
            let value_ty = self.value_type(argument)?;
            let parameter_ty = map_type(unit, &parameter.ty).ok_or_else(|| {
                LowerError::new(
                    "TGL-E3001",
                    format!(
                        "parameter type '{}' of the superclass constructor is not supported by code generation yet",
                        parameter.ty
                    ),
                    argument.span,
                )
            })?;
            let converted = self.convert(value, value_ty, parameter_ty, argument.span)?;
            lowered_arguments.push(converted);
        }
        self.emit(MirInstruction::Call {
            dest: None,
            callee: MirCallee::Function(callee),
            arguments: lowered_arguments,
            span: expression.span,
        });
        Ok(())
    }

    fn lower_receiver_object(&mut self, receiver: &HirExpr) -> Result<MirLocalId, LowerError> {
        if matches!(receiver.kind, HirExprKind::Super) {
            return self.this_local.ok_or_else(|| {
                LowerError::new(
                    "TGL-E3003",
                    "internal MIR lowering error: 'super' receiver outside an instance context"
                        .to_owned(),
                    receiver.span,
                )
            });
        }
        self.lower_value(receiver)
    }

    fn lower_field_access(
        &mut self,
        expression: &HirExpr,
        receiver: Option<&HirExpr>,
        field_id: FieldId,
    ) -> Result<Option<MirLocalId>, LowerError> {
        let unit = self.unit;
        let Some(field) = unit.field(field_id) else {
            return Err(LowerError::new(
                "TGL-E3003",
                "internal MIR lowering error: unknown field".to_owned(),
                expression.span,
            ));
        };
        let field_ty = map_type(unit, &field.ty).ok_or_else(|| {
            LowerError::new(
                "TGL-E3001",
                format!(
                    "field '{}' has type '{}', which is not supported by code generation yet",
                    field.name, field.ty
                ),
                field.span,
            )
        })?;
        let dest = self.declare_local(None, field_ty);
        if field.is_static {
            if let Some(receiver) = receiver {
                if !matches!(receiver.kind, HirExprKind::Super) {
                    let _ = self.lower_value(receiver)?;
                }
            }
            let Some(global) = self.context.static_fields.get(&field_id).copied() else {
                return Err(LowerError::new(
                    "TGL-E3003",
                    "internal MIR lowering error: static field has no global".to_owned(),
                    field.span,
                ));
            };
            self.emit(MirInstruction::LoadGlobal {
                dest,
                global,
                span: expression.span,
            });
            return Ok(Some(dest));
        }
        let Some(receiver) = receiver else {
            return Err(LowerError::new(
                "TGL-E3003",
                "internal MIR lowering error: instance field access without a receiver".to_owned(),
                expression.span,
            ));
        };
        let object = self.lower_receiver_object(receiver)?;
        self.emit(MirInstruction::CheckNonNull {
            value: object,
            span: expression.span,
        });
        let offset = self
            .context
            .field_offsets
            .get(&field_id)
            .copied()
            .ok_or_else(|| {
                LowerError::new(
                    "TGL-E3003",
                    "internal MIR lowering error: field has no layout offset".to_owned(),
                    field.span,
                )
            })?;
        self.emit(MirInstruction::LoadField {
            dest,
            object,
            offset,
            span: expression.span,
        });
        Ok(Some(dest))
    }

    fn lower_field_address(
        &mut self,
        expression: &HirExpr,
        receiver: Option<&HirExpr>,
        field_id: FieldId,
    ) -> Result<Option<MirLocalId>, LowerError> {
        let unit = self.unit;
        let Some(field) = unit.field(field_id) else {
            return Err(LowerError::new(
                "TGL-E3003",
                "internal MIR lowering error: unknown field".to_owned(),
                expression.span,
            ));
        };
        if map_type(unit, &field.ty).is_none() {
            return Err(LowerError::new(
                "TGL-E3001",
                format!(
                    "field '{}' has type '{}', which is not supported by code generation yet",
                    field.name, field.ty
                ),
                field.span,
            ));
        }
        let result_ty = self.value_type(expression)?;
        if result_ty != MirType::Pointer {
            return Err(LowerError::new(
                "TGL-E3003",
                "internal MIR lowering error: address-of result is not a pointer".to_owned(),
                expression.span,
            ));
        }
        if field.is_static {
            if let Some(receiver) = receiver {
                if !matches!(receiver.kind, HirExprKind::Super) {
                    let _ = self.lower_value(receiver)?;
                }
            }
            let Some(global) = self.context.static_fields.get(&field_id).copied() else {
                return Err(LowerError::new(
                    "TGL-E3003",
                    "internal MIR lowering error: static field has no global".to_owned(),
                    field.span,
                ));
            };
            let dest = self.declare_local(None, result_ty);
            self.emit(MirInstruction::GlobalAddress {
                dest,
                global,
                span: expression.span,
            });
            return Ok(Some(dest));
        }
        let Some(receiver) = receiver else {
            return Err(LowerError::new(
                "TGL-E3003",
                "internal MIR lowering error: instance field address without a receiver".to_owned(),
                expression.span,
            ));
        };
        let object = self.lower_receiver_object(receiver)?;
        self.emit(MirInstruction::CheckNonNull {
            value: object,
            span: expression.span,
        });
        let offset = self
            .context
            .field_offsets
            .get(&field_id)
            .copied()
            .ok_or_else(|| {
                LowerError::new(
                    "TGL-E3003",
                    "internal MIR lowering error: field has no layout offset".to_owned(),
                    field.span,
                )
            })?;
        let dest = self.declare_local(None, result_ty);
        self.emit(MirInstruction::FieldAddress {
            dest,
            object,
            offset,
            span: expression.span,
        });
        Ok(Some(dest))
    }

    fn lower_address_of_dereference(
        &mut self,
        expression: &HirExpr,
        pointer: &HirExpr,
    ) -> Result<Option<MirLocalId>, LowerError> {
        let value = self.lower_value(pointer)?;
        let pointer_ty = self.value_type(pointer)?;
        if pointer_ty != MirType::Pointer {
            return Err(LowerError::new(
                "TGL-E3003",
                format!(
                    "internal MIR lowering error: address of non-pointer dereference '{pointer_ty}'"
                ),
                expression.span,
            ));
        }
        let result_ty = self.value_type(expression)?;
        if result_ty != MirType::Pointer {
            return Err(LowerError::new(
                "TGL-E3003",
                "internal MIR lowering error: address-of result is not a pointer".to_owned(),
                expression.span,
            ));
        }
        Ok(Some(value))
    }

    fn lower_new(
        &mut self,
        expression: &HirExpr,
        type_def: TypeDefId,
        arguments: &[HirExpr],
        requested_storage: Option<MirObjectStorage>,
        shared: bool,
    ) -> Result<Option<MirLocalId>, LowerError> {
        let unit = self.unit;
        let Some(declaration) = unit.type_decl(type_def) else {
            return Err(LowerError::new(
                "TGL-E3003",
                "internal MIR lowering error: unknown constructed type".to_owned(),
                expression.span,
            ));
        };
        let size = self
            .context
            .object_sizes
            .get(&type_def)
            .copied()
            .ok_or_else(|| {
                LowerError::new(
                    "TGL-E3003",
                    "internal MIR lowering error: constructed type has no layout".to_owned(),
                    declaration.span,
                )
            })?;
        let (callee, parameters): (MirFunctionId, &[HirParameter]) =
            if let Some(constructor_id) = explicit_constructor(unit, declaration) {
                let Some(function) = unit.function(constructor_id) else {
                    return Err(LowerError::new(
                        "TGL-E3003",
                        "internal MIR lowering error: unknown constructor".to_owned(),
                        expression.span,
                    ));
                };
                let Some(callee) = self.context.function_map.get(&constructor_id).copied() else {
                    return Err(LowerError::new(
                        "TGL-E3003",
                        "internal MIR lowering error: constructor has no code generated".to_owned(),
                        expression.span,
                    ));
                };
                (callee, function.parameters.as_slice())
            } else {
                let Some(callee) = self.context.default_constructors.get(&type_def).copied() else {
                    return Err(LowerError::new(
                        "TGL-E3003",
                        "internal MIR lowering error: default constructor has no code generated"
                            .to_owned(),
                        expression.span,
                    ));
                };
                (callee, &[])
            };
        if arguments.len() != parameters.len() {
            return Err(LowerError::new(
                "TGL-E3003",
                "internal MIR lowering error: constructor argument count mismatch".to_owned(),
                expression.span,
            ));
        }
        let mut lowered_arguments = Vec::with_capacity(arguments.len());
        for (argument, parameter) in arguments.iter().zip(parameters) {
            let value = self.lower_value(argument)?;
            let value_ty = self.value_type(argument)?;
            let parameter_ty = map_type(unit, &parameter.ty).ok_or_else(|| {
                LowerError::new(
                    "TGL-E3001",
                    format!(
                        "parameter type '{}' of the constructor is not supported by code generation yet",
                        parameter.ty
                    ),
                    argument.span,
                )
            })?;
            let converted = self.convert(value, value_ty, parameter_ty, argument.span)?;
            lowered_arguments.push(converted);
        }
        let dest = self.declare_local(None, MirType::Reference);
        if shared {
            self.emit(MirInstruction::NewSharedObject {
                dest,
                type_id: u64::from(type_def.raw()),
                size,
                span: expression.span,
            });
        } else {
            self.emit(MirInstruction::NewObject {
                dest,
                type_id: u64::from(type_def.raw()),
                size,
                storage: requested_storage.unwrap_or(MirObjectStorage::Heap),
                pinned: requested_storage.is_some(),
                span: expression.span,
            });
        }
        let mut call_arguments = Vec::with_capacity(lowered_arguments.len() + 1);
        call_arguments.push(dest);
        call_arguments.extend(lowered_arguments);
        self.emit(MirInstruction::Call {
            dest: None,
            callee: MirCallee::Function(callee),
            arguments: call_arguments,
            span: expression.span,
        });
        Ok(Some(dest))
    }

    fn emit_function_call(
        &mut self,
        expression: &HirExpr,
        callee: MirFunctionId,
        return_type: MirType,
        arguments: Vec<MirLocalId>,
    ) -> Result<Option<MirLocalId>, LowerError> {
        self.emit_callee_call(
            expression,
            MirCallee::Function(callee),
            return_type,
            arguments,
        )
    }

    fn emit_callee_call(
        &mut self,
        expression: &HirExpr,
        callee: MirCallee,
        return_type: MirType,
        arguments: Vec<MirLocalId>,
    ) -> Result<Option<MirLocalId>, LowerError> {
        if return_type == MirType::Void {
            self.emit(MirInstruction::Call {
                dest: None,
                callee,
                arguments,
                span: expression.span,
            });
            Ok(None)
        } else {
            let dest = self.declare_local(None, return_type);
            self.emit(MirInstruction::Call {
                dest: Some(dest),
                callee,
                arguments,
                span: expression.span,
            });
            Ok(Some(dest))
        }
    }

    /// Resolves the destructor methods to run when an allocation of
    /// `allocated` is destroyed: every class on the inheritance chain that
    /// declares its own `drop()`, most derived first (ADR 0020).
    fn destructor_chain(&self, allocated: TypeDefId) -> Result<Vec<MirFunctionId>, LowerError> {
        let mut destructors = Vec::new();
        for type_id in class_chain(self.unit, allocated) {
            let Some(method_id) = find_own_method(self.unit, type_id, "drop") else {
                continue;
            };
            let Some(function) = self.unit.function(method_id) else {
                continue;
            };
            if !function.is_destructor {
                continue;
            }
            let Some(callee) = self.context.function_map.get(&method_id).copied() else {
                let owner_name = self
                    .unit
                    .type_decl(type_id)
                    .map_or("<unknown>", |decl| decl.name.as_str());
                return Err(LowerError::new(
                    "TGL-E3001",
                    format!(
                        "destructor '{}' of class '{owner_name}' has no code generated",
                        function.name
                    ),
                    function.span,
                ));
            };
            destructors.push(callee);
        }
        Ok(destructors)
    }

    fn lower_statement(&mut self, statement: &HirStatement) -> Result<(), LowerError> {
        match statement {
            HirStatement::Block(block) => {
                self.push_scope();
                for nested in &block.statements {
                    if self.current.is_none() {
                        break;
                    }
                    self.lower_statement(nested)?;
                }
                self.exit_scope();
                Ok(())
            }
            HirStatement::Unsafe { block, .. } => {
                self.push_scope();
                for nested in &block.statements {
                    if self.current.is_none() {
                        break;
                    }
                    self.lower_statement(nested)?;
                }
                self.exit_scope();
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
                if let Some(ownership) = local.ownership {
                    self.owned_locals.insert(target, ownership);
                    let initializer = initializer.as_ref().ok_or_else(|| {
                        LowerError::new(
                            "TGL-E3003",
                            format!(
                                "internal MIR lowering error: '{}' binding '{}' has no initializer",
                                ownership.keyword(),
                                local.name
                            ),
                            local.span,
                        )
                    })?;
                    let value = match ownership {
                        OwnershipKind::Shared => match &initializer.kind {
                            HirExprKind::New {
                                type_def,
                                arguments,
                            } => self
                                .lower_new(initializer, *type_def, arguments, None, true)?
                                .ok_or_else(|| {
                                    LowerError::new(
                                        "TGL-E3003",
                                        "internal MIR lowering error: shared 'new' did not produce a value"
                                            .to_owned(),
                                        initializer.span,
                                    )
                                })?,
                            HirExprKind::Local(source) => {
                                let source_local = self.local_map.get(source).copied().ok_or_else(|| {
                                    LowerError::new(
                                        "TGL-E3003",
                                        "internal MIR lowering error: reference to undeclared shared local"
                                            .to_owned(),
                                        initializer.span,
                                    )
                                })?;
                                let dest = self.declare_local(None, MirType::Reference);
                                self.emit(MirInstruction::RetainShared {
                                    dest,
                                    source: source_local,
                                    span: initializer.span,
                                });
                                dest
                            }
                            _ => {
                                return Err(LowerError::new(
                                    "TGL-E3003",
                                    "internal MIR lowering error: unsupported shared initializer"
                                        .to_owned(),
                                    initializer.span,
                                ));
                            }
                        },
                        OwnershipKind::Weak => match &initializer.kind {
                            HirExprKind::Local(source) => {
                                let source_local = self.local_map.get(source).copied().ok_or_else(|| {
                                    LowerError::new(
                                        "TGL-E3003",
                                        "internal MIR lowering error: reference to undeclared shared local"
                                            .to_owned(),
                                        initializer.span,
                                    )
                                })?;
                                let dest = self.declare_local(None, MirType::Reference);
                                self.emit(MirInstruction::WeakDowngrade {
                                    dest,
                                    source: source_local,
                                    span: initializer.span,
                                });
                                dest
                            }
                            _ => {
                                return Err(LowerError::new(
                                    "TGL-E3003",
                                    "internal MIR lowering error: unsupported weak initializer"
                                        .to_owned(),
                                    initializer.span,
                                ));
                            }
                        },
                    };
                    let value_ty = self.value_type(initializer)?;
                    let value = self.convert(value, value_ty, ty, initializer.span)?;
                    self.emit(MirInstruction::Copy {
                        dest: target,
                        source: value,
                        span: *span,
                    });
                    let release = match ownership {
                        OwnershipKind::Shared => MirReleaseKind::Shared,
                        OwnershipKind::Weak => MirReleaseKind::Weak,
                    };
                    self.record_release(target, initializer.span, release);
                    self.emit_temp_releases();
                    return Ok(());
                }
                if let Some(initializer) = initializer {
                    let value = match local.storage {
                        Some(storage) => {
                            let HirExprKind::New {
                                type_def,
                                arguments,
                            } = &initializer.kind
                            else {
                                return Err(LowerError::new(
                                    "TGL-E3001",
                                    format!(
                                        "'{}' storage on local variable '{}' requires a 'new' initializer",
                                        storage.keyword(),
                                        local.name
                                    ),
                                    local.span,
                                ));
                            };
                            let requested = match storage {
                                StorageClass::Stack => MirObjectStorage::Stack,
                                StorageClass::Heap => MirObjectStorage::Heap,
                                StorageClass::Inline => MirObjectStorage::Inline,
                            };
                            let Some(value) = self.lower_new(
                                initializer,
                                *type_def,
                                arguments,
                                Some(requested),
                                false,
                            )?
                            else {
                                return Err(LowerError::new(
                                    "TGL-E3001",
                                    format!(
                                        "'{}' storage on local variable '{}' did not produce a value",
                                        storage.keyword(),
                                        local.name
                                    ),
                                    local.span,
                                ));
                            };
                            if storage == StorageClass::Heap {
                                let destructors = self.destructor_chain(*type_def)?;
                                self.record_drop(value, initializer.span, destructors, true);
                            } else {
                                let destructors = self.destructor_chain(*type_def)?;
                                self.record_drop(value, initializer.span, destructors, false);
                            }
                            let value_ty = self.value_type(initializer)?;
                            self.convert(value, value_ty, ty, initializer.span)?
                        }
                        None => match &initializer.kind {
                            HirExprKind::New {
                                type_def,
                                arguments,
                            } => {
                                let Some(value) =
                                    self.lower_new(initializer, *type_def, arguments, None, false)?
                                else {
                                    return Err(LowerError::new(
                                        "TGL-E3001",
                                        "internal MIR lowering error: 'new' did not produce a value"
                                            .to_owned(),
                                        local.span,
                                    ));
                                };
                                let destructors = self.destructor_chain(*type_def)?;
                                self.record_drop(value, initializer.span, destructors, false);
                                let value_ty = self.value_type(initializer)?;
                                self.convert(value, value_ty, ty, initializer.span)?
                            }
                            _ => {
                                let value = self.lower_value(initializer)?;
                                let value_ty = self.value_type(initializer)?;
                                self.convert(value, value_ty, ty, initializer.span)?
                            }
                        },
                    };
                    self.emit(MirInstruction::Copy {
                        dest: target,
                        source: value,
                        span: *span,
                    });
                    self.emit_temp_releases();
                }
                Ok(())
            }
            HirStatement::Expression { expression, .. } => {
                let _ = self.lower_expr(expression)?;
                self.emit_temp_releases();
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
                self.emit_temp_releases();
                self.emit_all_pending_drops();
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
                self.emit_temp_releases();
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
                self.push_scope();
                self.lower_statement(then_branch)?;
                self.exit_scope();
                let then_open = self.current.is_some();
                if then_open {
                    self.terminate(MirTerminator::Jump {
                        target: join_block,
                        span: *span,
                    });
                }

                self.current = Some(else_block);
                if let Some(else_branch) = else_branch {
                    self.push_scope();
                    self.lower_statement(else_branch)?;
                    self.exit_scope();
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
                self.emit_temp_releases();
                self.terminate(MirTerminator::Branch {
                    condition: condition_value,
                    then_block: body_block,
                    else_block: exit_block,
                    span: *span,
                });
                self.current = Some(body_block);
                let loop_scope_depth = self.active_scopes.len();
                self.loop_stack.push(LoopTargets {
                    break_block: exit_block,
                    continue_block: cond_block,
                    scope_depth: loop_scope_depth,
                });
                self.push_scope();
                self.lower_statement(body)?;
                self.exit_scope();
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
                let scope_depth = targets.scope_depth;
                self.emit_loop_exit_drops(scope_depth);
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
                let scope_depth = targets.scope_depth;
                self.emit_loop_exit_drops(scope_depth);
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

    /// Lowers an explicit `as` cast (ADR 0024, ADR 0029). Unlike [`Self::convert`], an
    /// explicit cast may narrow integers, convert between numeric types and
    /// floating-point types, and reinterpret raw pointers and
    /// pointer-width integers as each other.
    fn explicit_cast(
        &mut self,
        source: MirLocalId,
        from: MirType,
        to: MirType,
        span: SourceSpan,
    ) -> Result<MirLocalId, LowerError> {
        if from == to {
            return Ok(source);
        }
        let scalar = |ty: MirType| ty.is_integer() || ty.is_float() || ty == MirType::Pointer;
        let pointer_to_float = (from == MirType::Pointer && to.is_float())
            || (from.is_float() && to == MirType::Pointer);
        if !(scalar(from) && scalar(to)) || pointer_to_float {
            return Err(LowerError::new(
                "TGL-E3003",
                format!(
                    "internal MIR lowering error: unsupported explicit cast from '{from}' to '{to}'"
                ),
                span,
            ));
        }
        // Always materialise a local of the target type, even when source and
        // target have the same machine width (for example `ptr<int>` to
        // `usize`), because later instructions compare MIR local types.
        let dest = self.declare_local(None, to);
        self.emit(MirInstruction::Cast { dest, source, span });
        Ok(dest)
    }

    fn lower_cast(
        &mut self,
        expression: &HirExpr,
        operand: &HirExpr,
        target: &Type,
    ) -> Result<Option<MirLocalId>, LowerError> {
        let source = self.lower_value(operand)?;
        let source_ty = self.value_type(operand)?;
        let target_ty = map_type(self.unit, target).ok_or_else(|| {
            LowerError::new(
                "TGL-E3001",
                format!(
                    "cast target type '{}' is not supported by code generation yet",
                    target
                ),
                expression.span,
            )
        })?;
        let converted = self.explicit_cast(source, source_ty, target_ty, expression.span)?;
        Ok(Some(converted))
    }

    fn lower_pointer_arithmetic(
        &mut self,
        expression: &HirExpr,
        operator: BinaryOperator,
        left: PointerOperand<'_>,
        right: PointerOperand<'_>,
    ) -> Result<Option<MirLocalId>, LowerError> {
        let span = expression.span;
        let result_ty = self.value_type(expression)?;
        if result_ty == MirType::Pointer {
            let (pointer_expr, pointer, index, index_ty) = if left.ty == MirType::Pointer {
                (left.expression, left.value, right.value, right.ty)
            } else {
                (right.expression, right.value, left.value, left.ty)
            };
            let element_size = self.pointer_element_size(&pointer_expr.ty, span)?;
            let offset = self.scaled_pointer_offset(index, index_ty, element_size, span)?;
            let dest = self.declare_local(None, MirType::Pointer);
            self.emit(MirInstruction::Binary {
                dest,
                operator: if operator == BinaryOperator::Add {
                    MirBinaryOp::Add
                } else {
                    MirBinaryOp::Subtract
                },
                left: pointer,
                right: offset,
                span,
            });
            return Ok(Some(dest));
        }
        if operator != BinaryOperator::Subtract
            || left.ty != MirType::Pointer
            || right.ty != MirType::Pointer
        {
            return Err(LowerError::new(
                "TGL-E3003",
                "internal MIR lowering error: unsupported pointer arithmetic".to_owned(),
                span,
            ));
        }
        let element_size = self.pointer_element_size(&left.expression.ty, span)?;
        let raw = self.declare_local(None, MirType::Pointer);
        self.emit(MirInstruction::Binary {
            dest: raw,
            operator: MirBinaryOp::Subtract,
            left: left.value,
            right: right.value,
            span,
        });
        let mut distance = self.explicit_cast(raw, MirType::Pointer, MirType::Isize, span)?;
        if element_size != 1 {
            let divisor = self.declare_local(None, MirType::Isize);
            self.emit(MirInstruction::Const {
                dest: divisor,
                value: MirConst::Integer(element_size),
                span,
            });
            let quotient = self.declare_local(None, MirType::Isize);
            self.emit(MirInstruction::Binary {
                dest: quotient,
                operator: MirBinaryOp::Divide,
                left: distance,
                right: divisor,
                span,
            });
            distance = quotient;
        }
        Ok(Some(distance))
    }

    fn pointer_element_size(&self, pointer_ty: &Type, span: SourceSpan) -> Result<i64, LowerError> {
        let TypeKind::Pointer { target, .. } = &pointer_ty.kind else {
            return Err(LowerError::new(
                "TGL-E3003",
                "internal MIR lowering error: pointer arithmetic on a non-pointer type".to_owned(),
                span,
            ));
        };
        map_type(self.unit, target)
            .and_then(mir_type_size)
            .ok_or_else(|| {
                LowerError::new(
                    "TGL-E3001",
                    format!(
                        "pointer arithmetic on 'ptr<{target}>' is not supported by code generation yet"
                    ),
                    span,
                )
            })
    }

    /// Returns a raw-pointer local holding `index * element_size` bytes so the
    /// offset can be added to a pointer-typed local.
    fn scaled_pointer_offset(
        &mut self,
        index: MirLocalId,
        index_ty: MirType,
        element_size: i64,
        span: SourceSpan,
    ) -> Result<MirLocalId, LowerError> {
        let mut scaled = self.explicit_cast(index, index_ty, MirType::Usize, span)?;
        if element_size != 1 {
            let factor = self.declare_local(None, MirType::Usize);
            self.emit(MirInstruction::Const {
                dest: factor,
                value: MirConst::Integer(element_size),
                span,
            });
            let product = self.declare_local(None, MirType::Usize);
            self.emit(MirInstruction::Binary {
                dest: product,
                operator: MirBinaryOp::Multiply,
                left: scaled,
                right: factor,
                span,
            });
            scaled = product;
        }
        self.explicit_cast(scaled, MirType::Usize, MirType::Pointer, span)
    }

    fn lower_pointer_compound_assignment(
        &mut self,
        expression: &HirExpr,
        place: &AssignmentPlace,
        operator: AssignmentOperator,
        target: &HirExpr,
        value: &HirExpr,
    ) -> Result<Option<MirLocalId>, LowerError> {
        let span = expression.span;
        let element_size = self.pointer_element_size(&target.ty, span)?;
        let value_local = self.lower_value(value)?;
        let value_ty = self.value_type(value)?;
        let offset = self.scaled_pointer_offset(value_local, value_ty, element_size, span)?;
        let old = self.declare_local(None, MirType::Pointer);
        self.load_place(place, old, span);
        let result = self.declare_local(None, MirType::Pointer);
        let binary_operator = if operator == AssignmentOperator::AddAssign {
            MirBinaryOp::Add
        } else {
            MirBinaryOp::Subtract
        };
        self.emit(MirInstruction::Binary {
            dest: result,
            operator: binary_operator,
            left: old,
            right: offset,
            span,
        });
        self.store_place(place, result, span);
        Ok(Some(result))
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
            HirExprKind::This => {
                let Some(source) = self.this_local else {
                    return Err(LowerError::new(
                        "TGL-E3003",
                        "internal MIR lowering error: 'this' outside an instance method".to_owned(),
                        expression.span,
                    ));
                };
                Ok(Some(source))
            }
            HirExprKind::Super => Err(LowerError::new(
                "TGL-E3003",
                "internal MIR lowering error: 'super' is not a value".to_owned(),
                expression.span,
            )),
            HirExprKind::Field { receiver, field } => {
                self.lower_field_access(expression, receiver.as_deref(), *field)
            }
            HirExprKind::Call {
                target,
                receiver,
                arguments,
            } => self.lower_call(expression, *target, receiver.as_deref(), arguments),
            HirExprKind::New {
                type_def,
                arguments,
            } => self.lower_new(expression, *type_def, arguments, None, false),
            HirExprKind::SuperCall { .. } => Err(LowerError::new(
                "TGL-E3003",
                "internal MIR lowering error: 'super(...)' outside a constructor prologue"
                    .to_owned(),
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
            HirExprKind::Cast {
                expression: inner,
                ty,
            } => self.lower_cast(expression, inner, ty),
            HirExprKind::Move(inner) => self.lower_expr(inner),
            HirExprKind::WeakUpgrade { weak } => {
                let weak_local = self.lower_value(weak)?;
                let dest = self.declare_local(None, MirType::Reference);
                self.emit(MirInstruction::WeakUpgrade {
                    dest,
                    weak: weak_local,
                    span: expression.span,
                });
                self.temp_releases.push((dest, expression.span));
                Ok(Some(dest))
            }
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
        let function_id = match target {
            CallTarget::Builtin(builtin) => {
                if receiver.is_some() {
                    return Err(LowerError::new(
                        "TGL-E3003",
                        "internal MIR lowering error: builtin call with a receiver".to_owned(),
                        expression.span,
                    ));
                }
                return self.lower_builtin_call(expression, builtin, arguments);
            }
            CallTarget::Function(function_id) => function_id,
        };
        let unit = self.unit;
        let Some(function) = unit.function(function_id) else {
            return Err(LowerError::new(
                "TGL-E3003",
                "internal MIR lowering error: call to unknown function".to_owned(),
                expression.span,
            ));
        };
        if function.is_constructor {
            return Err(LowerError::new(
                "TGL-E3003",
                "internal MIR lowering error: direct constructor call".to_owned(),
                expression.span,
            ));
        }
        let return_type = map_type(unit, &function.return_type).ok_or_else(|| {
            LowerError::new(
                "TGL-E3001",
                format!(
                    "return type '{}' of function '{}' is not supported by code generation yet",
                    function.return_type, function.name
                ),
                expression.span,
            )
        })?;
        if function.is_static {
            let lowered_arguments = self.lower_call_arguments(function, arguments)?;
            if let Some(external) = self.context.external_map.get(&function_id).copied() {
                return self.emit_callee_call(
                    expression,
                    MirCallee::External(external),
                    return_type,
                    lowered_arguments,
                );
            }
            let Some(callee) = self.context.function_map.get(&function_id).copied() else {
                return Err(LowerError::new(
                    "TGL-E3001",
                    format!(
                        "function '{}' has no code generated (it has no body or an unsupported signature)",
                        function.name
                    ),
                    expression.span,
                ));
            };
            return self.emit_function_call(expression, callee, return_type, lowered_arguments);
        }
        let Some(receiver) = receiver else {
            return Err(LowerError::new(
                "TGL-E3003",
                "internal MIR lowering error: instance call without a receiver".to_owned(),
                expression.span,
            ));
        };
        let object = self.lower_receiver_object(receiver)?;
        self.emit(MirInstruction::CheckNonNull {
            value: object,
            span: expression.span,
        });
        let mut callee = self.context.function_map.get(&function_id).copied();
        if !matches!(receiver.kind, HirExprKind::Super) {
            if let Some(declared) = declared_type_id(&receiver.ty) {
                if method_requires_dispatch(unit, declared, function_id) {
                    callee = self
                        .context
                        .dispatchers
                        .get(&(declared, function.name.clone()))
                        .copied();
                }
            }
        }
        let Some(callee) = callee else {
            return Err(LowerError::new(
                "TGL-E3001",
                format!(
                    "method '{}' has no code generated (it has no body or an unsupported signature)",
                    function.name
                ),
                expression.span,
            ));
        };
        let mut lowered_arguments = Vec::with_capacity(arguments.len() + 1);
        lowered_arguments.push(object);
        lowered_arguments.extend(self.lower_call_arguments(function, arguments)?);
        self.emit_function_call(expression, callee, return_type, lowered_arguments)
    }

    fn lower_call_arguments(
        &mut self,
        function: &HirFunction,
        arguments: &[HirExpr],
    ) -> Result<Vec<MirLocalId>, LowerError> {
        if arguments.len() != function.parameters.len() {
            return Err(LowerError::new(
                "TGL-E3003",
                "internal MIR lowering error: argument count mismatch".to_owned(),
                function.span,
            ));
        }
        let unit = self.unit;
        let mut lowered_arguments = Vec::with_capacity(arguments.len());
        for (argument, parameter) in arguments.iter().zip(&function.parameters) {
            let value = self.lower_value(argument)?;
            let value_ty = self.value_type(argument)?;
            let parameter_ty = map_type(unit, &parameter.ty).ok_or_else(|| {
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
        Ok(lowered_arguments)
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

    fn lower_unary(
        &mut self,
        expression: &HirExpr,
        operator: UnaryOperator,
        operand: &HirExpr,
    ) -> Result<Option<MirLocalId>, LowerError> {
        match operator {
            UnaryOperator::AddressOf | UnaryOperator::AddressOfMut => {
                if let HirExprKind::Field { receiver, field } = &operand.kind {
                    return self.lower_field_address(expression, receiver.as_deref(), *field);
                }
                if let HirExprKind::Unary {
                    operator: UnaryOperator::Dereference,
                    operand: pointer,
                } = &operand.kind
                {
                    return self.lower_address_of_dereference(expression, pointer);
                }
                let HirExprKind::Local(local_id) = &operand.kind else {
                    return Err(LowerError::new(
                        "TGL-E3003",
                        "internal MIR lowering error: address-of operand is not a local".to_owned(),
                        expression.span,
                    ));
                };
                let Some(local) = self.local_map.get(local_id).copied() else {
                    return Err(LowerError::new(
                        "TGL-E3003",
                        "internal MIR lowering error: address of undeclared local".to_owned(),
                        expression.span,
                    ));
                };
                let result_ty = self.value_type(expression)?;
                if result_ty != MirType::Pointer {
                    return Err(LowerError::new(
                        "TGL-E3003",
                        "internal MIR lowering error: address-of result is not a pointer"
                            .to_owned(),
                        expression.span,
                    ));
                }
                let dest = self.declare_local(None, result_ty);
                self.emit(MirInstruction::AddressOfLocal {
                    dest,
                    local,
                    span: expression.span,
                });
                return Ok(Some(dest));
            }
            UnaryOperator::Dereference => {
                let pointer = self.lower_value(operand)?;
                let pointer_ty = self.value_type(operand)?;
                if pointer_ty != MirType::Pointer {
                    return Err(LowerError::new(
                        "TGL-E3003",
                        format!(
                            "internal MIR lowering error: dereference of non-pointer type '{pointer_ty}'"
                        ),
                        expression.span,
                    ));
                }
                let result_ty = self.value_type(expression)?;
                let dest = self.declare_local(None, result_ty);
                self.emit(MirInstruction::LoadIndirect {
                    dest,
                    pointer,
                    span: expression.span,
                });
                return Ok(Some(dest));
            }
            _ => {}
        }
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
            UnaryOperator::AddressOf | UnaryOperator::AddressOfMut | UnaryOperator::Dereference => {
                return Err(LowerError::new(
                    "TGL-E3003",
                    "internal MIR lowering error: pointer operation was not lowered".to_owned(),
                    expression.span,
                ));
            }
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
                if matches!(operator, BinaryOperator::Add | BinaryOperator::Subtract)
                    && (left_ty == MirType::Pointer || right_ty == MirType::Pointer)
                {
                    return self.lower_pointer_arithmetic(
                        expression,
                        operator,
                        PointerOperand {
                            expression: left,
                            value: left_value,
                            ty: left_ty,
                        },
                        PointerOperand {
                            expression: right,
                            value: right_value,
                            ty: right_ty,
                        },
                    );
                }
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

    fn resolve_assignment_place(
        &mut self,
        target: &HirExpr,
    ) -> Result<AssignmentPlace, LowerError> {
        match &target.kind {
            HirExprKind::Unary {
                operator: UnaryOperator::Dereference,
                operand,
            } => {
                let pointer = self.lower_value(operand)?;
                let pointer_ty = self.value_type(operand)?;
                if pointer_ty != MirType::Pointer {
                    return Err(LowerError::new(
                        "TGL-E3003",
                        format!(
                            "internal MIR lowering error: dereference of non-pointer type '{pointer_ty}'"
                        ),
                        target.span,
                    ));
                }
                let ty = self.value_type(target)?;
                Ok(AssignmentPlace::Indirect { pointer, ty })
            }
            HirExprKind::Local(local_id) => {
                let local = self.local_map.get(local_id).copied().ok_or_else(|| {
                    LowerError::new(
                        "TGL-E3003",
                        "internal MIR lowering error: assignment to undeclared local".to_owned(),
                        target.span,
                    )
                })?;
                let ty = self.locals[local.raw() as usize].ty;
                Ok(AssignmentPlace::Local { local, ty })
            }
            HirExprKind::Field { receiver, field } => {
                let unit = self.unit;
                let Some(field_decl) = unit.field(*field) else {
                    return Err(LowerError::new(
                        "TGL-E3003",
                        "internal MIR lowering error: assignment to unknown field".to_owned(),
                        target.span,
                    ));
                };
                let ty = map_type(unit, &field_decl.ty).ok_or_else(|| {
                    LowerError::new(
                        "TGL-E3001",
                        format!(
                            "field '{}' has type '{}', which is not supported by code generation yet",
                            field_decl.name, field_decl.ty
                        ),
                        field_decl.span,
                    )
                })?;
                if field_decl.is_static {
                    if let Some(receiver) = receiver {
                        if !matches!(receiver.kind, HirExprKind::Super) {
                            let _ = self.lower_value(receiver)?;
                        }
                    }
                    let Some(global) = self.context.static_fields.get(field).copied() else {
                        return Err(LowerError::new(
                            "TGL-E3003",
                            "internal MIR lowering error: static field has no global".to_owned(),
                            field_decl.span,
                        ));
                    };
                    return Ok(AssignmentPlace::Global { global, ty });
                }
                let Some(receiver) = receiver else {
                    return Err(LowerError::new(
                        "TGL-E3003",
                        "internal MIR lowering error: instance field assignment without a receiver"
                            .to_owned(),
                        target.span,
                    ));
                };
                let object = self.lower_receiver_object(receiver)?;
                self.emit(MirInstruction::CheckNonNull {
                    value: object,
                    span: target.span,
                });
                let offset = self
                    .context
                    .field_offsets
                    .get(field)
                    .copied()
                    .ok_or_else(|| {
                        LowerError::new(
                            "TGL-E3003",
                            "internal MIR lowering error: field has no layout offset".to_owned(),
                            field_decl.span,
                        )
                    })?;
                Ok(AssignmentPlace::Field { object, offset, ty })
            }
            _ => Err(LowerError::new(
                "TGL-E3003",
                "internal MIR lowering error: invalid assignment target".to_owned(),
                target.span,
            )),
        }
    }

    fn lower_shared_assignment(
        &mut self,
        expression: &HirExpr,
        target: MirLocalId,
        target_ty: MirType,
        value: &HirExpr,
    ) -> Result<Option<MirLocalId>, LowerError> {
        let new_value = match &value.kind {
            HirExprKind::New {
                type_def,
                arguments,
            } => self
                .lower_new(value, *type_def, arguments, None, true)?
                .ok_or_else(|| {
                    LowerError::new(
                        "TGL-E3003",
                        "internal MIR lowering error: shared 'new' did not produce a value"
                            .to_owned(),
                        value.span,
                    )
                })?,
            HirExprKind::Local(source) => {
                let source_local = self.local_map.get(source).copied().ok_or_else(|| {
                    LowerError::new(
                        "TGL-E3003",
                        "internal MIR lowering error: reference to undeclared shared local"
                            .to_owned(),
                        value.span,
                    )
                })?;
                let dest = self.declare_local(None, MirType::Reference);
                self.emit(MirInstruction::RetainShared {
                    dest,
                    source: source_local,
                    span: value.span,
                });
                dest
            }
            _ => {
                return Err(LowerError::new(
                    "TGL-E3003",
                    "internal MIR lowering error: unsupported shared assignment".to_owned(),
                    value.span,
                ));
            }
        };
        let value_ty = self.value_type(value)?;
        let new_value = self.convert(new_value, value_ty, target_ty, value.span)?;
        self.emit(MirInstruction::ReleaseObject {
            object: target,
            kind: MirReleaseKind::Shared,
            span: expression.span,
        });
        self.emit(MirInstruction::Copy {
            dest: target,
            source: new_value,
            span: expression.span,
        });
        Ok(Some(new_value))
    }

    fn load_place(&mut self, place: &AssignmentPlace, dest: MirLocalId, span: SourceSpan) {
        match place {
            AssignmentPlace::Local { local, .. } => {
                self.emit(MirInstruction::Copy {
                    dest,
                    source: *local,
                    span,
                });
            }
            AssignmentPlace::Global { global, .. } => {
                self.emit(MirInstruction::LoadGlobal {
                    dest,
                    global: *global,
                    span,
                });
            }
            AssignmentPlace::Field { object, offset, .. } => {
                self.emit(MirInstruction::LoadField {
                    dest,
                    object: *object,
                    offset: *offset,
                    span,
                });
            }
            AssignmentPlace::Indirect { pointer, .. } => {
                self.emit(MirInstruction::LoadIndirect {
                    dest,
                    pointer: *pointer,
                    span,
                });
            }
        }
    }

    fn store_place(&mut self, place: &AssignmentPlace, source: MirLocalId, span: SourceSpan) {
        match place {
            AssignmentPlace::Local { local, .. } => {
                self.emit(MirInstruction::Copy {
                    dest: *local,
                    source,
                    span,
                });
            }
            AssignmentPlace::Global { global, .. } => {
                self.emit(MirInstruction::StoreGlobal {
                    global: *global,
                    value: source,
                    span,
                });
            }
            AssignmentPlace::Field { object, offset, .. } => {
                self.emit(MirInstruction::StoreField {
                    object: *object,
                    offset: *offset,
                    value: source,
                    span,
                });
            }
            AssignmentPlace::Indirect { pointer, .. } => {
                self.emit(MirInstruction::StoreIndirect {
                    pointer: *pointer,
                    value: source,
                    span,
                });
            }
        }
    }

    fn lower_assignment(
        &mut self,
        expression: &HirExpr,
        target: &HirExpr,
        operator: AssignmentOperator,
        value: &HirExpr,
    ) -> Result<Option<MirLocalId>, LowerError> {
        let place = self.resolve_assignment_place(target)?;
        let target_ty = place.ty();
        if operator == AssignmentOperator::Assign {
            if let AssignmentPlace::Local { local, .. } = &place {
                if self.owned_locals.get(local).copied() == Some(OwnershipKind::Shared) {
                    return self.lower_shared_assignment(expression, *local, target_ty, value);
                }
            }
        }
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
                self.store_place(&place, result, expression.span);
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
                if target_ty == MirType::Pointer {
                    if !matches!(
                        operator,
                        AssignmentOperator::AddAssign | AssignmentOperator::SubtractAssign
                    ) {
                        return Err(LowerError::new(
                            "TGL-E3003",
                            "internal MIR lowering error: unsupported pointer compound assignment"
                                .to_owned(),
                            expression.span,
                        ));
                    }
                    return self.lower_pointer_compound_assignment(
                        expression, &place, operator, target, value,
                    );
                }
                let old = self.declare_local(None, target_ty);
                self.load_place(&place, old, expression.span);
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
                self.store_place(&place, result, expression.span);
                Ok(Some(result))
            }
        }
    }
}

enum AssignmentPlace {
    Local {
        local: MirLocalId,
        ty: MirType,
    },
    Global {
        global: MirGlobalId,
        ty: MirType,
    },
    Field {
        object: MirLocalId,
        offset: u64,
        ty: MirType,
    },
    Indirect {
        pointer: MirLocalId,
        ty: MirType,
    },
}

impl AssignmentPlace {
    fn ty(&self) -> MirType {
        match self {
            Self::Local { ty, .. }
            | Self::Global { ty, .. }
            | Self::Field { ty, .. }
            | Self::Indirect { ty, .. } => *ty,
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
