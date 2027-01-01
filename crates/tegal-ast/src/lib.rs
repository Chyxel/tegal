//! Abstract syntax tree for the initial Tegal grammar subset.
//!
//! Every node either stores a [`SourceSpan`] directly or can report one
//! through its `span()` method. The tree is deliberately backend- and
//! type-checker-independent; later phases add semantic information in HIR
//! rather than mutating AST nodes.

use tegal_source::SourceSpan;

pub mod dump;

/// A parsed Tegal source file.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CompilationUnit {
    /// The package declaration, when present.
    pub package: Option<PackageDecl>,
    /// Import declarations in source order.
    pub imports: Vec<ImportDecl>,
    /// Top-level type declarations in source order.
    pub declarations: Vec<TypeDecl>,
    /// The span from the first token to the end of the file.
    pub span: SourceSpan,
}

/// An identifier with its source span.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Ident {
    /// The identifier spelling.
    pub name: String,
    /// The identifier source span.
    pub span: SourceSpan,
}

/// A dot-separated name such as `com.example.User`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct QualifiedName {
    /// Name segments in source order.
    pub segments: Vec<Ident>,
    /// The span covering all segments.
    pub span: SourceSpan,
}

/// A `package` declaration.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PackageDecl {
    /// The declared package name.
    pub name: QualifiedName,
    /// The span of the declaration.
    pub span: SourceSpan,
}

/// An `import` declaration.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ImportDecl {
    /// The imported name.
    pub name: QualifiedName,
    /// The span of the declaration.
    pub span: SourceSpan,
}

/// A declaration or member modifier.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Modifier {
    /// `public`
    Public,
    /// `private`
    Private,
    /// `protected`
    Protected,
    /// `static`
    Static,
    /// `final`
    Final,
    /// `abstract`
    Abstract,
}

impl Modifier {
    /// Returns the source keyword for this modifier.
    #[must_use]
    pub const fn keyword(self) -> &'static str {
        match self {
            Self::Public => "public",
            Self::Private => "private",
            Self::Protected => "protected",
            Self::Static => "static",
            Self::Final => "final",
            Self::Abstract => "abstract",
        }
    }
}

/// An explicit storage class for a local variable initialized by `new`.
///
/// See `docs/LANGUAGE_SPEC.md` §9 and
/// `docs/adr/0015-explicit-storage-modifiers.md`.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum StorageClass {
    /// `stack`: frame-bound storage; the reference cannot escape the frame.
    Stack,
    /// `heap`: dynamic storage; escape analysis must not move it to a frame slot.
    Heap,
    /// `inline`: storage embedded in the declaring frame with no separate
    /// heap object allocation; the reference cannot escape the frame.
    Inline,
}

impl StorageClass {
    /// Returns the source keyword for this storage class.
    #[must_use]
    pub const fn keyword(self) -> &'static str {
        match self {
            Self::Stack => "stack",
            Self::Heap => "heap",
            Self::Inline => "inline",
        }
    }
}

/// Explicit shared or weak ownership for a local reference binding.
///
/// See `docs/LANGUAGE_SPEC.md` §11 and
/// `docs/adr/0021-explicit-shared-weak-ownership.md`.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum OwnershipKind {
    /// `shared`: a strong reference to a reference-counted object.
    Shared,
    /// `weak`: a non-owning reference that does not keep the object alive.
    Weak,
}

impl OwnershipKind {
    /// Returns the source keyword for this ownership kind.
    #[must_use]
    pub const fn keyword(self) -> &'static str {
        match self {
            Self::Shared => "shared",
            Self::Weak => "weak",
        }
    }
}

/// An annotation such as `@Override`, `@NoHeap`, or `@Extern("symbol")`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Annotation {
    /// The annotation name without the leading `@`.
    pub name: QualifiedName,
    /// The optional single string-literal argument, such as the symbol in
    /// `@Extern("tegal_add")`.
    pub value: Option<String>,
    /// The span including the leading `@`.
    pub span: SourceSpan,
}

/// Whether a type declaration is a class, interface, struct, or enum.
///
/// `struct` and `enum` are value-type declarations added in the Phase 2 grammar
/// slice; see `docs/adr/0009-struct-and-enum-value-types.md`.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum TypeDeclKind {
    /// A `class` declaration.
    Class,
    /// An `interface` declaration.
    Interface,
    /// A `struct` declaration: a value type with instance fields only.
    Struct,
    /// An `enum` declaration: a value type with named constants.
    Enum,
}

impl TypeDeclKind {
    /// Returns the declaration keyword.
    #[must_use]
    pub const fn keyword(self) -> &'static str {
        match self {
            Self::Class => "class",
            Self::Interface => "interface",
            Self::Struct => "struct",
            Self::Enum => "enum",
        }
    }
}

/// A type parameter such as `T` in `class Box<T>`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TypeParameter {
    /// The parameter name.
    pub name: Ident,
    /// The span of the parameter.
    pub span: SourceSpan,
}

/// An enum constant such as `RED` in `enum Color { RED, GREEN }`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EnumVariant {
    /// The constant name.
    pub name: Ident,
    /// The span covering the name.
    pub span: SourceSpan,
}

/// A `class`, `interface`, `struct`, or `enum` declaration.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TypeDecl {
    /// Annotations attached to the declaration.
    pub annotations: Vec<Annotation>,
    /// Modifiers in source order.
    pub modifiers: Vec<Modifier>,
    /// Whether this is a class, interface, struct, or enum.
    pub kind: TypeDeclKind,
    /// The declared type name.
    pub name: Ident,
    /// Type parameters in source order.
    pub type_parameters: Vec<TypeParameter>,
    /// Types named after `extends`.
    pub extends: Vec<TypeRef>,
    /// Types named after `implements`.
    pub implements: Vec<TypeRef>,
    /// Fields, constructors, and methods in source order.
    pub members: Vec<Member>,
    /// Enum constants in source order; empty for non-enum declarations.
    pub variants: Vec<EnumVariant>,
    /// The span from the first annotation or modifier to the closing brace.
    pub span: SourceSpan,
}

/// A member of a class, interface, or struct.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Member {
    /// A field declaration.
    Field(FieldDecl),
    /// A constructor declaration.
    Constructor(ConstructorDecl),
    /// A method declaration.
    Method(MethodDecl),
}

impl Member {
    /// Returns the member source span.
    #[must_use]
    pub const fn span(&self) -> SourceSpan {
        match self {
            Self::Field(field) => field.span,
            Self::Constructor(constructor) => constructor.span,
            Self::Method(method) => method.span,
        }
    }
}

/// A field declaration.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FieldDecl {
    /// Annotations attached to the field.
    pub annotations: Vec<Annotation>,
    /// Modifiers in source order.
    pub modifiers: Vec<Modifier>,
    /// The declared field type.
    pub ty: TypeRef,
    /// The field name.
    pub name: Ident,
    /// The optional initializer expression.
    pub initializer: Option<Expression>,
    /// The span of the declaration including its semicolon.
    pub span: SourceSpan,
}

/// A constructor declaration.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ConstructorDecl {
    /// Annotations attached to the constructor.
    pub annotations: Vec<Annotation>,
    /// Modifiers in source order.
    pub modifiers: Vec<Modifier>,
    /// The constructor name, matching the enclosing type.
    pub name: Ident,
    /// Constructor parameters in source order.
    pub parameters: Vec<Parameter>,
    /// The optional constructor body.
    pub body: Option<Block>,
    /// The span of the declaration.
    pub span: SourceSpan,
}

/// A method declaration.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MethodDecl {
    /// Annotations attached to the method.
    pub annotations: Vec<Annotation>,
    /// Modifiers in source order.
    pub modifiers: Vec<Modifier>,
    /// The method return type.
    pub return_type: TypeRef,
    /// The method name.
    pub name: Ident,
    /// Method parameters in source order.
    pub parameters: Vec<Parameter>,
    /// The optional method body. Interface and abstract methods omit it.
    pub body: Option<Block>,
    /// The span of the declaration.
    pub span: SourceSpan,
}

/// A method or constructor parameter.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Parameter {
    /// The parameter type.
    pub ty: TypeRef,
    /// The parameter name.
    pub name: Ident,
    /// The span covering the parameter.
    pub span: SourceSpan,
}

/// A Tegal primitive type keyword.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum PrimitiveType {
    /// `void`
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
}

impl PrimitiveType {
    /// Returns the keyword spelling.
    #[must_use]
    pub const fn keyword(self) -> &'static str {
        match self {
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
        }
    }
}

/// A named type with optional generic arguments.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NamedType {
    /// The possibly qualified type name.
    pub name: QualifiedName,
    /// Generic type arguments in source order.
    pub type_arguments: Vec<TypeRef>,
}

/// The kind of a [`TypeRef`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TypeRefKind {
    /// A primitive type keyword.
    Primitive(PrimitiveType),
    /// A named type, possibly with generic arguments.
    Named(NamedType),
    /// A raw pointer type such as `ptr<int>` or `ptr<const User>`.
    Pointer {
        /// Whether the pointee is `const` and cannot be written through.
        is_const: bool,
        /// The pointed-to type.
        target: Box<TypeRef>,
    },
}

/// A type written in source: primitive or named, nullable, and possibly an
/// array.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TypeRef {
    /// The underlying primitive or named type.
    pub kind: TypeRefKind,
    /// Whether `?` marked the type as nullable.
    pub nullable: bool,
    /// Number of `[]` array dimensions after the type.
    pub array_dimensions: u32,
    /// The span covering the type.
    pub span: SourceSpan,
}

/// A brace-delimited block of statements.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Block {
    /// Statements in source order.
    pub statements: Vec<Statement>,
    /// The span from `{` through `}`.
    pub span: SourceSpan,
}

/// A statement.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Statement {
    /// A brace-delimited block.
    Block(Block),
    /// A local variable declaration.
    LocalVar(LocalVarDecl),
    /// A `borrow` declaration introducing a shared or exclusive view of a
    /// local class-typed binding.
    Borrow(BorrowDecl),
    /// An expression statement ending with a semicolon.
    Expression {
        /// The statement expression.
        expression: Expression,
        /// The span including the semicolon.
        span: SourceSpan,
    },
    /// A `return` statement.
    Return {
        /// The optional returned value.
        value: Option<Expression>,
        /// The span including the semicolon.
        span: SourceSpan,
    },
    /// An `if` statement with an optional `else` branch.
    If {
        /// The condition expression.
        condition: Expression,
        /// The statement executed when the condition is true.
        then_branch: Box<Statement>,
        /// The optional statement executed when the condition is false.
        else_branch: Option<Box<Statement>>,
        /// The span of the entire statement.
        span: SourceSpan,
    },
    /// A `while` statement.
    While {
        /// The loop condition.
        condition: Expression,
        /// The loop body.
        body: Box<Statement>,
        /// The span of the entire statement.
        span: SourceSpan,
    },
    /// An `unsafe { ... }` block marking a caller-proven boundary.
    Unsafe {
        /// The statements inside the unsafe block.
        block: Block,
        /// The span from `unsafe` through `}`.
        span: SourceSpan,
    },
    /// A `break` statement.
    Break {
        /// The span including the semicolon.
        span: SourceSpan,
    },
    /// A `continue` statement.
    Continue {
        /// The span including the semicolon.
        span: SourceSpan,
    },
    /// An empty `;` statement.
    Empty {
        /// The span covering the semicolon.
        span: SourceSpan,
    },
}

impl Statement {
    /// Returns the source span of the statement.
    #[must_use]
    pub const fn span(&self) -> SourceSpan {
        match self {
            Self::Block(block) => block.span,
            Self::LocalVar(local) => local.span,
            Self::Borrow(borrow) => borrow.span,
            Self::Expression { span, .. }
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

/// A local variable declaration.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LocalVarDecl {
    /// The optional explicit storage class (`stack`, `heap`, or `inline`).
    pub storage: Option<StorageClass>,
    /// The optional explicit shared or weak ownership modifier.
    pub ownership: Option<OwnershipKind>,
    /// Whether the declaration had the `final` modifier.
    pub is_final: bool,
    /// The explicit type, or `None` when declared with `var`.
    pub ty: Option<TypeRef>,
    /// The declared variable name.
    pub name: Ident,
    /// The optional initializer expression.
    pub initializer: Option<Expression>,
    /// The span including the semicolon.
    pub span: SourceSpan,
}

/// A `borrow` declaration.
///
/// The initializer must name a local class-typed binding. A shared borrow is
/// written `borrow Type view = owner;` and an exclusive mutable borrow is
/// written `borrow mut Type edit = owner;`; the type may be `var` to infer it
/// from the borrowed binding.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BorrowDecl {
    /// Whether the declaration had the `mut` keyword.
    pub is_mutable: bool,
    /// The explicit borrowed type, or `None` when declared with `var`.
    pub ty: Option<TypeRef>,
    /// The declared borrow binding name.
    pub name: Ident,
    /// The borrowed local expression.
    pub initializer: Expression,
    /// The span including the semicolon.
    pub span: SourceSpan,
}

/// An expression with its source span.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Expression {
    /// The expression structure.
    pub kind: ExpressionKind,
    /// The span covering the expression.
    pub span: SourceSpan,
}

impl Expression {
    /// Returns the expression source span.
    #[must_use]
    pub const fn span(&self) -> SourceSpan {
        self.span
    }
}

/// A literal value.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Literal {
    /// An integer literal's source text without numeric separators.
    Integer(String),
    /// A floating-point literal's source text without numeric separators.
    Float(String),
    /// A decoded string literal value.
    String(String),
    /// A decoded character literal value.
    Char(char),
    /// A boolean literal.
    Boolean(bool),
    /// The `null` literal.
    Null,
}

/// A unary operator.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum UnaryOperator {
    /// Unary `-`
    Negate,
    /// Unary `+`
    Plus,
    /// Logical `!`
    Not,
    /// Bitwise `~`
    BitNot,
    /// Address-of `&` producing a read-only pointer.
    AddressOf,
    /// Address-of `&mut` producing a writable pointer.
    AddressOfMut,
    /// Pointer dereference `*`.
    Dereference,
}

impl UnaryOperator {
    /// Returns the operator symbol.
    #[must_use]
    pub const fn symbol(self) -> &'static str {
        match self {
            Self::Negate => "-",
            Self::Plus => "+",
            Self::Not => "!",
            Self::BitNot => "~",
            Self::AddressOf => "&",
            Self::AddressOfMut => "&mut ",
            Self::Dereference => "*",
        }
    }
}

/// A binary operator.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum BinaryOperator {
    /// `+`
    Add,
    /// `-`
    Subtract,
    /// `*`
    Multiply,
    /// `/`
    Divide,
    /// `%`
    Remainder,
    /// `==`
    Equal,
    /// `!=`
    NotEqual,
    /// `<`
    Less,
    /// `<=`
    LessOrEqual,
    /// `>`
    Greater,
    /// `>=`
    GreaterOrEqual,
    /// `&&`
    LogicalAnd,
    /// `||`
    LogicalOr,
    /// `&`
    BitAnd,
    /// `|`
    BitOr,
    /// `^`
    BitXor,
}

impl BinaryOperator {
    /// Returns the operator symbol.
    #[must_use]
    pub const fn symbol(self) -> &'static str {
        match self {
            Self::Add => "+",
            Self::Subtract => "-",
            Self::Multiply => "*",
            Self::Divide => "/",
            Self::Remainder => "%",
            Self::Equal => "==",
            Self::NotEqual => "!=",
            Self::Less => "<",
            Self::LessOrEqual => "<=",
            Self::Greater => ">",
            Self::GreaterOrEqual => ">=",
            Self::LogicalAnd => "&&",
            Self::LogicalOr => "||",
            Self::BitAnd => "&",
            Self::BitOr => "|",
            Self::BitXor => "^",
        }
    }
}

/// An assignment operator.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum AssignmentOperator {
    /// `=`
    Assign,
    /// `+=`
    AddAssign,
    /// `-=`
    SubtractAssign,
    /// `*=`
    MultiplyAssign,
    /// `/=`
    DivideAssign,
    /// `%=`
    RemainderAssign,
    /// `&=`
    BitAndAssign,
    /// `|=`
    BitOrAssign,
    /// `^=`
    BitXorAssign,
}

impl AssignmentOperator {
    /// Returns the operator symbol.
    #[must_use]
    pub const fn symbol(self) -> &'static str {
        match self {
            Self::Assign => "=",
            Self::AddAssign => "+=",
            Self::SubtractAssign => "-=",
            Self::MultiplyAssign => "*=",
            Self::DivideAssign => "/=",
            Self::RemainderAssign => "%=",
            Self::BitAndAssign => "&=",
            Self::BitOrAssign => "|=",
            Self::BitXorAssign => "^=",
        }
    }
}

/// The structure of an expression.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ExpressionKind {
    /// A literal value.
    Literal(Literal),
    /// A variable or type name.
    Identifier(Ident),
    /// The `this` keyword.
    This,
    /// The `super` keyword.
    Super,
    /// A parenthesized expression.
    Parenthesized(Box<Expression>),
    /// Member access such as `System.out` or `maybeUser.name`.
    FieldAccess {
        /// The expression before the dot.
        receiver: Box<Expression>,
        /// The member name after the dot.
        name: Ident,
    },
    /// A method call such as `multiply(2, 3)`.
    Call {
        /// The called expression.
        callee: Box<Expression>,
        /// Arguments in source order.
        arguments: Vec<Expression>,
    },
    /// A constructor call such as `new User("Alex")`.
    New {
        /// The constructed type.
        ty: TypeRef,
        /// Arguments in source order.
        arguments: Vec<Expression>,
    },
    /// A prefix unary operation.
    Unary {
        /// The unary operator.
        operator: UnaryOperator,
        /// The operand expression.
        operand: Box<Expression>,
    },
    /// A binary operation.
    Binary {
        /// The left operand.
        left: Box<Expression>,
        /// The binary operator.
        operator: BinaryOperator,
        /// The right operand.
        right: Box<Expression>,
    },
    /// An assignment operation.
    Assignment {
        /// The target expression.
        target: Box<Expression>,
        /// The assignment operator.
        operator: AssignmentOperator,
        /// The assigned value expression.
        value: Box<Expression>,
    },
    /// An explicit cast such as `address as usize` or `value as ptr<int>`.
    Cast {
        /// The value being cast.
        expression: Box<Expression>,
        /// The target type after `as`.
        ty: TypeRef,
    },
    /// A raw-pointer index such as `values[1]` (ADR 0025).
    Index {
        /// The pointer expression before the bracket.
        target: Box<Expression>,
        /// The index expression inside the bracket.
        index: Box<Expression>,
    },
    /// An explicit ownership move such as `move user`.
    Move(Box<Expression>),
}
