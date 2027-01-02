//! Typed high-level intermediate representation for Tegal.
//!
//! HIR is produced from the AST by `tegal-typeck` after name resolution and
//! type checking. It keeps source spans and uses typed IDs for declarations
//! and local bindings so later phases never need to work with stringly typed
//! references. HIR is backend-independent and contains no Cranelift or LLVM
//! types.

use std::fmt;

use tegal_ast::{
    AssignmentOperator, BinaryOperator, Literal, OwnershipKind, PrimitiveType, StorageClass,
    TypeDeclKind, UnaryOperator,
};
use tegal_source::{FileId, SourceSpan};

pub mod dump;
pub mod identity;

/// Identifies a source module (one source file) within one [`HirUnit`].
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct ModuleId(u32);

impl ModuleId {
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

/// Identifies a class, interface, struct, or enum declaration within one [`HirUnit`].
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct TypeDefId(u32);

impl TypeDefId {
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

/// Identifies a field within one [`HirUnit`].
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct FieldId(u32);

impl FieldId {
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

/// Identifies a function, method, or constructor within one [`HirUnit`].
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct FunctionId(u32);

impl FunctionId {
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

/// Identifies a local variable or parameter within one [`HirUnit`].
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct LocalId(u32);

impl LocalId {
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

/// Access level of a field, method, or constructor.
///
/// Top-level types use `HirType::is_public` instead. Member visibility is
/// enforced by `tegal-typeck` (see `docs/adr/0008-member-visibility.md`).
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum MemberVisibility {
    /// No access modifier: accessible only within the declaring source module.
    Module,
    /// `private`: accessible only within the declaring type.
    Private,
    /// `protected`: accessible within the declaring module and within subclasses
    /// in any module.
    Protected,
    /// `public`: accessible wherever the declaring type is accessible.
    Public,
}

impl MemberVisibility {
    /// Returns the source modifier keyword, or `None` for the default
    /// module-level visibility.
    #[must_use]
    pub const fn keyword(self) -> Option<&'static str> {
        match self {
            Self::Module => None,
            Self::Private => Some("private"),
            Self::Protected => Some("protected"),
            Self::Public => Some("public"),
        }
    }
}

/// The base type of a Tegal type.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TypeKind {
    /// A primitive keyword type.
    Primitive(PrimitiveType),
    /// A named class, interface, or built-in standard type such as `String`.
    ///
    /// `definition` is `Some` when the name resolved to a declaration in the
    /// same compilation unit, and `None` for built-ins or unresolved names
    /// kept for error recovery.
    Named {
        /// The declaration this type resolved to, if any.
        definition: Option<TypeDefId>,
        /// The source spelling of the name.
        name: String,
        /// Generic type arguments.
        arguments: Vec<Type>,
    },
    /// A raw pointer type such as `ptr<int>` or `ptr<const User>`.
    Pointer {
        /// Whether the pointee is `const` and cannot be written through.
        is_const: bool,
        /// The pointed-to type.
        target: Box<Type>,
    },
    /// The type of the `null` literal.
    Null,
    /// A placeholder type produced after a type error.
    Error,
}

/// A fully resolved Tegal type.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Type {
    /// The underlying primitives or named type.
    pub kind: TypeKind,
    /// Whether the type was written with `?`.
    pub nullable: bool,
    /// Number of array dimensions.
    pub array_dimensions: u32,
}

impl Type {
    /// Creates a primitive type.
    #[must_use]
    pub const fn primitive(primitive: PrimitiveType) -> Self {
        Self {
            kind: TypeKind::Primitive(primitive),
            nullable: false,
            array_dimensions: 0,
        }
    }

    /// Creates a non-nullable external or built-in named type.
    #[must_use]
    pub fn external(name: impl Into<String>) -> Self {
        Self {
            kind: TypeKind::Named {
                definition: None,
                name: name.into(),
                arguments: Vec::new(),
            },
            nullable: false,
            array_dimensions: 0,
        }
    }

    /// Creates a named type referring to a declaration in the same unit.
    #[must_use]
    pub fn declared(definition: TypeDefId, name: impl Into<String>) -> Self {
        Self {
            kind: TypeKind::Named {
                definition: Some(definition),
                name: name.into(),
                arguments: Vec::new(),
            },
            nullable: false,
            array_dimensions: 0,
        }
    }

    /// Creates a raw pointer type.
    #[must_use]
    pub fn pointer(target: Type, is_const: bool) -> Self {
        Self {
            kind: TypeKind::Pointer {
                is_const,
                target: Box::new(target),
            },
            nullable: false,
            array_dimensions: 0,
        }
    }

    /// Returns whether this is a raw pointer type.
    #[must_use]
    pub fn is_pointer(&self) -> bool {
        matches!(self.kind, TypeKind::Pointer { .. })
    }

    /// Creates the error-recovery type.
    #[must_use]
    pub const fn error() -> Self {
        Self {
            kind: TypeKind::Error,
            nullable: false,
            array_dimensions: 0,
        }
    }

    /// Creates the type of the `null` literal.
    #[must_use]
    pub const fn null() -> Self {
        Self {
            kind: TypeKind::Null,
            nullable: false,
            array_dimensions: 0,
        }
    }

    /// Returns whether this is the error-recovery type.
    #[must_use]
    pub fn is_error(&self) -> bool {
        matches!(self.kind, TypeKind::Error)
    }

    /// Returns whether this is a primitive type.
    #[must_use]
    pub fn is_primitive(&self) -> bool {
        matches!(self.kind, TypeKind::Primitive(_))
    }

    /// Returns the primitive keyword when this is a primitive type.
    #[must_use]
    pub fn primitive_type(&self) -> Option<PrimitiveType> {
        match self.kind {
            TypeKind::Primitive(primitive) => Some(primitive),
            _ => None,
        }
    }

    /// Returns the declaration ID when this is a type declared in this unit.
    #[must_use]
    pub fn definition(&self) -> Option<TypeDefId> {
        match &self.kind {
            TypeKind::Named { definition, .. } => *definition,
            _ => None,
        }
    }

    /// Returns the type name for diagnostics.
    #[must_use]
    pub fn name(&self) -> Option<&str> {
        match &self.kind {
            TypeKind::Named { name, .. } => Some(name),
            _ => None,
        }
    }

    /// Returns the same type with the `?` marker applied.
    #[must_use]
    pub fn with_nullable(mut self, nullable: bool) -> Self {
        self.nullable = nullable;
        self
    }
}

impl fmt::Display for Type {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            TypeKind::Primitive(primitive) => formatter.write_str(primitive.keyword())?,
            TypeKind::Named {
                name, arguments, ..
            } => {
                formatter.write_str(name)?;
                if !arguments.is_empty() {
                    formatter.write_str("<")?;
                    for (index, argument) in arguments.iter().enumerate() {
                        if index > 0 {
                            formatter.write_str(", ")?;
                        }
                        write!(formatter, "{argument}")?;
                    }
                    formatter.write_str(">")?;
                }
            }
            TypeKind::Pointer { is_const, target } => {
                formatter.write_str("ptr<")?;
                if *is_const {
                    formatter.write_str("const ")?;
                }
                write!(formatter, "{target}")?;
                formatter.write_str(">")?;
            }
            TypeKind::Null => formatter.write_str("null")?,
            TypeKind::Error => formatter.write_str("{error}")?,
        }
        if self.nullable {
            formatter.write_str("?")?;
        }
        for _ in 0..self.array_dimensions {
            formatter.write_str("[]")?;
        }
        Ok(())
    }
}

/// A lowered program: one or more source modules checked together.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HirUnit {
    /// Source modules in source order.
    pub modules: Vec<HirModule>,
    /// Top-level type declarations in source order, across all modules.
    pub types: Vec<HirType>,
    /// All functions, methods, and constructors in source order, across all modules.
    pub functions: Vec<HirFunction>,
}

/// A source module: one source file and its package and import metadata.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HirModule {
    /// The module ID.
    pub id: ModuleId,
    /// The source file this module was lowered from.
    pub file: FileId,
    /// The declared package name, if any.
    pub package: Option<String>,
    /// Imported names in source order.
    pub imports: Vec<String>,
}

impl HirUnit {
    /// Looks up a module by ID.
    #[must_use]
    pub fn module(&self, id: ModuleId) -> Option<&HirModule> {
        self.modules.get(id.raw() as usize)
    }

    /// Looks up a function by ID.
    #[must_use]
    pub fn function(&self, id: FunctionId) -> Option<&HirFunction> {
        self.functions.get(id.raw() as usize)
    }

    /// Looks up a type declaration by ID.
    #[must_use]
    pub fn type_decl(&self, id: TypeDefId) -> Option<&HirType> {
        self.types.get(id.raw() as usize)
    }

    /// Looks up a field by ID.
    #[must_use]
    pub fn field(&self, id: FieldId) -> Option<&HirField> {
        self.types
            .iter()
            .flat_map(|type_decl| type_decl.fields.iter())
            .find(|field| field.id == id)
    }
}

/// A lowered enum constant.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HirEnumVariant {
    /// The constant name.
    pub name: String,
    /// The declaration source span.
    pub span: SourceSpan,
}

/// A lowered class, interface, struct, or enum declaration.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HirType {
    /// The declaration ID.
    pub id: TypeDefId,
    /// The module that declares this type.
    pub module: ModuleId,
    /// The declared name.
    pub name: String,
    /// Whether this is a class, interface, struct, or enum.
    pub kind: TypeDeclKind,
    /// Whether `abstract` was written on the declaration.
    pub is_abstract: bool,
    /// Whether `final` was written on the declaration.
    pub is_final: bool,
    /// Whether `public` was written on the declaration.
    pub is_public: bool,
    /// Declared type parameter names.
    pub type_parameters: Vec<String>,
    /// Resolved `extends` types.
    pub extends: Vec<Type>,
    /// Resolved `implements` types.
    pub implements: Vec<Type>,
    /// Declared fields in source order.
    pub fields: Vec<HirField>,
    /// Constructors and methods in source order.
    pub functions: Vec<FunctionId>,
    /// Enum constants in source order; empty for non-enum declarations.
    pub variants: Vec<HirEnumVariant>,
    /// The declaration source span.
    pub span: SourceSpan,
}

/// A lowered field declaration.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HirField {
    /// The field ID.
    pub id: FieldId,
    /// The owning type.
    pub owner: TypeDefId,
    /// The field name.
    pub name: String,
    /// The resolved field type.
    pub ty: Type,
    /// The declared access level.
    pub visibility: MemberVisibility,
    /// Whether the field is `static`.
    pub is_static: bool,
    /// Whether the field is `final`.
    pub is_final: bool,
    /// The external C symbol for an `@Extern("symbol")` static field (ADR 0031);
    /// `None` for every ordinary Tegal field.
    pub extern_symbol: Option<String>,
    /// The lowered optional initializer.
    pub initializer: Option<HirExpr>,
    /// The field source span.
    pub span: SourceSpan,
}

/// Whether a `borrow` binding is shared or exclusive.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum BorrowKind {
    /// A shared, read-only borrow written `borrow Type view = owner;`.
    Shared,
    /// An exclusive, mutable borrow written `borrow mut Type edit = owner;`.
    Exclusive,
}

impl BorrowKind {
    /// Returns the source keyword pair for this borrow kind.
    #[must_use]
    pub const fn keyword(self) -> &'static str {
        match self {
            Self::Shared => "borrow",
            Self::Exclusive => "borrow mut",
        }
    }
}

/// A lowered function, method, or constructor.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HirFunction {
    /// The function ID.
    pub id: FunctionId,
    /// The owning type.
    pub owner: TypeDefId,
    /// The declared name.
    pub name: String,
    /// Whether this function is a constructor.
    pub is_constructor: bool,
    /// The declared access level.
    pub visibility: MemberVisibility,
    /// Whether the function is `static`.
    pub is_static: bool,
    /// Whether the function is abstract or an interface method without a body.
    pub is_abstract: bool,
    /// Whether the method carries a verified `@NoHeap` contract.
    pub is_no_heap: bool,
    /// Whether the method is marked `@Unsafe` and requires callers to prove
    /// its contract inside an `unsafe` block.
    pub is_unsafe: bool,
    /// The external C symbol for an `@Extern("symbol")` declaration; `None`
    /// for every ordinary Tegal method.
    pub extern_symbol: Option<String>,
    /// Whether this method is the class destructor `void drop()` (ADR 0020).
    pub is_destructor: bool,
    /// Parameter declarations in source order.
    pub parameters: Vec<HirParameter>,
    /// The return type; constructors use `void`.
    pub return_type: Type,
    /// The lowered body, when present.
    pub body: Option<HirBlock>,
    /// The declaration source span.
    pub span: SourceSpan,
}

/// A lowered function parameter.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HirParameter {
    /// The local binding ID.
    pub local: LocalId,
    /// The parameter name.
    pub name: String,
    /// The resolved parameter type.
    pub ty: Type,
    /// The parameter source span.
    pub span: SourceSpan,
}

/// A lowered block statement.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HirBlock {
    /// Statements in source order.
    pub statements: Vec<HirStatement>,
    /// The block source span.
    pub span: SourceSpan,
}

/// A lowered local variable declaration.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HirLocal {
    /// The local binding ID.
    pub id: LocalId,
    /// The declared name.
    pub name: String,
    /// The resolved local type.
    pub ty: Type,
    /// Whether the binding is `final`.
    pub is_final: bool,
    /// The optional explicit storage class (`stack`, `heap`, or `inline`).
    pub storage: Option<StorageClass>,
    /// The optional explicit `shared` or `weak` ownership modifier.
    pub ownership: Option<OwnershipKind>,
    /// Whether this local is a `borrow` binding and which kind it is.
    pub borrow: Option<BorrowKind>,
    /// The declaration source span.
    pub span: SourceSpan,
}

/// A lowered statement.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum HirStatement {
    /// A nested block.
    Block(HirBlock),
    /// A local variable declaration.
    Local {
        /// The declared local binding.
        local: HirLocal,
        /// The optional lowered initializer.
        initializer: Option<HirExpr>,
        /// The full statement span.
        span: SourceSpan,
    },
    /// An expression statement.
    Expression {
        /// The lowered expression.
        expression: HirExpr,
        /// The full statement span.
        span: SourceSpan,
    },
    /// A return statement.
    Return {
        /// The optional returned value.
        value: Option<HirExpr>,
        /// The full statement span.
        span: SourceSpan,
    },
    /// An `if` statement.
    If {
        /// The boolean condition.
        condition: HirExpr,
        /// The branch taken when true.
        then_branch: Box<HirStatement>,
        /// The optional branch taken when false.
        else_branch: Option<Box<HirStatement>>,
        /// The full statement span.
        span: SourceSpan,
    },
    /// A `while` statement.
    While {
        /// The boolean condition.
        condition: HirExpr,
        /// The loop body.
        body: Box<HirStatement>,
        /// The full statement span.
        span: SourceSpan,
    },
    /// An `unsafe { ... }` block marking a caller-proven boundary.
    Unsafe {
        /// The statements inside the unsafe block.
        block: HirBlock,
        /// The full statement span.
        span: SourceSpan,
    },
    /// A `break` statement.
    Break {
        /// The full statement span.
        span: SourceSpan,
    },
    /// A `continue` statement.
    Continue {
        /// The full statement span.
        span: SourceSpan,
    },
    /// An empty statement.
    Empty {
        /// The full statement span.
        span: SourceSpan,
    },
}

impl HirStatement {
    /// Returns the source span of the statement.
    #[must_use]
    pub const fn span(&self) -> SourceSpan {
        match self {
            Self::Block(block) => block.span,
            Self::Local { span, .. }
            | Self::Expression { span, .. }
            | Self::Return { span, .. }
            | Self::If { span, .. }
            | Self::While { span, .. }
            | Self::Unsafe { span, .. }
            | Self::Break { span }
            | Self::Continue { span }
            | Self::Empty { span } => *span,
        }
    }
}

/// A lowered expression with its type and source span.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HirExpr {
    /// The resolved expression type.
    pub ty: Type,
    /// The expression structure.
    pub kind: HirExprKind,
    /// The expression source span.
    pub span: SourceSpan,
}

impl HirExpr {
    /// Creates an error-recovery expression.
    #[must_use]
    pub const fn error(span: SourceSpan) -> Self {
        Self {
            ty: Type::error(),
            kind: HirExprKind::Error,
            span,
        }
    }
}

/// The target of a lowered call.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum CallTarget {
    /// A declared function, method, or constructor in this unit.
    Function(FunctionId),
    /// A built-in standard-library operation.
    Builtin(BuiltinFunction),
}

/// A built-in standard-library function known to the initial type checker.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum BuiltinFunction {
    /// `System.out.print(value)`
    Print,
    /// `System.out.println([value])`
    Println,
}

impl BuiltinFunction {
    /// Returns the source-level method name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Print => "print",
            Self::Println => "println",
        }
    }
}

/// The structure of a lowered expression.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum HirExprKind {
    /// A literal value.
    Literal(Literal),
    /// A reference to a local variable or parameter.
    Local(LocalId),
    /// The `this` value.
    This,
    /// Marker for the `super` receiver of a member access or method call.
    ///
    /// `super` is not a standalone value: it only appears as the receiver of
    /// [`HirExprKind::Field`] or [`HirExprKind::Call`] nodes produced by type
    /// checking.
    Super,
    /// A field access.
    Field {
        /// The receiver expression, or `None` for static access through a type name.
        receiver: Option<Box<HirExpr>>,
        /// The resolved field.
        field: FieldId,
    },
    /// A function or method call.
    Call {
        /// The resolved target.
        target: CallTarget,
        /// The receiver expression for method calls written with a receiver.
        receiver: Option<Box<HirExpr>>,
        /// Argument expressions in source order.
        arguments: Vec<HirExpr>,
    },
    /// A constructor invocation.
    New {
        /// The constructed type.
        type_def: TypeDefId,
        /// Argument expressions in source order.
        arguments: Vec<HirExpr>,
    },
    /// A `super(...)` constructor invocation.
    ///
    /// Only appears as the first expression statement of a constructor body.
    /// `constructor` is `None` when the superclass relies on its synthesized
    /// no-argument constructor.
    SuperCall {
        /// The superclass whose constructor is invoked.
        type_def: TypeDefId,
        /// The explicit superclass constructor, when declared.
        constructor: Option<FunctionId>,
        /// Argument expressions in source order.
        arguments: Vec<HirExpr>,
    },
    /// A reference to an enum constant such as `Color.RED`.
    EnumConstant {
        /// The enum that declares the constant.
        type_def: TypeDefId,
        /// The constant name.
        variant: String,
    },
    /// A prefix unary operation.
    Unary {
        /// The unary operator.
        operator: UnaryOperator,
        /// The operand expression.
        operand: Box<HirExpr>,
    },
    /// A binary operation.
    Binary {
        /// The left operand.
        left: Box<HirExpr>,
        /// The binary operator.
        operator: BinaryOperator,
        /// The right operand.
        right: Box<HirExpr>,
    },
    /// An assignment operation.
    Assignment {
        /// The assignment target.
        target: Box<HirExpr>,
        /// The assignment operator.
        operator: AssignmentOperator,
        /// The assigned value.
        value: Box<HirExpr>,
    },
    /// An explicit cast expression such as `address as usize`.
    Cast {
        /// The value being cast.
        expression: Box<HirExpr>,
        /// The target type after `as`.
        ty: Type,
    },
    /// An explicit `move` expression.
    Move(Box<HirExpr>),
    /// A `weak` reference upgrade producing a nullable strong reference.
    WeakUpgrade {
        /// The weak binding being upgraded.
        weak: Box<HirExpr>,
    },
    /// A placeholder expression produced after an error.
    Error,
}
