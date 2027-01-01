//! Name resolution, type checking, and lowering to typed HIR.
//!
//! The checker operates on one parsed compilation unit with [`check`] or on a
//! program of several units with [`check_program`]. It resolves types, fields,
//! methods, local variables, and calls, checks the initial typed language
//! subset defined in `docs/adr/0004-typed-language-core.md`, and produces
//! [`tegal_hir::HirUnit`] alongside diagnostic errors. Cross-module resolution
//! and visibility follow `docs/adr/0006-multi-file-modules.md`. No code
//! generation happens here.
//!
//! Semantic diagnostic codes:
//!
//! - `TGL-E2001`: unresolved type.
//! - `TGL-E2002`: construct outside the initial typed subset (generics,
//!   annotations).
//! - `TGL-E2003`: duplicate declaration.
//! - `TGL-E2004`: invalid declaration shape (constructor name, method body,
//!   abstract class rules, interface member restrictions).
//! - `TGL-E2005`: invalid type use (`void` variables, nullable primitives,
//!   void arrays).
//! - `TGL-E2006`: type mismatch.
//! - `TGL-E2007`: unresolved name, field, or method.
//! - `TGL-E2008`: invalid assignment target or mutation of a `final` binding.
//! - `TGL-E2009`: invalid expression or construct use.
//! - `TGL-E2010`: wrong number of call arguments.
//! - `TGL-E2011`: control-flow error (return rules, break/continue scope).
//! - `TGL-E2012`: nullability error.
//! - `TGL-E2013`: invalid or out-of-range literal.
//! - `TGL-E2015`: static-context rule violation.
//! - `TGL-E2016`: unresolved import.
//! - `TGL-E2017`: duplicate or conflicting import.
//! - `TGL-E2018`: access to a type that is not public across modules.
//! - `TGL-E2019`: access to a member that is not accessible from the current
//!   type or module.
//! - `TGL-E2020`: invalid inheritance, override, `super`, or dispatch rule.
//! - `TGL-E2021`: a concrete class does not implement an abstract or interface
//!   method.
//! - `TGL-E2022`: read of a local binding that is not definitely initialized.
//! - `TGL-E2023`: invalid move target (a move must name a local variable).
//! - `TGL-E2024`: use of a moved local binding before reinitialization.
//! - `TGL-E2025`: overlapping or conflicting borrow use.
//! - `TGL-E2026`: invalid `borrow` declaration or borrow-binding use.
//! - `TGL-E2027`: `@NoHeap` contract violation (allocation or a call to a
//!   function that is not verified no-heap).
//! - `TGL-E2028`: `unsafe` boundary violation (a call to an `@Unsafe` or
//!   `@Extern` method, raw-pointer operation outside an `unsafe` block or
//!   `@Unsafe` method, an invalid `@Unsafe` declaration, a conflicting
//!   `@NoHeap`+`@Unsafe`/`@Extern` pair, or an incompatible `@Unsafe` override).
//! - `TGL-E2029`: invalid explicit storage declaration (`stack`, `heap`, or
//!   `inline` on a non-class/interface type, or without a `new` initializer).
//! - `TGL-E2032`: invalid explicit `shared`/`weak` declaration or initializer.
//! - `TGL-E2033`: unsupported use of a `shared`/`weak` binding.
//! - `TGL-E2031`: invalid destructor declaration (`drop` must be a non-static,
//!   non-abstract instance method of a class with no parameters and a `void`
//!   return type) or a direct call to a destructor.
//! - `TGL-E2034`: invalid raw-pointer, cast, or `@Extern` declaration/use (pointer
//!   type restrictions, address-of/dereference rules, invalid casts,
//!   raw-pointer arithmetic and pointer indexing, dereference/index/arithmetic on
//!   an opaque `ptr<void>`, returning the address of a local
//!   variable directly or through local variables, `@Extern` declaration shape, and C ABI signature
//!   restrictions).

use std::collections::{HashMap, HashSet};

use tegal_ast::{
    Annotation, AssignmentOperator, BinaryOperator, Block, BorrowDecl, CompilationUnit,
    ConstructorDecl, Expression, ExpressionKind, FieldDecl, Ident, Literal, LocalVarDecl, Member,
    MethodDecl, Modifier, OwnershipKind, Parameter, PrimitiveType, QualifiedName, Statement,
    TypeDeclKind, TypeRef, TypeRefKind, UnaryOperator,
};
use tegal_diagnostics::{Diagnostic, DiagnosticCode, RelatedDiagnostic, Severity};
use tegal_hir::{
    BorrowKind, BuiltinFunction, CallTarget, FieldId, FunctionId, HirBlock, HirEnumVariant,
    HirExpr, HirExprKind, HirField, HirFunction, HirLocal, HirModule, HirParameter, HirStatement,
    HirType, HirUnit, LocalId, MemberVisibility, ModuleId, Type, TypeDefId, TypeKind,
};
use tegal_source::SourceSpan;

mod safety;

/// The result of checking one compilation unit.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CheckResult {
    unit: HirUnit,
    diagnostics: Vec<Diagnostic>,
}

impl CheckResult {
    /// Returns the lowered typed HIR, including partial HIR after errors.
    #[must_use]
    pub const fn unit(&self) -> &HirUnit {
        &self.unit
    }

    /// Returns the semantic diagnostics in deterministic source order.
    #[must_use]
    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }

    /// Consumes the result and returns the typed HIR.
    #[must_use]
    pub fn into_unit(self) -> HirUnit {
        self.unit
    }

    /// Consumes the result and returns its diagnostics.
    #[must_use]
    pub fn into_diagnostics(self) -> Vec<Diagnostic> {
        self.diagnostics
    }

    /// Consumes the result and returns the HIR and diagnostics separately.
    #[must_use]
    pub fn into_parts(self) -> (HirUnit, Vec<Diagnostic>) {
        (self.unit, self.diagnostics)
    }
}

/// Resolves names, checks types, and lowers `unit` to typed HIR.
#[must_use]
pub fn check(unit: &CompilationUnit) -> CheckResult {
    check_program(std::slice::from_ref(unit))
}

/// Resolves names, checks types, and lowers a program of source units to one
/// typed HIR unit.
///
/// Units are checked together so that types can be imported and referenced
/// across files; see `docs/adr/0006-multi-file-modules.md`.
#[must_use]
pub fn check_program(units: &[CompilationUnit]) -> CheckResult {
    let mut checker = Checker::new();
    checker.run(units);
    let mut diagnostics = checker.diagnostics;
    diagnostics.sort_by_key(|diagnostic| {
        diagnostic
            .primary_span()
            .map_or((0, u32::MAX, u32::MAX), |span| {
                (span.file().raw(), span.start(), span.end())
            })
    });
    CheckResult {
        unit: checker.hir,
        diagnostics,
    }
}

struct Checker {
    hir: HirUnit,
    diagnostics: Vec<Diagnostic>,
    types: Vec<TypeInfo>,
    qualified_types: HashMap<String, TypeDefId>,
    type_ids_by_module: Vec<Vec<TypeDefId>>,
    type_names_by_module: Vec<HashMap<String, TypeDefId>>,
    imports_by_module: Vec<HashMap<String, ImportBinding>>,
    next_field: u32,
    next_function: u32,
    next_local: u32,
    final_methods: HashSet<FunctionId>,
    /// Locals holding the address of a local variable slot, directly or through
    /// casts and pointer arithmetic (ADR 0032, ADR 0033).
    local_address_locals: HashSet<LocalId>,
    /// Fields (instance, static, or extern global) assigned a value derived from
    /// the address of a local variable (ADR 0036).
    local_address_fields: HashSet<FieldId>,
    /// Whether a value derived from the address of a local variable was stored
    /// through a dereference or pointer index (ADR 0036).
    local_address_indirect: bool,
}

#[derive(Clone, Debug)]
struct ImportBinding {
    type_id: TypeDefId,
    import_name: String,
    span: SourceSpan,
}

#[derive(Clone, Debug)]
struct TypeInfo {
    module: ModuleId,
    name: String,
    kind: TypeDeclKind,
    is_abstract: bool,
    is_final: bool,
    is_public: bool,
    type_params: Vec<String>,
    extends: Vec<TypeDefId>,
    implements: Vec<TypeDefId>,
    fields: HashMap<String, FieldId>,
    methods: HashMap<String, FunctionId>,
    constructor: Option<FunctionId>,
    members: Vec<MemberSlot>,
}

#[derive(Clone, Copy, Debug)]
enum MemberSlot {
    Field(FieldId),
    Function(FunctionId),
}

struct MemberAccess<'a> {
    owner: TypeDefId,
    visibility: MemberVisibility,
    kind: &'static str,
    name: &'a str,
    span: SourceSpan,
    declaration_span: SourceSpan,
}

#[derive(Clone)]
struct FieldInfo {
    owner: TypeDefId,
    visibility: MemberVisibility,
    ty: Type,
    is_static: bool,
    is_final: bool,
    extern_symbol: Option<String>,
    span: SourceSpan,
}

#[derive(Clone)]
struct FunctionSignature {
    owner: TypeDefId,
    visibility: MemberVisibility,
    is_static: bool,
    is_abstract: bool,
    is_unsafe: bool,
    parameters: Vec<Type>,
    return_type: Type,
    span: SourceSpan,
}

struct MethodAnnotations {
    is_no_heap: bool,
    is_unsafe: bool,
    is_extern: bool,
    extern_symbol: Option<String>,
}

#[derive(Clone)]
struct LocalBinding {
    id: LocalId,
    ty: Type,
    is_final: bool,
    borrow: Option<BorrowKind>,
    ownership: Option<OwnershipKind>,
    span: SourceSpan,
}

struct FnContext {
    owner: TypeDefId,
    owner_name: String,
    type_params: Vec<String>,
    is_static: bool,
    is_constructor: bool,
    is_unsafe: bool,
    unsafe_depth: usize,
    return_type: Type,
    scopes: Vec<HashMap<String, LocalBinding>>,
    loop_depth: usize,
    super_call_allowed: bool,
}

impl FnContext {
    fn new(
        owner: TypeDefId,
        owner_name: String,
        type_params: Vec<String>,
        is_static: bool,
        is_constructor: bool,
        return_type: Type,
    ) -> Self {
        Self {
            owner,
            owner_name,
            type_params,
            is_static,
            is_constructor,
            is_unsafe: false,
            unsafe_depth: 0,
            return_type,
            scopes: vec![HashMap::new()],
            loop_depth: 0,
            super_call_allowed: false,
        }
    }

    fn declare_parameter(&mut self, id: LocalId, name: String, ty: Type, span: SourceSpan) {
        if let Some(scope) = self.scopes.last_mut() {
            scope.entry(name).or_insert(LocalBinding {
                id,
                ty,
                is_final: false,
                borrow: None,
                ownership: None,
                span,
            });
        }
    }
}

enum ResolvedName {
    Local(LocalBinding),
    Field(FieldId),
    Type,
    Unresolved,
}

impl Checker {
    fn new() -> Self {
        Self {
            hir: HirUnit {
                modules: Vec::new(),
                types: Vec::new(),
                functions: Vec::new(),
            },
            diagnostics: Vec::new(),
            types: Vec::new(),
            qualified_types: HashMap::new(),
            type_ids_by_module: Vec::new(),
            type_names_by_module: Vec::new(),
            imports_by_module: Vec::new(),
            next_field: 0,
            next_function: 0,
            next_local: 0,
            final_methods: HashSet::new(),
            local_address_locals: HashSet::new(),
            local_address_fields: HashSet::new(),
            local_address_indirect: false,
        }
    }

    fn run(&mut self, units: &[CompilationUnit]) {
        self.register_types(units);
        self.resolve_imports(units);
        self.resolve_supertypes(units);
        self.check_inheritance_cycles();
        self.register_members(units);
        self.check_inheritance_rules();
        self.lower_bodies(units);
        safety::analyze(&self.hir, &mut self.diagnostics);
    }

    // ------------------------------------------------------------------
    // Pass A: type declarations
    // ------------------------------------------------------------------

    fn register_types(&mut self, units: &[CompilationUnit]) {
        for (module_index, ast) in units.iter().enumerate() {
            let module = ModuleId::new(module_index as u32);
            let package = ast
                .package
                .as_ref()
                .map(|package| qualified_name(&package.name));
            let imports = ast
                .imports
                .iter()
                .map(|import| qualified_name(&import.name))
                .collect();
            self.hir.modules.push(HirModule {
                id: module,
                file: ast.span.file(),
                package: package.clone(),
                imports,
            });
            self.type_names_by_module.push(HashMap::new());
            self.imports_by_module.push(HashMap::new());
            let mut declaration_ids = Vec::with_capacity(ast.declarations.len());

            for declaration in &ast.declarations {
                self.check_annotations(&declaration.annotations);
                let id = TypeDefId::new(self.hir.types.len() as u32);
                declaration_ids.push(id);
                let qualified = match &package {
                    Some(package) => format!("{package}.{}", declaration.name.name),
                    None => declaration.name.name.clone(),
                };
                if let Some(first) = self.qualified_types.get(&qualified).copied() {
                    let first_span = self.type_span(first);
                    self.error_related(
                        "TGL-E2003",
                        format!("duplicate type declaration '{}'", declaration.name.name),
                        declaration.name.span,
                        "first declared here",
                        first_span,
                    );
                } else {
                    self.qualified_types.insert(qualified, id);
                    self.type_names_by_module[module_index]
                        .insert(declaration.name.name.clone(), id);
                }

                let type_params: Vec<String> = declaration
                    .type_parameters
                    .iter()
                    .map(|parameter| parameter.name.name.clone())
                    .collect();
                if let Some(first_param) = declaration.type_parameters.first() {
                    self.error(
                        "TGL-E2002",
                        format!(
                            "generic type declaration '{}' is not supported yet",
                            declaration.name.name
                        ),
                        first_param.span,
                    );
                }
                let is_abstract = declaration.modifiers.contains(&Modifier::Abstract);
                let is_final = declaration.modifiers.contains(&Modifier::Final);
                if is_final && declaration.kind != TypeDeclKind::Class {
                    self.error(
                        "TGL-E2004",
                        format!(
                            "{} '{}' cannot be declared final",
                            declaration.kind.keyword(),
                            declaration.name.name
                        ),
                        declaration.name.span,
                    );
                }
                if is_abstract && is_final && declaration.kind == TypeDeclKind::Class {
                    self.error(
                        "TGL-E2004",
                        format!(
                            "class '{}' cannot be both abstract and final",
                            declaration.name.name
                        ),
                        declaration.name.span,
                    );
                }
                if is_abstract
                    && matches!(declaration.kind, TypeDeclKind::Struct | TypeDeclKind::Enum)
                {
                    self.error(
                        "TGL-E2004",
                        format!(
                            "{} '{}' cannot be declared abstract",
                            declaration.kind.keyword(),
                            declaration.name.name
                        ),
                        declaration.name.span,
                    );
                }
                let variants: Vec<HirEnumVariant> = declaration
                    .variants
                    .iter()
                    .map(|variant| HirEnumVariant {
                        name: variant.name.name.clone(),
                        span: variant.span,
                    })
                    .collect();
                let is_public = declaration.modifiers.contains(&Modifier::Public);
                let access_modifiers: Vec<Modifier> = declaration
                    .modifiers
                    .iter()
                    .copied()
                    .filter(|modifier| {
                        matches!(
                            modifier,
                            Modifier::Public | Modifier::Private | Modifier::Protected
                        )
                    })
                    .collect();
                if access_modifiers.len() > 1 {
                    self.error(
                        "TGL-E2004",
                        format!(
                            "type '{}' has conflicting access modifiers {}",
                            declaration.name.name,
                            quoted_modifiers(&access_modifiers)
                        ),
                        declaration.name.span,
                    );
                } else if let Some(modifier) = access_modifiers
                    .first()
                    .filter(|modifier| matches!(modifier, Modifier::Private | Modifier::Protected))
                {
                    self.error(
                        "TGL-E2004",
                        format!(
                            "top-level type '{}' cannot be declared '{}'",
                            declaration.name.name,
                            modifier.keyword()
                        ),
                        declaration.name.span,
                    );
                }
                self.hir.types.push(HirType {
                    id,
                    module,
                    name: declaration.name.name.clone(),
                    kind: declaration.kind,
                    is_abstract,
                    is_final,
                    is_public,
                    type_parameters: type_params.clone(),
                    extends: Vec::new(),
                    implements: Vec::new(),
                    fields: Vec::new(),
                    functions: Vec::new(),
                    variants,
                    span: declaration.span,
                });
                self.types.push(TypeInfo {
                    module,
                    name: declaration.name.name.clone(),
                    kind: declaration.kind,
                    is_abstract,
                    is_final,
                    is_public,
                    type_params,
                    extends: Vec::new(),
                    implements: Vec::new(),
                    fields: HashMap::new(),
                    methods: HashMap::new(),
                    constructor: None,
                    members: Vec::new(),
                });
            }
            self.type_ids_by_module.push(declaration_ids);
        }
    }

    // ------------------------------------------------------------------
    // Pass A2: imports
    // ------------------------------------------------------------------

    fn resolve_imports(&mut self, units: &[CompilationUnit]) {
        for (module_index, ast) in units.iter().enumerate() {
            let module = ModuleId::new(module_index as u32);
            for import in &ast.imports {
                let import_name = qualified_name(&import.name);
                let Some(type_id) = self.qualified_types.get(&import_name).copied() else {
                    self.error(
                        "TGL-E2016",
                        format!("unresolved import '{import_name}'"),
                        import.span,
                    );
                    continue;
                };
                // The import is still bound after reporting so a single bad
                // import does not cascade into unresolved-type errors at uses.
                let _ = self.require_accessible_type(module, type_id, import.span);
                let simple_name = self.hir.types[type_id.raw() as usize].name.clone();
                if let Some(local_id) = self.type_names_by_module[module_index]
                    .get(&simple_name)
                    .copied()
                {
                    if local_id == type_id {
                        continue;
                    }
                    let local_span = self.type_span(local_id);
                    self.error_related(
                        "TGL-E2017",
                        format!(
                            "import '{import_name}' conflicts with type '{simple_name}' declared in this file"
                        ),
                        import.span,
                        "declared here",
                        local_span,
                    );
                    continue;
                }
                if let Some(existing) = self.imports_by_module[module_index]
                    .get(&simple_name)
                    .cloned()
                {
                    if existing.type_id == type_id {
                        self.error_related(
                            "TGL-E2017",
                            format!("duplicate import '{import_name}'"),
                            import.span,
                            "first imported here",
                            existing.span,
                        );
                    } else {
                        self.error_related(
                            "TGL-E2017",
                            format!(
                                "import '{import_name}' conflicts with import '{}' for type name '{simple_name}'",
                                existing.import_name
                            ),
                            import.span,
                            "first imported here",
                            existing.span,
                        );
                    }
                    continue;
                }
                self.imports_by_module[module_index].insert(
                    simple_name,
                    ImportBinding {
                        type_id,
                        import_name,
                        span: import.span,
                    },
                );
            }
        }
    }

    // ------------------------------------------------------------------
    // Pass A3: supertypes
    // ------------------------------------------------------------------

    fn resolve_supertypes(&mut self, units: &[CompilationUnit]) {
        for (module_index, ast) in units.iter().enumerate() {
            let module = ModuleId::new(module_index as u32);
            for (declaration_index, declaration) in ast.declarations.iter().enumerate() {
                let owner = self.type_ids_by_module[module_index][declaration_index];
                let type_index = owner.raw() as usize;
                let kind = self.types[type_index].kind;
                let owner_name = self.types[type_index].name.clone();
                let type_params = self.types[type_index].type_params.clone();

                if matches!(kind, TypeDeclKind::Struct | TypeDeclKind::Enum) {
                    if let Some(first) = declaration
                        .extends
                        .first()
                        .or_else(|| declaration.implements.first())
                    {
                        self.error(
                            "TGL-E2020",
                            format!(
                                "{} '{}' cannot participate in inheritance",
                                kind.keyword(),
                                owner_name
                            ),
                            first.span,
                        );
                    }
                    continue;
                }

                if kind == TypeDeclKind::Interface {
                    if let Some(first) = declaration.implements.first() {
                        self.error(
                            "TGL-E2020",
                            format!("interface '{owner_name}' cannot implement types"),
                            first.span,
                        );
                    }
                }

                if kind == TypeDeclKind::Class && declaration.extends.len() > 1 {
                    self.error(
                        "TGL-E2020",
                        format!("class '{owner_name}' can extend at most one class"),
                        declaration.extends[1].span,
                    );
                }

                let mut extends_ids = Vec::new();
                let mut extends_types = Vec::new();
                let extends_limit = if kind == TypeDeclKind::Class {
                    1
                } else {
                    declaration.extends.len()
                };
                for type_ref in declaration.extends.iter().take(extends_limit) {
                    let Some(parent) = self.resolve_supertype(module, type_ref, &type_params)
                    else {
                        continue;
                    };
                    let parent_kind = self.types[parent.raw() as usize].kind;
                    let expected_kind = match kind {
                        TypeDeclKind::Class => TypeDeclKind::Class,
                        TypeDeclKind::Interface => TypeDeclKind::Interface,
                        _ => continue,
                    };
                    if parent_kind != expected_kind {
                        let parent_name = self.types[parent.raw() as usize].name.clone();
                        self.error(
                            "TGL-E2020",
                            format!(
                                "{} '{}' cannot extend {} '{}'",
                                kind.keyword(),
                                owner_name,
                                parent_kind.keyword(),
                                parent_name
                            ),
                            type_ref.span,
                        );
                        continue;
                    }
                    let parent_name = self.types[parent.raw() as usize].name.clone();
                    extends_ids.push(parent);
                    extends_types.push(Type::declared(parent, parent_name));
                }

                let mut implements_ids = Vec::new();
                let mut implements_types = Vec::new();
                if kind == TypeDeclKind::Class {
                    for type_ref in &declaration.implements {
                        let Some(interface) =
                            self.resolve_supertype(module, type_ref, &type_params)
                        else {
                            continue;
                        };
                        let interface_kind = self.types[interface.raw() as usize].kind;
                        let interface_name = self.types[interface.raw() as usize].name.clone();
                        if interface_kind != TypeDeclKind::Interface {
                            self.error(
                                "TGL-E2020",
                                format!(
                                    "class '{}' cannot implement {} '{}'",
                                    owner_name,
                                    interface_kind.keyword(),
                                    interface_name
                                ),
                                type_ref.span,
                            );
                            continue;
                        }
                        implements_ids.push(interface);
                        implements_types.push(Type::declared(interface, interface_name));
                    }
                }

                self.types[type_index].extends = extends_ids;
                self.types[type_index].implements = implements_ids;
                self.hir.types[type_index].extends = extends_types;
                self.hir.types[type_index].implements = implements_types;
            }
        }
    }

    fn resolve_supertype(
        &mut self,
        module: ModuleId,
        type_ref: &TypeRef,
        type_params: &[String],
    ) -> Option<TypeDefId> {
        let ty = self.resolve_type(module, type_ref, type_params);
        if ty.is_error() {
            return None;
        }
        if ty.nullable || ty.array_dimensions > 0 {
            self.error(
                "TGL-E2020",
                format!("invalid supertype '{ty}': supertypes must be non-nullable named types"),
                type_ref.span,
            );
            return None;
        }
        match ty.definition() {
            Some(id) => Some(id),
            None => {
                self.error(
                    "TGL-E2020",
                    format!("invalid supertype '{ty}'"),
                    type_ref.span,
                );
                None
            }
        }
    }

    fn check_inheritance_cycles(&mut self) {
        let count = self.types.len();
        let mut adjacency: Vec<Vec<TypeDefId>> = Vec::with_capacity(count);
        for info in &self.types {
            let mut edges = Vec::new();
            if matches!(info.kind, TypeDeclKind::Class | TypeDeclKind::Interface) {
                edges.extend(info.extends.iter().copied());
            }
            adjacency.push(edges);
        }
        let mut color = vec![0u8; count];
        let mut reported = vec![false; count];
        for start in 0..count {
            if color[start] != 0 {
                continue;
            }
            color[start] = 1;
            let mut stack: Vec<(usize, usize)> = vec![(start, 0)];
            while let Some(&(node, edge_index)) = stack.last() {
                let neighbors = &adjacency[node];
                if edge_index >= neighbors.len() {
                    color[node] = 2;
                    stack.pop();
                    continue;
                }
                if let Some(entry) = stack.last_mut() {
                    entry.1 += 1;
                }
                let next = neighbors[edge_index].raw() as usize;
                match color[next] {
                    0 => {
                        color[next] = 1;
                        stack.push((next, 0));
                    }
                    1 if !reported[next] => {
                        reported[next] = true;
                        let name = self.types[next].name.clone();
                        let span = self.type_span(TypeDefId::new(next as u32));
                        self.error(
                            "TGL-E2020",
                            format!("cyclic inheritance involving '{name}'"),
                            span,
                        );
                    }
                    _ => {}
                }
            }
        }
    }

    // ------------------------------------------------------------------
    // Pass B: member signatures
    // ------------------------------------------------------------------

    // ------------------------------------------------------------------
    // Pass B2: inheritance, interface, and override rules
    // ------------------------------------------------------------------

    fn check_inheritance_rules(&mut self) {
        let count = self.types.len();
        for index in 0..count {
            let id = TypeDefId::new(index as u32);
            match self.types[index].kind {
                TypeDeclKind::Class => self.check_class_inheritance_rules(id),
                TypeDeclKind::Interface => self.check_interface_inheritance_rules(id),
                TypeDeclKind::Struct | TypeDeclKind::Enum => {}
            }
        }
    }

    /// Returns `start` followed by its superclass chain, guarding against
    /// cycles that have already been diagnosed.
    fn class_chain(&self, start: TypeDefId) -> Vec<TypeDefId> {
        let mut chain = Vec::new();
        let mut current = Some(start);
        while let Some(id) = current {
            if chain.contains(&id) {
                break;
            }
            chain.push(id);
            let info = &self.types[id.raw() as usize];
            current = if info.kind == TypeDeclKind::Class {
                info.extends.first().copied()
            } else {
                None
            };
        }
        chain
    }

    /// Returns `start` and every interface it extends, directly or
    /// transitively, in declaration order.
    fn interface_ancestors(&self, start: TypeDefId) -> Vec<TypeDefId> {
        let mut result = Vec::new();
        let mut stack = vec![start];
        while let Some(id) = stack.pop() {
            if result.contains(&id) {
                continue;
            }
            result.push(id);
            let info = &self.types[id.raw() as usize];
            if info.kind == TypeDeclKind::Interface {
                for parent in info.extends.iter().rev() {
                    stack.push(*parent);
                }
            }
        }
        result
    }

    /// Every interface implemented by `class` directly, by its superclasses,
    /// or inherited through interface extension, in deterministic order.
    fn implemented_interfaces(&self, class: TypeDefId) -> Vec<TypeDefId> {
        let mut result = Vec::new();
        for class_id in self.class_chain(class) {
            let info = &self.types[class_id.raw() as usize];
            if info.kind != TypeDeclKind::Class {
                continue;
            }
            for interface in &info.implements {
                for ancestor in self.interface_ancestors(*interface) {
                    if !result.contains(&ancestor) {
                        result.push(ancestor);
                    }
                }
            }
        }
        result
    }

    fn is_subclass(&self, sub: TypeDefId, sup: TypeDefId) -> bool {
        self.class_chain(sub).contains(&sup)
    }

    /// Returns whether a value of type `actual` can be assigned to `expected`,
    /// including class and interface subtyping.
    fn assignable(&self, expected: &Type, actual: &Type) -> bool {
        if expected.is_error() || actual.is_error() {
            return true;
        }
        if matches!(actual.kind, TypeKind::Null) {
            return expected.nullable
                || matches!(expected.kind, TypeKind::Null | TypeKind::Pointer { .. });
        }
        if matches!(expected.kind, TypeKind::Null) {
            return false;
        }
        if !expected.nullable && actual.nullable {
            return false;
        }
        if expected.array_dimensions != actual.array_dimensions {
            return false;
        }
        if expected.array_dimensions > 0 {
            return same_non_nullable_kind(expected, actual);
        }
        match (&expected.kind, &actual.kind) {
            (TypeKind::Primitive(expected_primitive), TypeKind::Primitive(actual_primitive)) => {
                can_widen_primitive(*expected_primitive, *actual_primitive)
            }
            (
                TypeKind::Named {
                    definition: Some(expected_id),
                    arguments: expected_arguments,
                    ..
                },
                TypeKind::Named {
                    definition: Some(actual_id),
                    arguments: actual_arguments,
                    ..
                },
            ) if expected_arguments.is_empty() && actual_arguments.is_empty() => {
                expected_id == actual_id || self.is_named_subtype(*actual_id, *expected_id)
            }
            (TypeKind::Named { .. }, TypeKind::Named { .. }) => {
                same_non_nullable_kind(expected, actual)
            }
            (
                TypeKind::Pointer {
                    is_const: expected_const,
                    target: expected_target,
                },
                TypeKind::Pointer {
                    is_const: actual_const,
                    target: actual_target,
                },
            ) => {
                types_identical(expected_target, actual_target)
                    && (*expected_const || !*actual_const)
            }
            _ => false,
        }
    }

    fn equality_allowed(&self, left: &Type, right: &Type) -> bool {
        if equality_compatible(left, right) {
            return true;
        }
        if left.array_dimensions > 0 || right.array_dimensions > 0 {
            return false;
        }
        match (&left.kind, &right.kind) {
            (
                TypeKind::Named {
                    definition: Some(left_id),
                    arguments: left_arguments,
                    ..
                },
                TypeKind::Named {
                    definition: Some(right_id),
                    arguments: right_arguments,
                    ..
                },
            ) if left_arguments.is_empty() && right_arguments.is_empty() => {
                self.is_named_subtype(*left_id, *right_id)
                    || self.is_named_subtype(*right_id, *left_id)
            }
            _ => false,
        }
    }

    fn is_named_subtype(&self, sub: TypeDefId, sup: TypeDefId) -> bool {
        if sub == sup {
            return true;
        }
        let sub_info = &self.types[sub.raw() as usize];
        match sub_info.kind {
            TypeDeclKind::Class => {
                if self.class_chain(sub).contains(&sup) {
                    return true;
                }
                self.implemented_interfaces(sub).contains(&sup)
            }
            TypeDeclKind::Interface => self.interface_ancestors(sub).contains(&sup),
            TypeDeclKind::Struct | TypeDeclKind::Enum => false,
        }
    }

    fn lookup_field(&self, start: TypeDefId, name: &str) -> Option<FieldId> {
        for id in self.class_chain(start) {
            if let Some(field) = self.types[id.raw() as usize].fields.get(name) {
                return Some(*field);
            }
        }
        None
    }

    fn lookup_method_in_chain(&self, start: TypeDefId, name: &str) -> Option<FunctionId> {
        for id in self.class_chain(start) {
            if let Some(method) = self.types[id.raw() as usize].methods.get(name) {
                return Some(*method);
            }
        }
        None
    }

    fn lookup_method(&self, start: TypeDefId, name: &str) -> Option<FunctionId> {
        let info = &self.types[start.raw() as usize];
        if info.kind == TypeDeclKind::Interface {
            for id in self.interface_ancestors(start) {
                if let Some(method) = self.types[id.raw() as usize].methods.get(name) {
                    return Some(*method);
                }
            }
            return None;
        }
        if let Some(method) = self.lookup_method_in_chain(start, name) {
            return Some(method);
        }
        for interface in self.implemented_interfaces(start) {
            if let Some(method) = self.types[interface.raw() as usize].methods.get(name) {
                return Some(*method);
            }
        }
        None
    }

    fn effective_method(&self, class: TypeDefId, name: &str) -> Option<FunctionId> {
        for current in self.class_chain(class) {
            let Some(method) = self.types[current.raw() as usize]
                .methods
                .get(name)
                .copied()
            else {
                continue;
            };
            if current != class {
                let Some(function) = self.hir.function(method) else {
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

    fn signatures_match(&self, own: &FunctionSignature, inherited: &FunctionSignature) -> bool {
        own.parameters.len() == inherited.parameters.len()
            && own
                .parameters
                .iter()
                .zip(&inherited.parameters)
                .all(|(left, right)| types_identical(left, right))
            && types_identical(&own.return_type, &inherited.return_type)
    }

    fn check_class_inheritance_rules(&mut self, id: TypeDefId) {
        let index = id.raw() as usize;
        let class_name = self.types[index].name.clone();
        let parent = self.types[index].extends.first().copied();
        let declaration_span = self.type_span(id);

        if let Some(parent) = parent {
            let parent_info = &self.types[parent.raw() as usize];
            if parent_info.is_final {
                let parent_name = parent_info.name.clone();
                self.error(
                    "TGL-E2020",
                    format!("class '{class_name}' cannot extend final class '{parent_name}'"),
                    declaration_span,
                );
            }
        }

        let own_functions = self.hir.types[index].functions.clone();
        let mut own_methods = Vec::new();
        for function_id in own_functions {
            if self
                .hir
                .function(function_id)
                .is_some_and(|function| !function.is_constructor)
            {
                own_methods.push(function_id);
            }
        }

        for method_id in own_methods {
            let Some(name) = self
                .hir
                .function(method_id)
                .map(|function| function.name.clone())
            else {
                continue;
            };
            let inherited_class =
                parent.and_then(|parent| self.lookup_method_in_chain(parent, &name));
            if let Some(inherited_id) = inherited_class {
                self.check_override_against(id, method_id, inherited_id, false);
            }
            let mut seen_interfaces = Vec::new();
            for interface in self.implemented_interfaces(id) {
                let Some(inherited_id) = self.types[interface.raw() as usize]
                    .methods
                    .get(&name)
                    .copied()
                else {
                    continue;
                };
                if seen_interfaces.contains(&inherited_id) || inherited_class == Some(inherited_id)
                {
                    continue;
                }
                seen_interfaces.push(inherited_id);
                self.check_override_against(id, method_id, inherited_id, true);
            }
        }

        if !self.types[index].is_abstract {
            self.check_abstract_completeness(id);
        }
        if self.types[index].constructor.is_none() {
            self.check_implicit_super_constructor(id, declaration_span);
        }
    }

    fn check_override_against(
        &mut self,
        class_id: TypeDefId,
        method_id: FunctionId,
        inherited_id: FunctionId,
        from_interface: bool,
    ) {
        let Some(own) = self.function_signature(method_id) else {
            return;
        };
        let Some(inherited) = self.function_signature(inherited_id) else {
            return;
        };
        if !from_interface && inherited.visibility == MemberVisibility::Private {
            // Private superclass members are not inherited and not overridden.
            return;
        }
        let own_name = self
            .hir
            .function(method_id)
            .map_or_else(String::new, |function| function.name.clone());
        let class_name = self.types[class_id.raw() as usize].name.clone();
        if own.is_static && !inherited.is_static {
            self.error(
                "TGL-E2020",
                format!(
                    "static method '{own_name}' in class '{class_name}' cannot hide an inherited instance method"
                ),
                own.span,
            );
            return;
        }
        if !own.is_static && inherited.is_static {
            self.error(
                "TGL-E2020",
                format!(
                    "instance method '{own_name}' in class '{class_name}' cannot override an inherited static method"
                ),
                own.span,
            );
            return;
        }
        if self.final_methods.contains(&inherited_id) {
            self.error_related(
                "TGL-E2020",
                format!(
                    "method '{own_name}' in class '{class_name}' cannot override a final method"
                ),
                own.span,
                "final method declared here",
                inherited.span,
            );
            return;
        }
        let inherited_no_heap = self
            .hir
            .function(inherited_id)
            .is_some_and(|function| function.is_no_heap);
        if inherited_no_heap
            && !self
                .hir
                .function(method_id)
                .is_some_and(|function| function.is_no_heap)
        {
            self.error_related(
                "TGL-E2027",
                format!(
                    "method '{own_name}' in class '{class_name}' overrides a @NoHeap method and must also be @NoHeap"
                ),
                own.span,
                "@NoHeap method declared here",
                inherited.span,
            );
        }
        let own_unsafe = self
            .hir
            .function(method_id)
            .is_some_and(|function| function.is_unsafe);
        let inherited_unsafe = self
            .hir
            .function(inherited_id)
            .is_some_and(|function| function.is_unsafe);
        if inherited_unsafe && !own_unsafe {
            self.error_related(
                "TGL-E2028",
                format!(
                    "method '{own_name}' in class '{class_name}' overrides an @Unsafe method and must also be @Unsafe"
                ),
                own.span,
                "@Unsafe method declared here",
                inherited.span,
            );
        } else if own_unsafe && !inherited_unsafe {
            self.error_related(
                "TGL-E2028",
                format!(
                    "method '{own_name}' in class '{class_name}' cannot add @Unsafe when overriding a safe method"
                ),
                own.span,
                "inherited method declared here",
                inherited.span,
            );
        }
        if own.is_static && inherited.is_static {
            if !self.signatures_match(&own, &inherited) {
                self.error_related(
                    "TGL-E2020",
                    format!(
                        "static method '{own_name}' in class '{class_name}' must match the inherited static method"
                    ),
                    own.span,
                    "inherited method declared here",
                    inherited.span,
                );
            }
            return;
        }
        if !self.signatures_match(&own, &inherited) {
            self.error_related(
                "TGL-E2020",
                format!(
                    "method '{own_name}' in class '{class_name}' must have the same parameters and return type as the inherited method"
                ),
                own.span,
                "inherited method declared here",
                inherited.span,
            );
        }
        if from_interface {
            if own.visibility != MemberVisibility::Public {
                self.error_related(
                    "TGL-E2020",
                    format!(
                        "method '{own_name}' in class '{class_name}' implements an interface method and must be public"
                    ),
                    own.span,
                    "interface method declared here",
                    inherited.span,
                );
            }
        } else if visibility_rank(own.visibility) < visibility_rank(inherited.visibility) {
            self.error_related(
                "TGL-E2020",
                format!(
                    "method '{own_name}' in class '{class_name}' cannot reduce the visibility of the inherited method"
                ),
                own.span,
                "inherited method declared here",
                inherited.span,
            );
        }
    }

    fn check_abstract_completeness(&mut self, id: TypeDefId) {
        let index = id.raw() as usize;
        let class_name = self.types[index].name.clone();
        let mut requirements: Vec<(String, FunctionId, bool)> = Vec::new();
        let mut seen_names = Vec::new();

        for current in self.class_chain(id).into_iter().skip(1) {
            let functions = self.hir.types[current.raw() as usize].functions.clone();
            for function_id in functions {
                let Some(function) = self.hir.function(function_id) else {
                    continue;
                };
                if function.is_constructor {
                    continue;
                }
                let Some(signature) = self.function_signature(function_id) else {
                    continue;
                };
                if !signature.is_abstract || signature.visibility == MemberVisibility::Private {
                    continue;
                }
                if seen_names.contains(&function.name) {
                    continue;
                }
                seen_names.push(function.name.clone());
                requirements.push((function.name.clone(), function_id, false));
            }
        }

        for interface in self.implemented_interfaces(id) {
            let functions = self.hir.types[interface.raw() as usize].functions.clone();
            for function_id in functions {
                let Some(function) = self.hir.function(function_id) else {
                    continue;
                };
                if function.is_constructor
                    || requirements
                        .iter()
                        .any(|(_, existing, _)| *existing == function_id)
                {
                    continue;
                }
                requirements.push((function.name.clone(), function_id, true));
            }
        }

        let mut missing_reported = Vec::new();
        for (name, declared, from_interface) in requirements {
            let Some(declared_signature) = self.function_signature(declared) else {
                continue;
            };
            let implemented = self.effective_method(id, &name).and_then(|method_id| {
                let signature = self.function_signature(method_id)?;
                (!signature.is_abstract && !signature.is_static).then_some((method_id, signature))
            });
            let Some((implementation_id, implementation)) = implemented else {
                if missing_reported.contains(&name) {
                    continue;
                }
                missing_reported.push(name.clone());
                let owner_name = self.types[declared_signature.owner.raw() as usize]
                    .name
                    .clone();
                self.error_related(
                    "TGL-E2021",
                    format!(
                        "class '{class_name}' must implement abstract method '{name}' declared by '{owner_name}'"
                    ),
                    self.type_span(id),
                    "abstract method declared here",
                    declared_signature.span,
                );
                continue;
            };
            // Own methods are already validated against inherited abstract and
            // interface methods in `check_class_inheritance_rules`. An
            // inherited concrete method still has to satisfy interface
            // requirements that its declaring superclass did not know about.
            if from_interface && implementation.owner != id {
                let owner_name = self.types[implementation.owner.raw() as usize].name.clone();
                let interface_name = self.types[declared_signature.owner.raw() as usize]
                    .name
                    .clone();
                if !self.signatures_match(&implementation, &declared_signature) {
                    self.error_related(
                        "TGL-E2020",
                        format!(
                            "method '{name}' inherited from '{owner_name}' does not match the interface method declared by '{interface_name}'"
                        ),
                        implementation.span,
                        "interface method declared here",
                        declared_signature.span,
                    );
                } else if implementation.visibility != MemberVisibility::Public {
                    self.error_related(
                        "TGL-E2020",
                        format!(
                            "method '{name}' inherited from '{owner_name}' implements an interface method and must be public"
                        ),
                        implementation.span,
                        "interface method declared here",
                        declared_signature.span,
                    );
                } else if self
                    .hir
                    .function(declared)
                    .is_some_and(|function| function.is_no_heap)
                    && !self
                        .hir
                        .function(implementation_id)
                        .is_some_and(|function| function.is_no_heap)
                {
                    self.error_related(
                        "TGL-E2027",
                        format!(
                            "method '{name}' inherited from '{owner_name}' implements a @NoHeap method declared by '{interface_name}' and must also be @NoHeap"
                        ),
                        implementation.span,
                        "@NoHeap method declared here",
                        declared_signature.span,
                    );
                } else if self
                    .hir
                    .function(declared)
                    .is_some_and(|function| function.is_unsafe)
                    && !self
                        .hir
                        .function(implementation_id)
                        .is_some_and(|function| function.is_unsafe)
                {
                    self.error_related(
                        "TGL-E2028",
                        format!(
                            "method '{name}' inherited from '{owner_name}' implements an @Unsafe method declared by '{interface_name}' and must also be @Unsafe"
                        ),
                        implementation.span,
                        "@Unsafe method declared here",
                        declared_signature.span,
                    );
                } else if !self
                    .hir
                    .function(declared)
                    .is_some_and(|function| function.is_unsafe)
                    && self
                        .hir
                        .function(implementation_id)
                        .is_some_and(|function| function.is_unsafe)
                {
                    self.error_related(
                        "TGL-E2028",
                        format!(
                            "method '{name}' inherited from '{owner_name}' cannot add @Unsafe when implementing an interface method declared by '{interface_name}'"
                        ),
                        implementation.span,
                        "interface method declared here",
                        declared_signature.span,
                    );
                }
            }
        }
    }

    fn check_interface_inheritance_rules(&mut self, id: TypeDefId) {
        let index = id.raw() as usize;
        let interface_name = self.types[index].name.clone();
        let declaration_span = self.type_span(id);
        let own_functions = self.hir.types[index].functions.clone();
        for function_id in own_functions {
            let Some(function) = self.hir.function(function_id) else {
                continue;
            };
            if function.is_constructor {
                continue;
            }
            let Some(own_signature) = self.function_signature(function_id) else {
                continue;
            };
            let own_no_heap = function.is_no_heap;
            let own_unsafe = function.is_unsafe;
            let name = function.name.clone();
            let mut seen = Vec::new();
            for parent in self.types[index].extends.clone() {
                for ancestor in self.interface_ancestors(parent) {
                    let Some(inherited_id) = self.types[ancestor.raw() as usize]
                        .methods
                        .get(&name)
                        .copied()
                    else {
                        continue;
                    };
                    if seen.contains(&inherited_id) {
                        continue;
                    }
                    seen.push(inherited_id);
                    let Some(inherited_signature) = self.function_signature(inherited_id) else {
                        continue;
                    };
                    if own_signature.is_static
                        || inherited_signature.is_static
                        || !self.signatures_match(&own_signature, &inherited_signature)
                    {
                        self.error_related(
                            "TGL-E2020",
                            format!(
                                "method '{name}' in interface '{interface_name}' must match the inherited interface method"
                            ),
                            own_signature.span,
                            "inherited method declared here",
                            inherited_signature.span,
                        );
                    }
                    let inherited_no_heap = self
                        .hir
                        .function(inherited_id)
                        .is_some_and(|function| function.is_no_heap);
                    if inherited_no_heap && !own_no_heap {
                        self.error_related(
                            "TGL-E2027",
                            format!(
                                "method '{name}' in interface '{interface_name}' overrides a @NoHeap method and must also be @NoHeap"
                            ),
                            own_signature.span,
                            "@NoHeap method declared here",
                            inherited_signature.span,
                        );
                    }
                    let inherited_unsafe = self
                        .hir
                        .function(inherited_id)
                        .is_some_and(|function| function.is_unsafe);
                    if inherited_unsafe && !own_unsafe {
                        self.error_related(
                            "TGL-E2028",
                            format!(
                                "method '{name}' in interface '{interface_name}' overrides an @Unsafe method and must also be @Unsafe"
                            ),
                            own_signature.span,
                            "@Unsafe method declared here",
                            inherited_signature.span,
                        );
                    } else if own_unsafe && !inherited_unsafe {
                        self.error_related(
                            "TGL-E2028",
                            format!(
                                "method '{name}' in interface '{interface_name}' cannot add @Unsafe when overriding a safe method"
                            ),
                            own_signature.span,
                            "inherited method declared here",
                            inherited_signature.span,
                        );
                    }
                }
            }
        }

        let mut inherited: Vec<(String, FunctionId)> = Vec::new();
        let mut reported: Vec<String> = Vec::new();
        for parent in self.types[index].extends.clone() {
            for ancestor in self.interface_ancestors(parent) {
                let functions = self.hir.types[ancestor.raw() as usize].functions.clone();
                for function_id in functions {
                    let Some(function) = self.hir.function(function_id) else {
                        continue;
                    };
                    if function.is_constructor
                        || self.types[index].methods.contains_key(&function.name)
                    {
                        continue;
                    }
                    if let Some((_, existing)) = inherited
                        .iter()
                        .find(|(existing_name, _)| *existing_name == function.name)
                    {
                        let (Some(existing_signature), Some(new_signature)) = (
                            self.function_signature(*existing),
                            self.function_signature(function_id),
                        ) else {
                            continue;
                        };
                        if !self.signatures_match(&existing_signature, &new_signature)
                            && !reported.contains(&function.name)
                        {
                            reported.push(function.name.clone());
                            self.error(
                                "TGL-E2020",
                                format!(
                                    "interface '{interface_name}' inherits conflicting declarations of method '{}'",
                                    function.name
                                ),
                                declaration_span,
                            );
                        }
                    } else {
                        inherited.push((function.name.clone(), function_id));
                    }
                }
            }
        }
    }

    fn check_implicit_super_constructor(&mut self, class_id: TypeDefId, span: SourceSpan) {
        let Some(parent) = self.types[class_id.raw() as usize].extends.first().copied() else {
            return;
        };
        let class_name = self.types[class_id.raw() as usize].name.clone();
        let parent_name = self.types[parent.raw() as usize].name.clone();
        let Some(constructor) = self.types[parent.raw() as usize].constructor else {
            return;
        };
        let Some(signature) = self.function_signature(constructor) else {
            return;
        };
        if !signature.parameters.is_empty() {
            self.error(
                "TGL-E2020",
                format!(
                    "superclass '{parent_name}' of '{class_name}' has no no-argument constructor; add an explicit super(...) call"
                ),
                span,
            );
            return;
        }
        if !self.constructor_accessible(class_id, signature.owner, signature.visibility) {
            self.error_related(
                "TGL-E2019",
                format!(
                    "constructor of superclass '{parent_name}' is not accessible from '{class_name}'"
                ),
                span,
                "constructor declared here",
                signature.span,
            );
        }
    }

    fn constructor_accessible(
        &self,
        accessing_class: TypeDefId,
        owner: TypeDefId,
        visibility: MemberVisibility,
    ) -> bool {
        match visibility {
            MemberVisibility::Public => true,
            MemberVisibility::Private => false,
            MemberVisibility::Module => self.module_of(accessing_class) == self.module_of(owner),
            MemberVisibility::Protected => {
                self.module_of(accessing_class) == self.module_of(owner)
                    || self.is_subclass(accessing_class, owner)
            }
        }
    }

    fn register_members(&mut self, units: &[CompilationUnit]) {
        for (module_index, ast) in units.iter().enumerate() {
            for (declaration_index, declaration) in ast.declarations.iter().enumerate() {
                let owner = self.type_ids_by_module[module_index][declaration_index];
                let type_index = owner.raw() as usize;
                let owner_name = declaration.name.name.clone();
                let kind = declaration.kind;
                let type_params = self.types[type_index].type_params.clone();
                let mut slots = Vec::with_capacity(declaration.members.len());
                let mut saw_abstract_method = false;

                for member in &declaration.members {
                    match member {
                        Member::Field(field) => {
                            if kind == TypeDeclKind::Struct
                                && field.modifiers.contains(&Modifier::Static)
                            {
                                self.error(
                                    "TGL-E2004",
                                    format!("struct field '{}' cannot be static", field.name.name),
                                    field.name.span,
                                );
                            }
                            let slot = self.register_field(
                                type_index,
                                owner,
                                &owner_name,
                                field,
                                &type_params,
                            );
                            slots.push(MemberSlot::Field(slot));
                        }
                        Member::Constructor(constructor) => {
                            self.check_annotations(&constructor.annotations);
                            let id = self.register_constructor(
                                type_index,
                                owner,
                                &owner_name,
                                kind,
                                constructor,
                                &type_params,
                            );
                            slots.push(MemberSlot::Function(id));
                        }
                        Member::Method(method) => {
                            let (id, is_abstract) =
                                self.register_method(type_index, owner, kind, method, &type_params);
                            if is_abstract && kind == TypeDeclKind::Class {
                                saw_abstract_method = true;
                            }
                            slots.push(MemberSlot::Function(id));
                        }
                    }
                }

                self.types[type_index].members = slots;
                if saw_abstract_method && !self.types[type_index].is_abstract {
                    self.error(
                        "TGL-E2004",
                        format!(
                            "class '{owner_name}' declares abstract methods and must be declared abstract"
                        ),
                        declaration.name.span,
                    );
                }
            }
        }
    }

    fn register_field(
        &mut self,
        type_index: usize,
        owner: TypeDefId,
        owner_name: &str,
        field: &FieldDecl,
        type_params: &[String],
    ) -> FieldId {
        let field_id = FieldId::new(self.next_field);
        self.next_field += 1;
        let extern_symbol = self.check_field_annotations(field);

        if self.types[type_index].kind == TypeDeclKind::Interface {
            self.error(
                "TGL-E2004",
                format!(
                    "interface '{owner_name}' cannot declare field '{}'",
                    field.name.name
                ),
                field.name.span,
            );
        }
        let module = self.types[type_index].module;
        let mut ty = self.resolve_type(module, &field.ty, type_params);
        if is_void_type(&ty) {
            self.error(
                "TGL-E2005",
                format!("field '{}' cannot have type void", field.name.name),
                field.ty.span,
            );
            ty = Type::error();
        }
        if field.modifiers.contains(&Modifier::Abstract) {
            self.error(
                "TGL-E2004",
                format!("field '{}' cannot be abstract", field.name.name),
                field.name.span,
            );
        }
        if let Some(existing) = self.types[type_index].fields.get(&field.name.name).copied() {
            let first_span = self
                .field_info(existing)
                .map_or(field.name.span, |info| info.span);
            self.error_related(
                "TGL-E2003",
                format!("duplicate field '{}'", field.name.name),
                field.name.span,
                "first declared here",
                first_span,
            );
        } else {
            self.types[type_index]
                .fields
                .insert(field.name.name.clone(), field_id);
        }

        let is_static = field.modifiers.contains(&Modifier::Static);
        let is_final = field.modifiers.contains(&Modifier::Final);
        if extern_symbol.is_some() {
            if self.types[type_index].kind != TypeDeclKind::Class {
                self.error(
                    "TGL-E2034",
                    format!(
                        "extern field '{}' must be declared in a class",
                        field.name.name
                    ),
                    field.name.span,
                );
            }
            if !is_static {
                self.error(
                    "TGL-E2034",
                    format!("extern field '{}' must be static", field.name.name),
                    field.name.span,
                );
            }
            if field.initializer.is_some() {
                self.error(
                    "TGL-E2034",
                    format!(
                        "extern field '{}' cannot have an initializer",
                        field.name.name
                    ),
                    field.span,
                );
            }
            if !ty.is_error() && !is_c_abi_type(&ty) {
                self.error(
                    "TGL-E2034",
                    format!(
                        "extern field '{}' cannot have type '{ty}': only C ABI-compatible types are allowed",
                        field.name.name
                    ),
                    field.ty.span,
                );
            }
        }
        let visibility = self.resolve_member_visibility(
            &field.modifiers,
            &format!("field '{}'", field.name.name),
            field.name.span,
        );
        self.hir.types[type_index].fields.push(HirField {
            id: field_id,
            owner,
            name: field.name.name.clone(),
            ty,
            visibility,
            is_static,
            is_final,
            extern_symbol,
            initializer: None,
            span: field.span,
        });
        field_id
    }

    fn register_constructor(
        &mut self,
        type_index: usize,
        owner: TypeDefId,
        owner_name: &str,
        kind: TypeDeclKind,
        constructor: &ConstructorDecl,
        type_params: &[String],
    ) -> FunctionId {
        let function_id = FunctionId::new(self.next_function);
        self.next_function += 1;

        if kind != TypeDeclKind::Class {
            self.error(
                "TGL-E2004",
                format!(
                    "constructor '{}' is only allowed in a class",
                    constructor.name.name
                ),
                constructor.name.span,
            );
        }
        if constructor.name.name != owner_name {
            self.error(
                "TGL-E2004",
                format!(
                    "constructor name '{}' must match enclosing type '{owner_name}'",
                    constructor.name.name
                ),
                constructor.name.span,
            );
        }
        if let Some(modifier) = constructor.modifiers.iter().find(|modifier| {
            matches!(
                modifier,
                Modifier::Static | Modifier::Abstract | Modifier::Final
            )
        }) {
            self.error(
                "TGL-E2004",
                format!("constructor cannot be '{}'", modifier.keyword()),
                constructor.name.span,
            );
        }
        if constructor.body.is_none() {
            self.error(
                "TGL-E2004",
                format!("constructor '{}' requires a body", constructor.name.name),
                constructor.span,
            );
        }

        let module = self.types[type_index].module;
        let parameters = self.register_parameters(module, &constructor.parameters, type_params);
        if let Some(first) = self.types[type_index].constructor {
            let first_span = self
                .hir
                .function(first)
                .map_or(constructor.span, |function| function.span);
            self.error_related(
                "TGL-E2003",
                format!(
                    "duplicate constructor for type '{owner_name}'; constructor overloading is not supported yet"
                ),
                constructor.name.span,
                "first constructor declared here",
                first_span,
            );
        } else {
            self.types[type_index].constructor = Some(function_id);
        }

        let visibility = self.resolve_member_visibility(
            &constructor.modifiers,
            &format!("constructor '{}'", constructor.name.name),
            constructor.name.span,
        );
        self.hir.functions.push(HirFunction {
            id: function_id,
            owner,
            name: constructor.name.name.clone(),
            is_constructor: true,
            visibility,
            is_static: false,
            is_abstract: false,
            is_no_heap: false,
            is_unsafe: false,
            extern_symbol: None,
            is_destructor: false,
            parameters,
            return_type: Type::primitive(PrimitiveType::Void),
            body: None,
            span: constructor.span,
        });
        self.hir.types[type_index].functions.push(function_id);
        function_id
    }

    fn register_method(
        &mut self,
        type_index: usize,
        owner: TypeDefId,
        kind: TypeDeclKind,
        method: &MethodDecl,
        type_params: &[String],
    ) -> (FunctionId, bool) {
        let function_id = FunctionId::new(self.next_function);
        self.next_function += 1;

        let is_static = method.modifiers.contains(&Modifier::Static);
        let is_abstract =
            kind == TypeDeclKind::Interface || method.modifiers.contains(&Modifier::Abstract);
        let is_final = method.modifiers.contains(&Modifier::Final);
        let annotations = self.check_method_annotations(&method.annotations, method);
        let (is_no_heap, is_unsafe) = (annotations.is_no_heap, annotations.is_unsafe);
        let extern_symbol = annotations.extern_symbol;
        if annotations.is_extern {
            if kind != TypeDeclKind::Class {
                self.error(
                    "TGL-E2034",
                    format!(
                        "@Extern method '{}' must be declared in a class",
                        method.name.name
                    ),
                    method.name.span,
                );
            }
            if !is_static {
                self.error(
                    "TGL-E2034",
                    format!("extern method '{}' must be static", method.name.name),
                    method.name.span,
                );
            }
            if is_abstract {
                self.error(
                    "TGL-E2034",
                    format!("extern method '{}' cannot be abstract", method.name.name),
                    method.name.span,
                );
            }
            if method.body.is_some() {
                self.error(
                    "TGL-E2034",
                    format!("extern method '{}' cannot have a body", method.name.name),
                    method.span,
                );
            }
        }

        if is_final && kind == TypeDeclKind::Interface {
            self.error(
                "TGL-E2004",
                format!(
                    "interface method '{}' cannot be declared final",
                    method.name.name
                ),
                method.name.span,
            );
        }
        if is_final && is_abstract && kind == TypeDeclKind::Class {
            self.error(
                "TGL-E2004",
                format!(
                    "abstract method '{}' cannot be declared final",
                    method.name.name
                ),
                method.name.span,
            );
        }
        if is_abstract && is_static {
            self.error(
                "TGL-E2004",
                format!("abstract method '{}' cannot be static", method.name.name),
                method.name.span,
            );
        }
        if is_abstract && method.body.is_some() {
            let message = if kind == TypeDeclKind::Interface {
                format!(
                    "interface method '{}' cannot have a body in the initial typed subset",
                    method.name.name
                )
            } else {
                format!("abstract method '{}' cannot have a body", method.name.name)
            };
            self.error("TGL-E2004", message, method.span);
        }
        if kind == TypeDeclKind::Class
            && !is_abstract
            && method.body.is_none()
            && !annotations.is_extern
        {
            self.error(
                "TGL-E2004",
                format!("method '{}' requires a body", method.name.name),
                method.span,
            );
        }

        let module = self.types[type_index].module;
        let return_type = self.resolve_type(module, &method.return_type, type_params);
        let parameters = self.register_parameters(module, &method.parameters, type_params);
        if annotations.is_extern {
            self.check_extern_signature(&method.name.name, &parameters, &return_type, method.span);
        }
        let is_destructor = method.name.name == "drop";
        if is_destructor {
            if kind != TypeDeclKind::Class {
                let label = match kind {
                    TypeDeclKind::Interface => "interface",
                    TypeDeclKind::Struct => "struct",
                    TypeDeclKind::Enum => "enum",
                    TypeDeclKind::Class => "class",
                };
                self.error(
                    "TGL-E2031",
                    format!("destructor 'drop' is only allowed in a class, not in {label}"),
                    method.name.span,
                );
            } else {
                if is_static {
                    self.error(
                        "TGL-E2031",
                        "destructor 'drop' cannot be static".to_owned(),
                        method.name.span,
                    );
                }
                if is_abstract || method.body.is_none() {
                    self.error(
                        "TGL-E2031",
                        "destructor 'drop' requires a body".to_owned(),
                        method.name.span,
                    );
                }
                if !parameters.is_empty() {
                    self.error(
                        "TGL-E2031",
                        "destructor 'drop' cannot declare parameters".to_owned(),
                        method.name.span,
                    );
                }
                if !is_void_type(&return_type) {
                    self.error(
                        "TGL-E2031",
                        "destructor 'drop' must return void".to_owned(),
                        method.return_type.span,
                    );
                }
                if is_unsafe {
                    self.error(
                        "TGL-E2031",
                        "destructor 'drop' cannot be marked @Unsafe".to_owned(),
                        method.name.span,
                    );
                }
            }
        }

        if let Some(existing) = self.types[type_index]
            .methods
            .get(&method.name.name)
            .copied()
        {
            let first_span = self
                .hir
                .function(existing)
                .map_or(method.name.span, |function| function.span);
            self.error_related(
                "TGL-E2003",
                format!(
                    "duplicate method '{}'; method overloading is not supported yet",
                    method.name.name
                ),
                method.name.span,
                "first method declared here",
                first_span,
            );
        } else {
            self.types[type_index]
                .methods
                .insert(method.name.name.clone(), function_id);
        }

        let mut visibility = self.resolve_member_visibility(
            &method.modifiers,
            &format!("method '{}'", method.name.name),
            method.name.span,
        );
        if kind == TypeDeclKind::Interface {
            if let Some(modifier) = method
                .modifiers
                .iter()
                .find(|modifier| matches!(modifier, Modifier::Private | Modifier::Protected))
            {
                self.error(
                    "TGL-E2004",
                    format!(
                        "interface method '{}' cannot be declared '{}'",
                        method.name.name,
                        modifier.keyword()
                    ),
                    method.name.span,
                );
            }
            visibility = MemberVisibility::Public;
        }
        self.hir.functions.push(HirFunction {
            id: function_id,
            owner,
            name: method.name.name.clone(),
            is_constructor: false,
            visibility,
            is_static,
            is_abstract,
            is_no_heap,
            is_unsafe,
            extern_symbol,
            is_destructor,
            parameters,
            return_type,
            body: None,
            span: method.span,
        });
        self.hir.types[type_index].functions.push(function_id);
        if is_final {
            self.final_methods.insert(function_id);
        }
        (function_id, is_abstract)
    }

    fn register_parameters(
        &mut self,
        module: ModuleId,
        parameters: &[Parameter],
        type_params: &[String],
    ) -> Vec<HirParameter> {
        let mut seen: HashMap<String, SourceSpan> = HashMap::new();
        let mut lowered = Vec::with_capacity(parameters.len());
        for parameter in parameters {
            let mut ty = self.resolve_type(module, &parameter.ty, type_params);
            if is_void_type(&ty) {
                self.error(
                    "TGL-E2005",
                    format!("parameter '{}' cannot have type void", parameter.name.name),
                    parameter.ty.span,
                );
                ty = Type::error();
            }
            if let Some(first_span) = seen.get(&parameter.name.name).copied() {
                self.error_related(
                    "TGL-E2003",
                    format!("duplicate parameter '{}'", parameter.name.name),
                    parameter.name.span,
                    "first declared here",
                    first_span,
                );
            } else {
                seen.insert(parameter.name.name.clone(), parameter.name.span);
            }
            lowered.push(HirParameter {
                local: self.next_local(),
                name: parameter.name.name.clone(),
                ty,
                span: parameter.span,
            });
        }
        lowered
    }

    // ------------------------------------------------------------------
    // Pass C: field initializers and function bodies
    // ------------------------------------------------------------------

    fn lower_bodies(&mut self, units: &[CompilationUnit]) {
        for (module_index, ast) in units.iter().enumerate() {
            for (declaration_index, declaration) in ast.declarations.iter().enumerate() {
                let owner = self.type_ids_by_module[module_index][declaration_index];
                let type_index = owner.raw() as usize;
                let owner_name = self.types[type_index].name.clone();
                let type_params = self.types[type_index].type_params.clone();
                let slots = self.types[type_index].members.clone();

                for (member, slot) in declaration.members.iter().zip(slots) {
                    match (member, slot) {
                        (Member::Field(field_ast), MemberSlot::Field(field_id)) => {
                            self.lower_field_initializer(
                                type_index,
                                owner,
                                &owner_name,
                                &type_params,
                                field_ast,
                                field_id,
                            );
                        }
                        (
                            Member::Constructor(constructor_ast),
                            MemberSlot::Function(function_id),
                        ) => {
                            self.lower_constructor_body(
                                owner,
                                &owner_name,
                                &type_params,
                                constructor_ast,
                                function_id,
                            );
                        }
                        (Member::Method(method_ast), MemberSlot::Function(function_id)) => {
                            self.lower_method_body(
                                owner,
                                &owner_name,
                                &type_params,
                                method_ast,
                                function_id,
                            );
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    fn lower_field_initializer(
        &mut self,
        type_index: usize,
        owner: TypeDefId,
        owner_name: &str,
        type_params: &[String],
        field_ast: &FieldDecl,
        field_id: FieldId,
    ) {
        let Some(initializer_ast) = &field_ast.initializer else {
            return;
        };
        let Some(info) = self.field_info(field_id) else {
            return;
        };
        let mut ctx = FnContext::new(
            owner,
            owner_name.to_owned(),
            type_params.to_vec(),
            info.is_static,
            false,
            Type::primitive(PrimitiveType::Void),
        );
        let initializer = self.check_value(&mut ctx, initializer_ast);
        self.check_assignable(
            &info.ty,
            &initializer.ty,
            initializer_ast.span,
            &format!("cannot initialize field '{}'", field_ast.name.name),
        );
        if let Some(field) = self.hir.types[type_index]
            .fields
            .iter_mut()
            .find(|field| field.id == field_id)
        {
            field.initializer = Some(initializer);
        }
    }

    fn lower_constructor_body(
        &mut self,
        owner: TypeDefId,
        owner_name: &str,
        type_params: &[String],
        constructor_ast: &ConstructorDecl,
        function_id: FunctionId,
    ) {
        let Some(body_ast) = &constructor_ast.body else {
            return;
        };
        let parameters = self.hir_parameters(function_id);
        let mut ctx = FnContext::new(
            owner,
            owner_name.to_owned(),
            type_params.to_vec(),
            false,
            true,
            Type::primitive(PrimitiveType::Void),
        );
        for parameter in parameters {
            ctx.declare_parameter(
                parameter.local,
                parameter.name,
                parameter.ty,
                parameter.span,
            );
        }
        let body = self.check_block(&mut ctx, body_ast, false);
        let has_super_call = body.statements.iter().any(|statement| {
            matches!(
                statement,
                HirStatement::Expression { expression, .. }
                    if matches!(expression.kind, HirExprKind::SuperCall { .. })
            )
        });
        if !has_super_call {
            self.check_implicit_super_constructor(owner, constructor_ast.span);
        }
        if let Some(function) = self.hir.functions.get_mut(function_id.raw() as usize) {
            function.body = Some(body);
        }
    }

    fn lower_method_body(
        &mut self,
        owner: TypeDefId,
        owner_name: &str,
        type_params: &[String],
        method_ast: &MethodDecl,
        function_id: FunctionId,
    ) {
        let Some(signature) = self.function_signature(function_id) else {
            return;
        };
        if signature.is_abstract {
            return;
        }
        let Some(body_ast) = &method_ast.body else {
            return;
        };
        let parameters = self.hir_parameters(function_id);
        let mut ctx = FnContext::new(
            owner,
            owner_name.to_owned(),
            type_params.to_vec(),
            signature.is_static,
            false,
            signature.return_type.clone(),
        );
        ctx.is_unsafe = signature.is_unsafe;
        for parameter in parameters {
            ctx.declare_parameter(
                parameter.local,
                parameter.name,
                parameter.ty,
                parameter.span,
            );
        }
        let body = self.check_block(&mut ctx, body_ast, false);
        if !is_void_type(&signature.return_type)
            && !signature.return_type.is_error()
            && !block_returns(&body)
        {
            self.error(
                "TGL-E2011",
                format!(
                    "missing return statement in method '{}'",
                    method_ast.name.name
                ),
                method_ast.span,
            );
        }
        if let Some(function) = self.hir.functions.get_mut(function_id.raw() as usize) {
            function.body = Some(body);
        }
    }

    // ------------------------------------------------------------------
    // Type resolution
    // ------------------------------------------------------------------

    fn resolve_type(&mut self, module: ModuleId, ty: &TypeRef, type_params: &[String]) -> Type {
        match &ty.kind {
            TypeRefKind::Primitive(primitive) => {
                if ty.nullable {
                    self.error(
                        "TGL-E2005",
                        format!(
                            "primitive type '{}' cannot be nullable",
                            primitive.keyword()
                        ),
                        ty.span,
                    );
                }
                if *primitive == PrimitiveType::Void && ty.array_dimensions > 0 {
                    self.error(
                        "TGL-E2005",
                        "array of void is not allowed".to_owned(),
                        ty.span,
                    );
                    return Type::error();
                }
                Type {
                    kind: TypeKind::Primitive(*primitive),
                    nullable: false,
                    array_dimensions: ty.array_dimensions,
                }
            }
            TypeRefKind::Named(named) => {
                let name_text = qualified_name(&named.name);
                if let Some(argument_type) = named.type_arguments.first() {
                    self.error(
                        "TGL-E2002",
                        format!("generic type arguments on '{name_text}' are not supported yet"),
                        argument_type.span,
                    );
                }
                if named.name.segments.len() != 1 {
                    let Some(id) = self.qualified_types.get(&name_text).copied() else {
                        self.error(
                            "TGL-E2001",
                            format!("unresolved type '{name_text}'"),
                            named.name.span,
                        );
                        return Type::error();
                    };
                    if !self.require_accessible_type(module, id, named.name.span) {
                        return Type::error();
                    }
                    let name = self.hir.types[id.raw() as usize].name.clone();
                    return Type {
                        kind: TypeKind::Named {
                            definition: Some(id),
                            name,
                            arguments: Vec::new(),
                        },
                        nullable: ty.nullable,
                        array_dimensions: ty.array_dimensions,
                    };
                }
                let name = named
                    .name
                    .segments
                    .first()
                    .map_or(String::new(), |segment| segment.name.clone());
                if type_params.contains(&name) {
                    return Type::error();
                }
                let definition = if let Some(id) = self.lookup_type_name(module, &name) {
                    if !self.is_imported_binding(module, &name, id)
                        && !self.require_accessible_type(module, id, named.name.span)
                    {
                        return Type::error();
                    }
                    Some(id)
                } else if name == "String" {
                    None
                } else {
                    self.error(
                        "TGL-E2001",
                        format!("unresolved type '{name}'"),
                        named.name.span,
                    );
                    return Type::error();
                };
                Type {
                    kind: TypeKind::Named {
                        definition,
                        name,
                        arguments: Vec::new(),
                    },
                    nullable: ty.nullable,
                    array_dimensions: ty.array_dimensions,
                }
            }
            TypeRefKind::Pointer { is_const, target } => {
                if ty.nullable {
                    self.error(
                        "TGL-E2005",
                        "pointer types cannot be marked nullable; raw pointers can hold null"
                            .to_owned(),
                        ty.span,
                    );
                }
                if ty.array_dimensions > 0 {
                    self.error(
                        "TGL-E2005",
                        "arrays of raw pointers are not supported yet".to_owned(),
                        ty.span,
                    );
                    return Type::error();
                }
                if target.nullable {
                    self.error(
                        "TGL-E2005",
                        "pointer target type cannot be nullable; null is a pointer value"
                            .to_owned(),
                        target.span,
                    );
                    return Type::error();
                }
                if target.array_dimensions > 0 {
                    self.error(
                        "TGL-E2005",
                        "pointer target type cannot be an array".to_owned(),
                        target.span,
                    );
                    return Type::error();
                }
                let target_type = self.resolve_type(module, target, type_params);
                if target_type.is_error() {
                    return Type::error();
                }
                // `ptr<void>` / `ptr<const void>` are opaque C `void*` pointers:
                // copyable, comparable, castable, and passable across FFI, but
                // not dereferenceable, indexable, or usable in pointer
                // arithmetic (ADR 0034).
                Type::pointer(target_type, *is_const)
            }
        }
    }

    fn lookup_type_name(&self, module: ModuleId, name: &str) -> Option<TypeDefId> {
        let index = module.raw() as usize;
        if let Some(id) = self
            .type_names_by_module
            .get(index)
            .and_then(|names| names.get(name))
        {
            return Some(*id);
        }
        if let Some(binding) = self
            .imports_by_module
            .get(index)
            .and_then(|imports| imports.get(name))
        {
            return Some(binding.type_id);
        }
        let qualified = match self.hir.modules.get(index).and_then(|m| m.package.as_ref()) {
            Some(package) => format!("{package}.{name}"),
            None => name.to_owned(),
        };
        self.qualified_types.get(&qualified).copied()
    }

    fn is_imported_binding(&self, module: ModuleId, name: &str, type_id: TypeDefId) -> bool {
        self.imports_by_module
            .get(module.raw() as usize)
            .and_then(|imports| imports.get(name))
            .is_some_and(|binding| binding.type_id == type_id)
    }

    /// Reports `TGL-E2018` and returns `false` when `type_id` is declared in
    /// another module and is not `public`.
    fn require_accessible_type(
        &mut self,
        module: ModuleId,
        type_id: TypeDefId,
        span: SourceSpan,
    ) -> bool {
        let (owner_module, is_public, name) = {
            let info = &self.types[type_id.raw() as usize];
            (info.module, info.is_public, info.name.clone())
        };
        if owner_module == module || is_public {
            return true;
        }
        self.error(
            "TGL-E2018",
            format!("type '{name}' is not public and cannot be referenced from another module"),
            span,
        );
        false
    }

    fn resolve_member_visibility(
        &mut self,
        modifiers: &[Modifier],
        description: &str,
        span: SourceSpan,
    ) -> MemberVisibility {
        let access_modifiers: Vec<Modifier> = modifiers
            .iter()
            .copied()
            .filter(|modifier| {
                matches!(
                    modifier,
                    Modifier::Public | Modifier::Private | Modifier::Protected
                )
            })
            .collect();
        if access_modifiers.len() > 1 {
            self.error(
                "TGL-E2004",
                format!(
                    "{description} has conflicting access modifiers {}",
                    quoted_modifiers(&access_modifiers)
                ),
                span,
            );
        }
        match access_modifiers.first() {
            Some(Modifier::Public) => MemberVisibility::Public,
            Some(Modifier::Private) => MemberVisibility::Private,
            Some(Modifier::Protected) => MemberVisibility::Protected,
            _ => MemberVisibility::Module,
        }
    }

    /// Reports `TGL-E2019` and returns `false` when `ctx` cannot access the
    /// referenced member.
    fn require_accessible_member(&mut self, ctx: &FnContext, member: MemberAccess<'_>) -> bool {
        let owner = member.owner;
        if ctx.owner == owner {
            return true;
        }
        let owner_module = self.module_of(owner);
        let accessing_module = self.module_of(ctx.owner);
        if owner_module != accessing_module && !self.types[owner.raw() as usize].is_public {
            // `TGL-E2018` already reports the inaccessible owning type.
            return false;
        }
        let allowed = match member.visibility {
            MemberVisibility::Public => true,
            MemberVisibility::Private => false,
            MemberVisibility::Module => owner_module == accessing_module,
            MemberVisibility::Protected => {
                owner_module == accessing_module || self.is_subclass(ctx.owner, owner)
            }
        };
        if allowed {
            return true;
        }
        let owner_name = &self.types[owner.raw() as usize].name;
        let kind = member.kind;
        let name = member.name;
        let message = match member.visibility {
            MemberVisibility::Private => format!(
                "{kind} '{name}' is private and cannot be accessed outside type '{owner_name}'"
            ),
            MemberVisibility::Protected => format!(
                "{kind} '{name}' is protected and cannot be accessed outside its declaring type, subclasses, or module"
            ),
            MemberVisibility::Module => {
                format!("{kind} '{name}' is not public and cannot be accessed from another module")
            }
            MemberVisibility::Public => unreachable!("public members are always accessible"),
        };
        self.error_related(
            "TGL-E2019",
            message,
            member.span,
            "declared here",
            member.declaration_span,
        );
        false
    }

    fn module_of(&self, owner: TypeDefId) -> ModuleId {
        self.types
            .get(owner.raw() as usize)
            .map_or(ModuleId::new(0), |info| info.module)
    }

    // ------------------------------------------------------------------
    // Statement checking
    // ------------------------------------------------------------------

    fn check_block(&mut self, ctx: &mut FnContext, block: &Block, new_scope: bool) -> HirBlock {
        if new_scope {
            ctx.scopes.push(HashMap::new());
        }
        let mut statements = Vec::with_capacity(block.statements.len());
        for (index, statement) in block.statements.iter().enumerate() {
            ctx.super_call_allowed = !new_scope
                && ctx.is_constructor
                && index == 0
                && matches!(statement, Statement::Expression { .. });
            statements.push(self.check_statement(ctx, statement));
        }
        ctx.super_call_allowed = false;
        if new_scope {
            ctx.scopes.pop();
        }
        HirBlock {
            statements,
            span: block.span,
        }
    }

    fn check_scoped_statement(
        &mut self,
        ctx: &mut FnContext,
        statement: &Statement,
    ) -> HirStatement {
        ctx.scopes.push(HashMap::new());
        let lowered = self.check_statement(ctx, statement);
        ctx.scopes.pop();
        lowered
    }

    fn check_statement(&mut self, ctx: &mut FnContext, statement: &Statement) -> HirStatement {
        match statement {
            Statement::Block(block) => HirStatement::Block(self.check_block(ctx, block, true)),
            Statement::LocalVar(local) => self.check_local_var(ctx, local),
            Statement::Borrow(borrow) => self.check_borrow_decl(ctx, borrow),
            Statement::Expression { expression, span } => {
                let lowered = self.check_expr(ctx, expression);
                HirStatement::Expression {
                    expression: lowered,
                    span: *span,
                }
            }
            Statement::Return { value, span } => self.check_return(ctx, value.as_ref(), *span),
            Statement::If {
                condition,
                then_branch,
                else_branch,
                span,
            } => {
                let condition = self.check_condition(ctx, condition);
                let then_branch = self.check_scoped_statement(ctx, then_branch);
                let else_branch = else_branch
                    .as_ref()
                    .map(|branch| Box::new(self.check_scoped_statement(ctx, branch)));
                HirStatement::If {
                    condition,
                    then_branch: Box::new(then_branch),
                    else_branch,
                    span: *span,
                }
            }
            Statement::While {
                condition,
                body,
                span,
            } => {
                let condition = self.check_condition(ctx, condition);
                ctx.loop_depth += 1;
                let body = self.check_scoped_statement(ctx, body);
                ctx.loop_depth = ctx.loop_depth.saturating_sub(1);
                HirStatement::While {
                    condition,
                    body: Box::new(body),
                    span: *span,
                }
            }
            Statement::Break { span } => {
                if ctx.loop_depth == 0 {
                    self.error(
                        "TGL-E2011",
                        "'break' is only allowed inside a loop".to_owned(),
                        *span,
                    );
                }
                HirStatement::Break { span: *span }
            }
            Statement::Continue { span } => {
                if ctx.loop_depth == 0 {
                    self.error(
                        "TGL-E2011",
                        "'continue' is only allowed inside a loop".to_owned(),
                        *span,
                    );
                }
                HirStatement::Continue { span: *span }
            }
            Statement::Empty { span } => HirStatement::Empty { span: *span },
            Statement::Unsafe { block, span } => {
                ctx.unsafe_depth += 1;
                let lowered = self.check_block(ctx, block, true);
                ctx.unsafe_depth -= 1;
                HirStatement::Unsafe {
                    block: lowered,
                    span: *span,
                }
            }
        }
    }

    fn check_local_var(&mut self, ctx: &mut FnContext, local: &LocalVarDecl) -> HirStatement {
        let initializer = local
            .initializer
            .as_ref()
            .map(|initializer| self.check_value(ctx, initializer));
        if let Some(initial) = &initializer {
            self.reject_ephemeral_upgrade(initial, "an initializer");
        }

        let has_explicit_type = local.ty.is_some();
        let ty = match &local.ty {
            Some(type_ref) => {
                let module = self.module_of(ctx.owner);
                let mut resolved = self.resolve_type(module, type_ref, &ctx.type_params);
                if is_void_type(&resolved) {
                    self.error(
                        "TGL-E2005",
                        format!("variable '{}' cannot have type void", local.name.name),
                        type_ref.span,
                    );
                    resolved = Type::error();
                }
                resolved
            }
            None => match &initializer {
                Some(initial) => {
                    if initial.ty.is_error() {
                        Type::error()
                    } else if matches!(initial.ty.kind, TypeKind::Null) {
                        self.error(
                            "TGL-E2009",
                            format!("cannot infer a type for '{}' from null", local.name.name),
                            local.name.span,
                        );
                        Type::error()
                    } else {
                        initial.ty.clone()
                    }
                }
                None => {
                    self.error(
                        "TGL-E2009",
                        format!(
                            "cannot infer a type for '{}' without an initializer",
                            local.name.name
                        ),
                        local.span,
                    );
                    Type::error()
                }
            },
        };

        if has_explicit_type {
            match (&initializer, &local.initializer) {
                (Some(initial), Some(initial_ast)) => {
                    self.check_assignable(
                        &ty,
                        &initial.ty,
                        initial_ast.span,
                        &format!("cannot initialize '{}'", local.name.name),
                    );
                }
                (None, _) if local.is_final => {
                    self.error(
                        "TGL-E2009",
                        format!(
                            "final local variable '{}' must be initialized",
                            local.name.name
                        ),
                        local.span,
                    );
                }
                _ => {}
            }
        }

        if let Some(ownership) = local.ownership {
            if local.storage.is_some() {
                self.error(
                    "TGL-E2032",
                    format!(
                        "'{}' ownership cannot be combined with a storage modifier",
                        ownership.keyword()
                    ),
                    local.span,
                );
            }
            if !ty.is_error() && !self.is_shared_class_type(&ty) {
                self.error(
                    "TGL-E2032",
                    format!(
                        "'{}' ownership requires a non-nullable class type, found '{ty}'",
                        ownership.keyword()
                    ),
                    local.span,
                );
            }
            match &initializer {
                None => {
                    self.error(
                        "TGL-E2032",
                        format!(
                            "'{}' binding '{}' requires an initializer",
                            ownership.keyword(),
                            local.name.name
                        ),
                        local.span,
                    );
                }
                Some(initial) => {
                    let allowed = match ownership {
                        OwnershipKind::Shared => {
                            matches!(initial.kind, HirExprKind::New { .. })
                                || matches!(
                                    &initial.kind,
                                    HirExprKind::Local(id)
                                        if self.local_ownership(ctx, *id)
                                            == Some(OwnershipKind::Shared)
                                )
                        }
                        OwnershipKind::Weak => matches!(
                            &initial.kind,
                            HirExprKind::Local(id)
                                if self.local_ownership(ctx, *id) == Some(OwnershipKind::Shared)
                        ),
                    };
                    if !allowed {
                        let requirement = match ownership {
                            OwnershipKind::Shared => "'new ...' or another 'shared' binding",
                            OwnershipKind::Weak => "a 'shared' binding",
                        };
                        self.error(
                            "TGL-E2032",
                            format!(
                                "'{}' binding '{}' requires an initializer of {requirement}",
                                ownership.keyword(),
                                local.name.name
                            ),
                            local.span,
                        );
                    }
                    if ownership == OwnershipKind::Shared {
                        if let HirExprKind::New { type_def, .. } = &initial.kind {
                            if self.class_chain_has_destructor(*type_def) {
                                let name = self.types[type_def.raw() as usize].name.clone();
                                self.error(
                                    "TGL-E2032",
                                    format!(
                                        "class '{name}' has a destructor and cannot be allocated as 'shared' in this subset"
                                    ),
                                    local.span,
                                );
                            }
                        }
                    }
                }
            }
        }

        if let Some(storage) = local.storage {
            if local.ownership.is_none() {
                if !ty.is_error() && !self.is_borrowable_type(&ty) {
                    self.error(
                        "TGL-E2029",
                        format!(
                            "'{}' storage requires a class or interface type, found '{ty}'",
                            storage.keyword()
                        ),
                        local.span,
                    );
                }
                let has_new_initializer = matches!(
                    local
                        .initializer
                        .as_ref()
                        .map(|initializer| &initializer.kind),
                    Some(ExpressionKind::New { .. })
                );
                if !has_new_initializer {
                    self.error(
                        "TGL-E2029",
                        format!(
                            "'{}' storage requires an initializer of the form 'new ...'",
                            storage.keyword()
                        ),
                        local.span,
                    );
                }
            }
        }

        let id = self.next_local();
        if let Some(initial) = &initializer {
            if self.is_local_address_derived(initial) {
                self.local_address_locals.insert(id);
            }
        }
        let binding = LocalBinding {
            id,
            ty: ty.clone(),
            is_final: local.is_final,
            borrow: None,
            ownership: local.ownership,
            span: local.name.span,
        };
        if let Some(existing) = self.lookup_local(ctx, &local.name.name) {
            self.error_related(
                "TGL-E2003",
                format!("duplicate local variable '{}'", local.name.name),
                local.name.span,
                "first declared here",
                existing.span,
            );
        } else if let Some(scope) = ctx.scopes.last_mut() {
            scope.insert(local.name.name.clone(), binding);
        }

        HirStatement::Local {
            local: HirLocal {
                id,
                name: local.name.name.clone(),
                ty,
                is_final: local.is_final,
                storage: local.storage,
                ownership: local.ownership,
                borrow: None,
                span: local.span,
            },
            initializer,
            span: local.span,
        }
    }

    fn check_borrow_decl(&mut self, ctx: &mut FnContext, borrow: &BorrowDecl) -> HirStatement {
        let kind = if borrow.is_mutable {
            BorrowKind::Exclusive
        } else {
            BorrowKind::Shared
        };
        let module = self.module_of(ctx.owner);
        let declared_ty = borrow.ty.as_ref().map(|type_ref| {
            let mut resolved = self.resolve_type(module, type_ref, &ctx.type_params);
            if is_void_type(&resolved) {
                self.error(
                    "TGL-E2005",
                    format!("borrow '{}' cannot have type void", borrow.name.name),
                    type_ref.span,
                );
                resolved = Type::error();
            }
            resolved
        });

        let mut owner: Option<(LocalId, Type)> = None;
        let mut initializer = None;
        match &borrow.initializer.kind {
            ExpressionKind::Identifier(ident) => match self.resolve_name(ctx, &ident.name) {
                ResolvedName::Local(binding) => {
                    if binding.borrow.is_some() {
                        self.error(
                            "TGL-E2026",
                            format!(
                                "cannot borrow '{}' because it is already a borrow binding",
                                ident.name
                            ),
                            ident.span,
                        );
                    } else if binding.ownership.is_some() {
                        self.error(
                            "TGL-E2033",
                            format!(
                                "cannot borrow '{}' because it is a shared or weak reference binding",
                                ident.name
                            ),
                            ident.span,
                        );
                    } else {
                        initializer = Some(HirExpr {
                            ty: binding.ty.clone(),
                            kind: HirExprKind::Local(binding.id),
                            span: borrow.initializer.span,
                        });
                        owner = Some((binding.id, binding.ty));
                    }
                }
                ResolvedName::Field(_) | ResolvedName::Type => {
                    self.error(
                        "TGL-E2026",
                        "borrow initializer must name a local variable".to_owned(),
                        borrow.initializer.span,
                    );
                }
                ResolvedName::Unresolved => {
                    self.error(
                        "TGL-E2007",
                        format!("unresolved name '{}'", ident.name),
                        ident.span,
                    );
                }
            },
            _ => {
                let _ = self.check_value(ctx, &borrow.initializer);
                self.error(
                    "TGL-E2026",
                    "borrow initializer must name a local variable".to_owned(),
                    borrow.initializer.span,
                );
            }
        }

        let ty = match (&declared_ty, &owner) {
            (Some(declared), Some((_, owner_ty))) => {
                if !self.is_borrowable_type(declared) {
                    self.error(
                        "TGL-E2026",
                        format!("borrow requires a class or interface type, found '{declared}'"),
                        borrow.span,
                    );
                }
                if declared != owner_ty {
                    self.error(
                        "TGL-E2006",
                        format!("cannot borrow '{owner_ty}' as '{declared}'"),
                        borrow.span,
                    );
                }
                declared.clone()
            }
            (Some(declared), None) => {
                if !self.is_borrowable_type(declared) {
                    self.error(
                        "TGL-E2026",
                        format!("borrow requires a class or interface type, found '{declared}'"),
                        borrow.span,
                    );
                }
                declared.clone()
            }
            (None, Some((_, owner_ty))) => {
                if !self.is_borrowable_type(owner_ty) {
                    self.error(
                        "TGL-E2026",
                        format!("borrow requires a class or interface type, found '{owner_ty}'"),
                        borrow.span,
                    );
                }
                owner_ty.clone()
            }
            (None, None) => Type::error(),
        };

        let id = self.next_local();
        let binding = LocalBinding {
            id,
            ty: ty.clone(),
            is_final: false,
            borrow: Some(kind),
            ownership: None,
            span: borrow.name.span,
        };
        if let Some(existing) = self.lookup_local(ctx, &borrow.name.name) {
            self.error_related(
                "TGL-E2003",
                format!("duplicate local variable '{}'", borrow.name.name),
                borrow.name.span,
                "first declared here",
                existing.span,
            );
        } else if let Some(scope) = ctx.scopes.last_mut() {
            scope.insert(borrow.name.name.clone(), binding);
        }

        HirStatement::Local {
            local: HirLocal {
                id,
                name: borrow.name.name.clone(),
                ty,
                is_final: false,
                storage: None,
                ownership: None,
                borrow: Some(kind),
                span: borrow.span,
            },
            initializer,
            span: borrow.span,
        }
    }

    fn is_borrowable_type(&self, ty: &Type) -> bool {
        if ty.array_dimensions > 0 || ty.is_error() {
            return ty.is_error();
        }
        let TypeKind::Named {
            definition: Some(id),
            ..
        } = &ty.kind
        else {
            return false;
        };
        matches!(
            self.types[id.raw() as usize].kind,
            TypeDeclKind::Class | TypeDeclKind::Interface
        )
    }

    fn is_shared_class_type(&self, ty: &Type) -> bool {
        if ty.nullable || ty.array_dimensions > 0 || ty.is_error() {
            return ty.is_error();
        }
        let TypeKind::Named {
            definition: Some(id),
            ..
        } = &ty.kind
        else {
            return false;
        };
        self.types[id.raw() as usize].kind == TypeDeclKind::Class
    }

    fn local_ownership(&self, ctx: &FnContext, id: LocalId) -> Option<OwnershipKind> {
        ctx.scopes
            .iter()
            .rev()
            .flat_map(|scope| scope.values())
            .find(|binding| binding.id == id)
            .and_then(|binding| binding.ownership)
    }

    fn class_chain_has_destructor(&self, type_id: TypeDefId) -> bool {
        let mut current = Some(type_id);
        let mut seen = HashSet::new();
        while let Some(id) = current {
            if !seen.insert(id) {
                break;
            }
            let Some(info) = self.types.get(id.raw() as usize) else {
                break;
            };
            if info
                .methods
                .get("drop")
                .and_then(|method| self.hir.function(*method))
                .is_some_and(|function| function.is_destructor)
            {
                return true;
            }
            current = info.extends.first().copied();
        }
        false
    }

    fn check_return(
        &mut self,
        ctx: &mut FnContext,
        value: Option<&Expression>,
        span: SourceSpan,
    ) -> HirStatement {
        let lowered_value = if let Some(expression) = value {
            let lowered = self.check_expr(ctx, expression);
            self.reject_ephemeral_upgrade(&lowered, "a return value");
            self.reject_returned_local_address(&lowered, expression.span);
            if ctx.is_constructor {
                self.error(
                    "TGL-E2011",
                    "constructor cannot return a value".to_owned(),
                    expression.span,
                );
            } else if is_void_type(&ctx.return_type) {
                self.error(
                    "TGL-E2011",
                    "cannot return a value from a void method".to_owned(),
                    expression.span,
                );
            } else if ctx.return_type.is_error() {
                // Signature error already diagnosed; do not cascade.
            } else {
                self.check_assignable(
                    &ctx.return_type,
                    &lowered.ty,
                    expression.span,
                    "returned value has the wrong type",
                );
            }
            Some(lowered)
        } else {
            if !ctx.is_constructor && !is_void_type(&ctx.return_type) && !ctx.return_type.is_error()
            {
                self.error(
                    "TGL-E2011",
                    format!("expected a return value of type '{}'", ctx.return_type),
                    span,
                );
            }
            None
        };
        HirStatement::Return {
            value: lowered_value,
            span,
        }
    }

    // ------------------------------------------------------------------
    // Expression checking
    // ------------------------------------------------------------------

    fn check_expr(&mut self, ctx: &mut FnContext, expression: &Expression) -> HirExpr {
        let span = expression.span;
        match &expression.kind {
            ExpressionKind::Literal(literal) => self.check_literal(literal, span),
            ExpressionKind::Identifier(ident) => self.check_identifier(ctx, ident, span),
            ExpressionKind::This => {
                if ctx.is_static {
                    self.error(
                        "TGL-E2015",
                        "'this' cannot be used from a static context".to_owned(),
                        span,
                    );
                }
                Self::this_expr(ctx, span)
            }
            ExpressionKind::Super => {
                self.error(
                    "TGL-E2020",
                    "'super' can only be used to access superclass members".to_owned(),
                    span,
                );
                HirExpr::error(span)
            }
            ExpressionKind::Parenthesized(inner) => {
                let mut lowered = self.check_expr(ctx, inner);
                lowered.span = span;
                lowered
            }
            ExpressionKind::FieldAccess { receiver, name } => {
                self.check_field_access(ctx, expression, receiver, name)
            }
            ExpressionKind::Call { callee, arguments } => {
                self.check_call(ctx, expression, callee, arguments)
            }
            ExpressionKind::New { ty, arguments } => self.check_new(ctx, expression, ty, arguments),
            ExpressionKind::Unary {
                operator, operand, ..
            } => self.check_unary(ctx, expression, *operator, operand),
            ExpressionKind::Binary {
                left,
                operator,
                right,
            } => self.check_binary(ctx, expression, left, *operator, right),
            ExpressionKind::Assignment {
                target,
                operator,
                value,
            } => self.check_assignment(ctx, expression, target, *operator, value),
            ExpressionKind::Cast {
                expression: inner,
                ty,
            } => self.check_cast(ctx, expression, inner, ty),
            ExpressionKind::Index { target, index } => {
                self.check_index(ctx, expression, target, index, false)
            }
            ExpressionKind::Move(inner) => {
                let lowered = self.check_value(ctx, inner);
                let ty = lowered.ty.clone();
                HirExpr {
                    ty,
                    kind: HirExprKind::Move(Box::new(lowered)),
                    span,
                }
            }
        }
    }

    fn check_literal(&mut self, literal: &Literal, span: SourceSpan) -> HirExpr {
        let ty = match literal {
            Literal::Integer(text) => match integer_literal_type(text) {
                Some(ty) => ty,
                None => {
                    self.error(
                        "TGL-E2013",
                        format!("integer literal '{text}' is out of range for int or long"),
                        span,
                    );
                    Type::error()
                }
            },
            Literal::Float(text) => {
                if text.parse::<f64>().is_ok() {
                    Type::primitive(PrimitiveType::Double)
                } else {
                    self.error(
                        "TGL-E2013",
                        format!("invalid floating-point literal '{text}'"),
                        span,
                    );
                    Type::error()
                }
            }
            Literal::String(_) => Type::external("String"),
            Literal::Char(_) => Type::primitive(PrimitiveType::Char),
            Literal::Boolean(_) => Type::primitive(PrimitiveType::Boolean),
            Literal::Null => Type::null(),
        };
        HirExpr {
            ty,
            kind: HirExprKind::Literal(literal.clone()),
            span,
        }
    }

    fn check_identifier(
        &mut self,
        ctx: &mut FnContext,
        ident: &Ident,
        span: SourceSpan,
    ) -> HirExpr {
        match self.resolve_name(ctx, &ident.name) {
            ResolvedName::Local(binding) => HirExpr {
                ty: binding.ty,
                kind: HirExprKind::Local(binding.id),
                span,
            },
            ResolvedName::Field(field_id) => {
                let Some(info) = self.field_info(field_id) else {
                    return HirExpr::error(span);
                };
                let _ = self.require_accessible_member(
                    ctx,
                    MemberAccess {
                        owner: info.owner,
                        visibility: info.visibility,
                        kind: "field",
                        name: &ident.name,
                        span: ident.span,
                        declaration_span: info.span,
                    },
                );
                self.require_extern_access(ctx, &info, &ident.name, ident.span);
                let receiver = if info.is_static {
                    None
                } else {
                    if ctx.is_static {
                        self.error(
                            "TGL-E2015",
                            format!(
                                "cannot access instance field '{}' from a static context",
                                ident.name
                            ),
                            ident.span,
                        );
                    }
                    Some(Box::new(Self::this_expr(ctx, span)))
                };
                HirExpr {
                    ty: info.ty,
                    kind: HirExprKind::Field {
                        receiver,
                        field: field_id,
                    },
                    span,
                }
            }
            ResolvedName::Type => {
                self.error(
                    "TGL-E2009",
                    format!("type '{}' cannot be used as a value", ident.name),
                    ident.span,
                );
                HirExpr::error(span)
            }
            ResolvedName::Unresolved => {
                self.error(
                    "TGL-E2007",
                    format!("unresolved name '{}'", ident.name),
                    ident.span,
                );
                HirExpr::error(span)
            }
        }
    }

    fn super_type(&mut self, ctx: &FnContext, span: SourceSpan) -> Option<TypeDefId> {
        let owner = ctx.owner;
        if self.types[owner.raw() as usize].kind != TypeDeclKind::Class {
            self.error(
                "TGL-E2020",
                "'super' is only valid inside a class".to_owned(),
                span,
            );
            return None;
        }
        if ctx.is_static {
            self.error(
                "TGL-E2020",
                "'super' cannot be used from a static context".to_owned(),
                span,
            );
            return None;
        }
        match self.types[owner.raw() as usize].extends.first().copied() {
            Some(parent) => Some(parent),
            None => {
                let name = self.types[owner.raw() as usize].name.clone();
                self.error(
                    "TGL-E2020",
                    format!("class '{name}' has no superclass"),
                    span,
                );
                None
            }
        }
    }

    fn super_receiver_expr(&self, parent: TypeDefId, span: SourceSpan) -> HirExpr {
        let name = self.types[parent.raw() as usize].name.clone();
        HirExpr {
            ty: Type::declared(parent, name),
            kind: HirExprKind::Super,
            span,
        }
    }

    fn check_super_field_access(
        &mut self,
        ctx: &mut FnContext,
        expression: &Expression,
        receiver: &Expression,
        name: &Ident,
    ) -> HirExpr {
        let Some(parent) = self.super_type(ctx, receiver.span) else {
            return HirExpr::error(expression.span);
        };
        let parent_name = self.types[parent.raw() as usize].name.clone();
        let Some(field_id) = self.lookup_field(parent, &name.name) else {
            self.error(
                "TGL-E2007",
                format!("superclass '{parent_name}' has no field '{}'", name.name),
                name.span,
            );
            return HirExpr::error(expression.span);
        };
        let Some(info) = self.field_info(field_id) else {
            return HirExpr::error(expression.span);
        };
        let _ = self.require_accessible_member(
            ctx,
            MemberAccess {
                owner: info.owner,
                visibility: info.visibility,
                kind: "field",
                name: &name.name,
                span: name.span,
                declaration_span: info.span,
            },
        );
        self.require_extern_access(ctx, &info, &name.name, name.span);
        let receiver_expr = if info.is_static {
            None
        } else {
            Some(Box::new(self.super_receiver_expr(parent, receiver.span)))
        };
        HirExpr {
            ty: info.ty,
            kind: HirExprKind::Field {
                receiver: receiver_expr,
                field: field_id,
            },
            span: expression.span,
        }
    }

    fn check_super_field_lvalue(
        &mut self,
        ctx: &mut FnContext,
        target: &Expression,
        receiver: &Expression,
        name: &Ident,
    ) -> HirExpr {
        let Some(parent) = self.super_type(ctx, receiver.span) else {
            return HirExpr::error(target.span);
        };
        let parent_name = self.types[parent.raw() as usize].name.clone();
        let Some(field_id) = self.lookup_field(parent, &name.name) else {
            self.error(
                "TGL-E2007",
                format!("superclass '{parent_name}' has no field '{}'", name.name),
                name.span,
            );
            return HirExpr::error(target.span);
        };
        let Some(info) = self.field_info(field_id) else {
            return HirExpr::error(target.span);
        };
        let _ = self.require_accessible_member(
            ctx,
            MemberAccess {
                owner: info.owner,
                visibility: info.visibility,
                kind: "field",
                name: &name.name,
                span: name.span,
                declaration_span: info.span,
            },
        );
        self.require_extern_access(ctx, &info, &name.name, name.span);
        if info.is_final {
            self.error_related(
                "TGL-E2008",
                format!("cannot assign to final field '{}'", name.name),
                name.span,
                "declared here",
                info.span,
            );
        }
        let receiver_expr = if info.is_static {
            None
        } else {
            Some(Box::new(self.super_receiver_expr(parent, receiver.span)))
        };
        HirExpr {
            ty: info.ty,
            kind: HirExprKind::Field {
                receiver: receiver_expr,
                field: field_id,
            },
            span: target.span,
        }
    }

    fn check_super_member_call(
        &mut self,
        ctx: &mut FnContext,
        expression: &Expression,
        receiver: &Expression,
        name: &Ident,
        arguments: &[Expression],
    ) -> HirExpr {
        let Some(parent) = self.super_type(ctx, receiver.span) else {
            let _ = self.check_call_arguments(ctx, arguments, None, expression.span);
            return HirExpr::error(expression.span);
        };
        let parent_name = self.types[parent.raw() as usize].name.clone();
        let Some(method_id) = self.lookup_method_in_chain(parent, &name.name) else {
            self.error(
                "TGL-E2007",
                format!("superclass '{parent_name}' has no method '{}'", name.name),
                name.span,
            );
            let _ = self.check_call_arguments(ctx, arguments, None, expression.span);
            return HirExpr::error(expression.span);
        };
        let Some(signature) = self.function_signature(method_id) else {
            return HirExpr::error(expression.span);
        };
        self.reject_destructor_call(method_id, expression.span);
        let _ = self.require_accessible_member(
            ctx,
            MemberAccess {
                owner: signature.owner,
                visibility: signature.visibility,
                kind: "method",
                name: &name.name,
                span: name.span,
                declaration_span: signature.span,
            },
        );
        if signature.is_abstract {
            self.error(
                "TGL-E2020",
                format!(
                    "cannot call abstract method '{}' through 'super'",
                    name.name
                ),
                receiver.span,
            );
            let _ = self.check_call_arguments(
                ctx,
                arguments,
                Some(&signature.parameters),
                expression.span,
            );
            return HirExpr::error(expression.span);
        }
        let receiver_expr = if signature.is_static {
            None
        } else {
            Some(Box::new(self.super_receiver_expr(parent, receiver.span)))
        };
        let lowered_arguments =
            self.check_call_arguments(ctx, arguments, Some(&signature.parameters), expression.span);
        self.require_unsafe_boundary(ctx, method_id, expression.span);
        HirExpr {
            ty: signature.return_type,
            kind: HirExprKind::Call {
                target: CallTarget::Function(method_id),
                receiver: receiver_expr,
                arguments: lowered_arguments,
            },
            span: expression.span,
        }
    }

    fn check_super_call(
        &mut self,
        ctx: &mut FnContext,
        expression: &Expression,
        arguments: &[Expression],
    ) -> HirExpr {
        let allowed = ctx.super_call_allowed;
        ctx.super_call_allowed = false;
        if !allowed {
            self.error(
                "TGL-E2020",
                "'super(...)' is only allowed as the first statement of a constructor".to_owned(),
                expression.span,
            );
            let _ = self.check_call_arguments(ctx, arguments, None, expression.span);
            return HirExpr::error(expression.span);
        }
        let owner = ctx.owner;
        let Some(parent) = self.types[owner.raw() as usize].extends.first().copied() else {
            let owner_name = self.types[owner.raw() as usize].name.clone();
            self.error(
                "TGL-E2020",
                format!("class '{owner_name}' has no superclass"),
                expression.span,
            );
            let _ = self.check_call_arguments(ctx, arguments, None, expression.span);
            return HirExpr::error(expression.span);
        };
        let parent_name = self.types[parent.raw() as usize].name.clone();
        let constructor = self.types[parent.raw() as usize].constructor;
        let lowered_arguments = if let Some(constructor) = constructor {
            let Some(signature) = self.function_signature(constructor) else {
                return HirExpr::error(expression.span);
            };
            if !self.constructor_accessible(owner, signature.owner, signature.visibility) {
                let owner_name = self.types[owner.raw() as usize].name.clone();
                self.error_related(
                    "TGL-E2019",
                    format!(
                        "constructor of superclass '{parent_name}' is not accessible from '{owner_name}'"
                    ),
                    expression.span,
                    "constructor declared here",
                    signature.span,
                );
            }
            self.check_call_arguments(ctx, arguments, Some(&signature.parameters), expression.span)
        } else {
            let empty: &[Type] = &[];
            self.check_call_arguments(ctx, arguments, Some(empty), expression.span)
        };
        HirExpr {
            ty: Type::primitive(PrimitiveType::Void),
            kind: HirExprKind::SuperCall {
                type_def: parent,
                constructor,
                arguments: lowered_arguments,
            },
            span: expression.span,
        }
    }

    fn check_field_access(
        &mut self,
        ctx: &mut FnContext,
        expression: &Expression,
        receiver: &Expression,
        name: &Ident,
    ) -> HirExpr {
        if matches!(receiver.kind, ExpressionKind::Super) {
            return self.check_super_field_access(ctx, expression, receiver, name);
        }
        if let Some(type_id) = self.type_receiver(ctx, receiver) {
            let type_name = self.types[type_id.raw() as usize].name.clone();
            if self.types[type_id.raw() as usize].kind == TypeDeclKind::Enum {
                let known = self.hir.types[type_id.raw() as usize]
                    .variants
                    .iter()
                    .any(|variant| variant.name == name.name);
                if !known {
                    self.error(
                        "TGL-E2007",
                        format!("enum '{type_name}' has no constant '{}'", name.name),
                        name.span,
                    );
                    return HirExpr::error(expression.span);
                }
                return HirExpr {
                    ty: Type::declared(type_id, type_name),
                    kind: HirExprKind::EnumConstant {
                        type_def: type_id,
                        variant: name.name.clone(),
                    },
                    span: expression.span,
                };
            }
            let Some(field_id) = self.lookup_field(type_id, &name.name) else {
                self.error(
                    "TGL-E2007",
                    format!("type '{type_name}' has no field '{}'", name.name),
                    name.span,
                );
                return HirExpr::error(expression.span);
            };
            let Some(info) = self.field_info(field_id) else {
                return HirExpr::error(expression.span);
            };
            let _ = self.require_accessible_member(
                ctx,
                MemberAccess {
                    owner: info.owner,
                    visibility: info.visibility,
                    kind: "field",
                    name: &name.name,
                    span: name.span,
                    declaration_span: info.span,
                },
            );
            self.require_extern_access(ctx, &info, &name.name, name.span);
            if !info.is_static {
                self.error(
                    "TGL-E2015",
                    format!(
                        "instance field '{}' cannot be accessed through type name '{type_name}'",
                        name.name
                    ),
                    expression.span,
                );
            }
            return HirExpr {
                ty: info.ty,
                kind: HirExprKind::Field {
                    receiver: None,
                    field: field_id,
                },
                span: expression.span,
            };
        }

        let receiver_expr = self.check_value(ctx, receiver);
        let Some(type_id) = self.declared_type_for_member_access(&receiver_expr.ty, receiver.span)
        else {
            return HirExpr::error(expression.span);
        };
        let type_name = self.types[type_id.raw() as usize].name.clone();
        if self.types[type_id.raw() as usize].kind == TypeDeclKind::Enum {
            self.error(
                "TGL-E2009",
                format!(
                    "enum constant '{}' must be accessed through enum type name '{type_name}'",
                    name.name
                ),
                expression.span,
            );
            return HirExpr::error(expression.span);
        }
        let Some(field_id) = self.lookup_field(type_id, &name.name) else {
            self.error(
                "TGL-E2007",
                format!("type '{type_name}' has no field '{}'", name.name),
                name.span,
            );
            return HirExpr::error(expression.span);
        };
        let Some(info) = self.field_info(field_id) else {
            return HirExpr::error(expression.span);
        };
        let _ = self.require_accessible_member(
            ctx,
            MemberAccess {
                owner: info.owner,
                visibility: info.visibility,
                kind: "field",
                name: &name.name,
                span: name.span,
                declaration_span: info.span,
            },
        );
        self.require_extern_access(ctx, &info, &name.name, name.span);
        HirExpr {
            ty: info.ty,
            kind: HirExprKind::Field {
                receiver: Some(Box::new(receiver_expr)),
                field: field_id,
            },
            span: expression.span,
        }
    }

    fn require_unsafe_boundary(&mut self, ctx: &FnContext, target: FunctionId, span: SourceSpan) {
        let Some((name, is_unsafe, declaration_span)) = self
            .hir
            .function(target)
            .map(|function| (function.name.clone(), function.is_unsafe, function.span))
        else {
            return;
        };
        if !is_unsafe || ctx.is_unsafe || ctx.unsafe_depth > 0 {
            return;
        }
        self.error_related(
            "TGL-E2028",
            format!(
                "call to @Unsafe method '{name}' requires an unsafe block or an @Unsafe method"
            ),
            span,
            "@Unsafe method declared here",
            declaration_span,
        );
    }

    fn check_call(
        &mut self,
        ctx: &mut FnContext,
        expression: &Expression,
        callee: &Expression,
        arguments: &[Expression],
    ) -> HirExpr {
        if let Some(builtin) = builtin_call(callee) {
            return self.check_builtin_call(ctx, expression.span, builtin, arguments);
        }
        match &callee.kind {
            ExpressionKind::Identifier(ident) => {
                self.check_unqualified_call(ctx, expression, ident, arguments)
            }
            ExpressionKind::Super => self.check_super_call(ctx, expression, arguments),
            ExpressionKind::FieldAccess { receiver, name } => {
                self.check_member_call(ctx, expression, receiver, name, arguments)
            }
            _ => {
                let _ = self.check_expr(ctx, callee);
                self.error(
                    "TGL-E2009",
                    "expression is not callable".to_owned(),
                    callee.span,
                );
                let _ = self.check_call_arguments(ctx, arguments, None, expression.span);
                HirExpr::error(expression.span)
            }
        }
    }

    fn reject_destructor_call(&mut self, method_id: FunctionId, span: SourceSpan) {
        if self
            .hir
            .function(method_id)
            .is_some_and(|function| function.is_destructor)
        {
            self.error(
                "TGL-E2031",
                "destructor 'drop' is invoked by the compiler and cannot be called directly"
                    .to_owned(),
                span,
            );
        }
    }

    fn check_unqualified_call(
        &mut self,
        ctx: &mut FnContext,
        expression: &Expression,
        ident: &Ident,
        arguments: &[Expression],
    ) -> HirExpr {
        let Some(method_id) = self.lookup_method(ctx.owner, &ident.name) else {
            self.error(
                "TGL-E2007",
                format!("unresolved method '{}'", ident.name),
                ident.span,
            );
            let _ = self.check_call_arguments(ctx, arguments, None, expression.span);
            return HirExpr::error(expression.span);
        };
        let Some(signature) = self.function_signature(method_id) else {
            return HirExpr::error(expression.span);
        };
        self.reject_destructor_call(method_id, expression.span);
        let _ = self.require_accessible_member(
            ctx,
            MemberAccess {
                owner: signature.owner,
                visibility: signature.visibility,
                kind: "method",
                name: &ident.name,
                span: ident.span,
                declaration_span: signature.span,
            },
        );
        let receiver = if signature.is_static {
            None
        } else {
            if ctx.is_static {
                self.error(
                    "TGL-E2015",
                    format!(
                        "cannot call instance method '{}' from a static context",
                        ident.name
                    ),
                    ident.span,
                );
            }
            Some(Box::new(Self::this_expr(ctx, expression.span)))
        };
        let lowered_arguments =
            self.check_call_arguments(ctx, arguments, Some(&signature.parameters), expression.span);
        self.require_unsafe_boundary(ctx, method_id, expression.span);
        HirExpr {
            ty: signature.return_type,
            kind: HirExprKind::Call {
                target: CallTarget::Function(method_id),
                receiver,
                arguments: lowered_arguments,
            },
            span: expression.span,
        }
    }

    fn check_member_call(
        &mut self,
        ctx: &mut FnContext,
        expression: &Expression,
        receiver: &Expression,
        name: &Ident,
        arguments: &[Expression],
    ) -> HirExpr {
        if matches!(receiver.kind, ExpressionKind::Super) {
            return self.check_super_member_call(ctx, expression, receiver, name, arguments);
        }
        if let ExpressionKind::Identifier(ident) = &receiver.kind {
            if let ResolvedName::Local(binding) = self.resolve_name(ctx, &ident.name) {
                if binding.ownership == Some(OwnershipKind::Weak) {
                    if name.name == "upgrade" {
                        if !arguments.is_empty() {
                            self.error(
                                "TGL-E2010",
                                format!("expected 0 arguments, found {}", arguments.len()),
                                expression.span,
                            );
                        }
                        let weak = HirExpr {
                            ty: binding.ty.clone(),
                            kind: HirExprKind::Local(binding.id),
                            span: receiver.span,
                        };
                        return HirExpr {
                            ty: binding.ty.with_nullable(true),
                            kind: HirExprKind::WeakUpgrade {
                                weak: Box::new(weak),
                            },
                            span: expression.span,
                        };
                    }
                    self.error(
                        "TGL-E2033",
                        format!("weak reference '{}' only supports 'upgrade()'", ident.name),
                        name.span,
                    );
                    let _ = self.check_call_arguments(ctx, arguments, None, expression.span);
                    return HirExpr::error(expression.span);
                }
            }
        }
        if let Some(type_id) = self.type_receiver(ctx, receiver) {
            let type_name = self.types[type_id.raw() as usize].name.clone();
            let Some(method_id) = self.lookup_method(type_id, &name.name) else {
                self.error(
                    "TGL-E2007",
                    format!("type '{type_name}' has no method '{}'", name.name),
                    name.span,
                );
                let _ = self.check_call_arguments(ctx, arguments, None, expression.span);
                return HirExpr::error(expression.span);
            };
            let Some(signature) = self.function_signature(method_id) else {
                return HirExpr::error(expression.span);
            };
            self.reject_destructor_call(method_id, expression.span);
            let _ = self.require_accessible_member(
                ctx,
                MemberAccess {
                    owner: signature.owner,
                    visibility: signature.visibility,
                    kind: "method",
                    name: &name.name,
                    span: name.span,
                    declaration_span: signature.span,
                },
            );
            if !signature.is_static {
                self.error(
                    "TGL-E2015",
                    format!(
                        "instance method '{}' cannot be called through type name '{type_name}'",
                        name.name
                    ),
                    expression.span,
                );
            }
            let lowered_arguments = self.check_call_arguments(
                ctx,
                arguments,
                Some(&signature.parameters),
                expression.span,
            );
            self.require_unsafe_boundary(ctx, method_id, expression.span);
            return HirExpr {
                ty: signature.return_type,
                kind: HirExprKind::Call {
                    target: CallTarget::Function(method_id),
                    receiver: None,
                    arguments: lowered_arguments,
                },
                span: expression.span,
            };
        }

        let receiver_expr = self.check_value(ctx, receiver);
        let Some(type_id) = self.declared_type_for_member_access(&receiver_expr.ty, receiver.span)
        else {
            let _ = self.check_call_arguments(ctx, arguments, None, expression.span);
            return HirExpr::error(expression.span);
        };
        let type_name = self.types[type_id.raw() as usize].name.clone();
        let Some(method_id) = self.lookup_method(type_id, &name.name) else {
            self.error(
                "TGL-E2007",
                format!("type '{type_name}' has no method '{}'", name.name),
                name.span,
            );
            let _ = self.check_call_arguments(ctx, arguments, None, expression.span);
            return HirExpr::error(expression.span);
        };
        let Some(signature) = self.function_signature(method_id) else {
            return HirExpr::error(expression.span);
        };
        self.reject_destructor_call(method_id, expression.span);
        let _ = self.require_accessible_member(
            ctx,
            MemberAccess {
                owner: signature.owner,
                visibility: signature.visibility,
                kind: "method",
                name: &name.name,
                span: name.span,
                declaration_span: signature.span,
            },
        );
        let lowered_arguments =
            self.check_call_arguments(ctx, arguments, Some(&signature.parameters), expression.span);
        self.require_unsafe_boundary(ctx, method_id, expression.span);
        HirExpr {
            ty: signature.return_type,
            kind: HirExprKind::Call {
                target: CallTarget::Function(method_id),
                receiver: Some(Box::new(receiver_expr)),
                arguments: lowered_arguments,
            },
            span: expression.span,
        }
    }

    fn check_builtin_call(
        &mut self,
        ctx: &mut FnContext,
        span: SourceSpan,
        builtin: BuiltinFunction,
        arguments_ast: &[Expression],
    ) -> HirExpr {
        let valid_count = match builtin {
            BuiltinFunction::Println => arguments_ast.len() <= 1,
            BuiltinFunction::Print => arguments_ast.len() == 1,
        };
        if !valid_count {
            let expected = match builtin {
                BuiltinFunction::Print => "1",
                BuiltinFunction::Println => "0 or 1",
            };
            self.error(
                "TGL-E2010",
                format!(
                    "System.out.{} expects {expected} argument(s), found {}",
                    builtin.name(),
                    arguments_ast.len()
                ),
                span,
            );
        }
        let mut arguments = Vec::with_capacity(arguments_ast.len());
        for argument in arguments_ast {
            let lowered = self.check_value(ctx, argument);
            self.reject_ephemeral_upgrade(&lowered, "a call argument");
            if !lowered.ty.is_error() && !is_printable(&lowered.ty) {
                self.error(
                    "TGL-E2006",
                    format!(
                        "cannot pass a value of type '{}' to System.out.{}",
                        lowered.ty,
                        builtin.name()
                    ),
                    argument.span,
                );
            }
            arguments.push(lowered);
        }
        HirExpr {
            ty: Type::primitive(PrimitiveType::Void),
            kind: HirExprKind::Call {
                target: CallTarget::Builtin(builtin),
                receiver: None,
                arguments,
            },
            span,
        }
    }

    fn check_call_arguments(
        &mut self,
        ctx: &mut FnContext,
        arguments_ast: &[Expression],
        expected: Option<&[Type]>,
        call_span: SourceSpan,
    ) -> Vec<HirExpr> {
        if let Some(parameters) = expected {
            if arguments_ast.len() != parameters.len() {
                let plural = if parameters.len() == 1 { "" } else { "s" };
                self.error(
                    "TGL-E2010",
                    format!(
                        "expected {} argument{plural}, found {}",
                        parameters.len(),
                        arguments_ast.len()
                    ),
                    call_span,
                );
            }
        }
        let mut arguments = Vec::with_capacity(arguments_ast.len());
        for (index, argument) in arguments_ast.iter().enumerate() {
            let lowered = self.check_value(ctx, argument);
            self.reject_ephemeral_upgrade(&lowered, "a call argument");
            if let Some(parameters) = expected {
                if let Some(parameter_ty) = parameters.get(index) {
                    self.check_assignable(
                        parameter_ty,
                        &lowered.ty,
                        argument.span,
                        &format!("argument {} has the wrong type", index + 1),
                    );
                }
            }
            arguments.push(lowered);
        }
        arguments
    }

    fn check_new(
        &mut self,
        ctx: &mut FnContext,
        expression: &Expression,
        ty_ref: &TypeRef,
        arguments: &[Expression],
    ) -> HirExpr {
        let module = self.module_of(ctx.owner);
        let ty = self.resolve_type(module, ty_ref, &ctx.type_params);
        if ty.is_error() {
            let _ = self.check_call_arguments(ctx, arguments, None, expression.span);
            return HirExpr::error(expression.span);
        }
        if ty.nullable || ty.array_dimensions > 0 {
            self.error(
                "TGL-E2009",
                format!("cannot instantiate type '{ty}'"),
                ty_ref.span,
            );
            let _ = self.check_call_arguments(ctx, arguments, None, expression.span);
            return HirExpr::error(expression.span);
        }
        let Some(type_id) = ty.definition() else {
            self.error(
                "TGL-E2009",
                format!("cannot instantiate type '{ty}'"),
                ty_ref.span,
            );
            let _ = self.check_call_arguments(ctx, arguments, None, expression.span);
            return HirExpr::error(expression.span);
        };
        let index = type_id.raw() as usize;
        let kind = self.types[index].kind;
        let is_abstract = self.types[index].is_abstract;
        let type_name = self.types[index].name.clone();
        if kind != TypeDeclKind::Class || is_abstract {
            let label = match kind {
                TypeDeclKind::Interface => "interface",
                TypeDeclKind::Struct => "struct",
                TypeDeclKind::Enum => "enum",
                TypeDeclKind::Class => "abstract class",
            };
            self.error(
                "TGL-E2009",
                format!("cannot instantiate {label} '{type_name}'"),
                ty_ref.span,
            );
            let _ = self.check_call_arguments(ctx, arguments, None, expression.span);
            return HirExpr::error(expression.span);
        }
        let arguments = if let Some(constructor) = self.types[index].constructor {
            let Some(signature) = self.function_signature(constructor) else {
                return HirExpr::error(expression.span);
            };
            let _ = self.require_accessible_member(
                ctx,
                MemberAccess {
                    owner: signature.owner,
                    visibility: signature.visibility,
                    kind: "constructor",
                    name: &type_name,
                    span: ty_ref.span,
                    declaration_span: signature.span,
                },
            );
            self.check_call_arguments(ctx, arguments, Some(&signature.parameters), expression.span)
        } else {
            let empty: &[Type] = &[];
            self.check_call_arguments(ctx, arguments, Some(empty), expression.span)
        };
        HirExpr {
            ty: Type::declared(type_id, type_name),
            kind: HirExprKind::New {
                type_def: type_id,
                arguments,
            },
            span: expression.span,
        }
    }

    fn check_unary(
        &mut self,
        ctx: &mut FnContext,
        expression: &Expression,
        operator: UnaryOperator,
        operand_ast: &Expression,
    ) -> HirExpr {
        if matches!(
            operator,
            UnaryOperator::AddressOf | UnaryOperator::AddressOfMut
        ) {
            let mutable = operator == UnaryOperator::AddressOfMut;
            let message = if mutable {
                "taking a mutable raw-pointer address with '&mut' requires an unsafe block or an @Unsafe method"
            } else {
                "taking a raw-pointer address with '&' requires an unsafe block or an @Unsafe method"
            };
            if let ExpressionKind::Index { target, index } = &operand_ast.kind {
                self.require_unsafe_context(ctx, message, expression.span);
                return self.check_address_of_index(ctx, expression, target, index, mutable);
            }
            if let ExpressionKind::FieldAccess { receiver, name } = &operand_ast.kind {
                self.require_unsafe_context(ctx, message, expression.span);
                return self.check_address_of_field(
                    ctx,
                    expression,
                    operand_ast,
                    receiver,
                    name,
                    mutable,
                );
            }
            if let ExpressionKind::Unary {
                operator: UnaryOperator::Dereference,
                operand,
            } = &operand_ast.kind
            {
                self.require_unsafe_context(ctx, message, expression.span);
                return self.check_address_of_dereference(ctx, expression, operand, mutable);
            }
        }
        let operand = self.check_value(ctx, operand_ast);
        let ty = if operand.ty.is_error() {
            Type::error()
        } else {
            match operator {
                UnaryOperator::Negate | UnaryOperator::Plus => {
                    if is_numeric_operand(&operand.ty) {
                        operand.ty.clone()
                    } else {
                        self.error(
                            "TGL-E2006",
                            format!(
                                "unary '{}' cannot be applied to type '{}'",
                                operator.symbol(),
                                operand.ty
                            ),
                            expression.span,
                        );
                        Type::error()
                    }
                }
                UnaryOperator::Not => {
                    if is_boolean(&operand.ty) {
                        Type::primitive(PrimitiveType::Boolean)
                    } else {
                        self.error(
                            "TGL-E2006",
                            format!(
                                "operator '!' requires a boolean operand, found '{}'",
                                operand.ty
                            ),
                            expression.span,
                        );
                        Type::error()
                    }
                }
                UnaryOperator::BitNot => {
                    if is_integer_operand(&operand.ty) {
                        operand.ty.clone()
                    } else {
                        self.error(
                            "TGL-E2006",
                            format!(
                                "operator '~' requires an integer operand, found '{}'",
                                operand.ty
                            ),
                            expression.span,
                        );
                        Type::error()
                    }
                }
                UnaryOperator::AddressOf | UnaryOperator::AddressOfMut => {
                    let mutable = operator == UnaryOperator::AddressOfMut;
                    self.require_unsafe_context(
                        ctx,
                        if mutable {
                            "taking a mutable raw-pointer address with '&mut' requires an unsafe block or an @Unsafe method"
                        } else {
                            "taking a raw-pointer address with '&' requires an unsafe block or an @Unsafe method"
                        },
                        expression.span,
                    );
                    self.check_address_of(ctx, &operand, operand_ast, mutable, expression.span)
                }
                UnaryOperator::Dereference => {
                    self.require_unsafe_context(
                        ctx,
                        "dereferencing a raw pointer requires an unsafe block or an @Unsafe method",
                        expression.span,
                    );
                    match &operand.ty.kind {
                        TypeKind::Pointer { target, .. } if is_void_type(target) => {
                            self.error(
                                "TGL-E2034",
                                format!(
                                    "cannot dereference void pointer '{}'; cast it to a typed pointer first",
                                    operand.ty
                                ),
                                expression.span,
                            );
                            Type::error()
                        }
                        TypeKind::Pointer { target, .. } => (**target).clone(),
                        _ => {
                            if !operand.ty.is_error() {
                                self.error(
                                    "TGL-E2034",
                                    format!(
                                        "cannot dereference type '{}'; expected a raw pointer",
                                        operand.ty
                                    ),
                                    expression.span,
                                );
                            }
                            Type::error()
                        }
                    }
                }
            }
        };
        HirExpr {
            ty,
            kind: HirExprKind::Unary {
                operator,
                operand: Box::new(operand),
            },
            span: expression.span,
        }
    }

    fn require_unsafe_context(&mut self, ctx: &FnContext, message: &str, span: SourceSpan) {
        if ctx.is_unsafe || ctx.unsafe_depth > 0 {
            return;
        }
        self.error("TGL-E2028", message.to_owned(), span);
    }

    fn require_extern_access(
        &mut self,
        ctx: &FnContext,
        info: &FieldInfo,
        name: &str,
        span: SourceSpan,
    ) {
        if info.extern_symbol.is_some() {
            self.require_unsafe_context(
                ctx,
                &format!(
                    "accessing extern variable '{name}' requires an unsafe block or an @Unsafe method"
                ),
                span,
            );
        }
    }

    fn check_address_of(
        &mut self,
        ctx: &mut FnContext,
        operand: &HirExpr,
        operand_ast: &Expression,
        mutable: bool,
        span: SourceSpan,
    ) -> Type {
        if operand.ty.is_error() {
            return Type::error();
        }
        let ExpressionKind::Identifier(ident) = &operand_ast.kind else {
            self.error(
                "TGL-E2034",
                "taking an address in this subset requires a local variable".to_owned(),
                span,
            );
            return Type::error();
        };
        match self.resolve_name(ctx, &ident.name) {
            ResolvedName::Local(binding) => {
                if binding.borrow.is_some() {
                    self.error(
                        "TGL-E2034",
                        format!("cannot take the address of borrow binding '{}'", ident.name),
                        span,
                    );
                    return Type::error();
                }
                if binding.ownership.is_some() {
                    self.error(
                        "TGL-E2034",
                        format!(
                            "cannot take the address of shared or weak binding '{}'",
                            ident.name
                        ),
                        span,
                    );
                    return Type::error();
                }
                if mutable && binding.is_final {
                    self.error_related(
                        "TGL-E2008",
                        format!(
                            "cannot take a mutable address of final variable '{}'",
                            ident.name
                        ),
                        span,
                        "declared here",
                        binding.span,
                    );
                }
                Type::pointer(operand.ty.clone(), !mutable)
            }
            ResolvedName::Field(_) => {
                self.error(
                    "TGL-E2034",
                    format!(
                        "taking the address of field '{}' requires an explicit receiver such as 'this.{}'",
                        ident.name, ident.name
                    ),
                    span,
                );
                Type::error()
            }
            _ => {
                self.error(
                    "TGL-E2034",
                    "taking an address in this subset requires a local variable".to_owned(),
                    span,
                );
                Type::error()
            }
        }
    }

    fn check_address_of_field(
        &mut self,
        ctx: &mut FnContext,
        expression: &Expression,
        operand: &Expression,
        receiver: &Expression,
        name: &Ident,
        mutable: bool,
    ) -> HirExpr {
        let field = self.check_field_access(ctx, operand, receiver, name);
        let (field_id, has_receiver) = match &field.kind {
            HirExprKind::Field { field, receiver } => (*field, receiver.is_some()),
            _ => {
                if !field.ty.is_error() {
                    self.error(
                        "TGL-E2034",
                        format!(
                            "taking the address of '{}' in this subset requires a field access",
                            name.name
                        ),
                        expression.span,
                    );
                }
                return HirExpr::error(expression.span);
            }
        };
        let Some(info) = self.field_info(field_id) else {
            return HirExpr::error(expression.span);
        };
        // Static fields (ADR 0030) and instance fields (ADR 0027) are both
        // addressable; instance fields need an explicit receiver, while static
        // fields may be addressed through the type name or an instance.
        if !info.is_static && !has_receiver {
            return HirExpr::error(expression.span);
        }
        if mutable && info.is_final {
            self.error_related(
                "TGL-E2008",
                format!(
                    "cannot take a mutable address of final field '{}'",
                    name.name
                ),
                expression.span,
                "declared here",
                info.span,
            );
        }
        let ty = Type::pointer(info.ty.clone(), !mutable);
        HirExpr {
            ty,
            kind: HirExprKind::Unary {
                operator: if mutable {
                    UnaryOperator::AddressOfMut
                } else {
                    UnaryOperator::AddressOf
                },
                operand: Box::new(field),
            },
            span: expression.span,
        }
    }

    fn check_address_of_dereference(
        &mut self,
        ctx: &mut FnContext,
        expression: &Expression,
        pointer_ast: &Expression,
        mutable: bool,
    ) -> HirExpr {
        let span = expression.span;
        let pointer = self.check_value(ctx, pointer_ast);
        if pointer.ty.is_error() {
            return HirExpr::error(span);
        }
        let pointee = match &pointer.ty.kind {
            TypeKind::Pointer { target, is_const } => {
                if mutable && *is_const {
                    self.error(
                        "TGL-E2034",
                        format!(
                            "cannot take a mutable address through read-only pointer type '{}'",
                            pointer.ty
                        ),
                        span,
                    );
                    return HirExpr::error(span);
                }
                if is_void_type(target) {
                    self.error(
                        "TGL-E2034",
                        format!(
                            "cannot take the address of a dereference of void pointer '{}'; cast it to a typed pointer first",
                            pointer.ty
                        ),
                        span,
                    );
                    return HirExpr::error(span);
                }
                (**target).clone()
            }
            _ => {
                self.error(
                    "TGL-E2034",
                    format!(
                        "cannot take the address of a dereference of non-pointer type '{}'; expected a raw pointer",
                        pointer.ty
                    ),
                    span,
                );
                return HirExpr::error(span);
            }
        };
        let dereference = HirExpr {
            ty: pointee.clone(),
            kind: HirExprKind::Unary {
                operator: UnaryOperator::Dereference,
                operand: Box::new(pointer),
            },
            span: pointer_ast.span,
        };
        HirExpr {
            ty: Type::pointer(pointee, !mutable),
            kind: HirExprKind::Unary {
                operator: if mutable {
                    UnaryOperator::AddressOfMut
                } else {
                    UnaryOperator::AddressOf
                },
                operand: Box::new(dereference),
            },
            span,
        }
    }

    fn check_binary(
        &mut self,
        ctx: &mut FnContext,
        expression: &Expression,
        left_ast: &Expression,
        operator: BinaryOperator,
        right_ast: &Expression,
    ) -> HirExpr {
        let left = self.check_value(ctx, left_ast);
        let right = self.check_value(ctx, right_ast);
        let ty = match operator {
            BinaryOperator::Add | BinaryOperator::Subtract
                if left.ty.is_pointer() || right.ty.is_pointer() =>
            {
                self.pointer_arithmetic_result(ctx, &left.ty, &right.ty, operator, expression.span)
            }
            BinaryOperator::Add
            | BinaryOperator::Subtract
            | BinaryOperator::Multiply
            | BinaryOperator::Divide
            | BinaryOperator::Remainder => {
                self.numeric_result(&left.ty, &right.ty, expression.span, operator.symbol())
            }
            BinaryOperator::BitAnd | BinaryOperator::BitOr | BinaryOperator::BitXor => {
                self.integer_result(&left.ty, &right.ty, expression.span, operator.symbol())
            }
            BinaryOperator::LogicalAnd | BinaryOperator::LogicalOr => {
                if left.ty.is_error() || right.ty.is_error() {
                    Type::error()
                } else if is_boolean(&left.ty) && is_boolean(&right.ty) {
                    Type::primitive(PrimitiveType::Boolean)
                } else {
                    self.error(
                        "TGL-E2006",
                        format!(
                            "operator '{}' requires boolean operands, found '{}' and '{}'",
                            operator.symbol(),
                            left.ty,
                            right.ty
                        ),
                        expression.span,
                    );
                    Type::error()
                }
            }
            BinaryOperator::Less
            | BinaryOperator::LessOrEqual
            | BinaryOperator::Greater
            | BinaryOperator::GreaterOrEqual => {
                if left.ty.is_error() || right.ty.is_error() {
                    Type::error()
                } else if promote_numeric(&left.ty, &right.ty).is_some() {
                    Type::primitive(PrimitiveType::Boolean)
                } else if left.ty.is_pointer()
                    && right.ty.is_pointer()
                    && same_pointer_target(&left.ty, &right.ty)
                    && is_c_abi_pointer(&left.ty)
                    && is_c_abi_pointer(&right.ty)
                {
                    self.require_unsafe_context(
                        ctx,
                        "raw-pointer ordering comparisons require an unsafe block or an @Unsafe method",
                        expression.span,
                    );
                    Type::primitive(PrimitiveType::Boolean)
                } else {
                    self.error(
                        "TGL-E2006",
                        format!(
                            "operator '{}' cannot compare '{}' and '{}'",
                            operator.symbol(),
                            left.ty,
                            right.ty
                        ),
                        expression.span,
                    );
                    Type::error()
                }
            }
            BinaryOperator::Equal | BinaryOperator::NotEqual => {
                if left.ty.is_error() || right.ty.is_error() {
                    Type::error()
                } else if self.equality_allowed(&left.ty, &right.ty) {
                    Type::primitive(PrimitiveType::Boolean)
                } else {
                    self.error(
                        "TGL-E2006",
                        format!(
                            "operator '{}' cannot compare '{}' and '{}'",
                            operator.symbol(),
                            left.ty,
                            right.ty
                        ),
                        expression.span,
                    );
                    Type::error()
                }
            }
        };
        HirExpr {
            ty,
            kind: HirExprKind::Binary {
                left: Box::new(left),
                operator,
                right: Box::new(right),
            },
            span: expression.span,
        }
    }

    fn check_cast(
        &mut self,
        ctx: &mut FnContext,
        expression: &Expression,
        operand_ast: &Expression,
        ty_ref: &TypeRef,
    ) -> HirExpr {
        let module = self.module_of(ctx.owner);
        let target = self.resolve_type(module, ty_ref, &ctx.type_params);
        let operand = self.check_value(ctx, operand_ast);
        if target.is_error() || operand.ty.is_error() {
            return HirExpr::error(expression.span);
        }
        let source_pointer = operand.ty.is_pointer();
        let target_pointer = target.is_pointer();
        let source_integer = is_integer_operand(&operand.ty);
        let target_integer = is_integer_operand(&target);
        let pointer_width = |ty: &Type| {
            matches!(
                ty.primitive_type(),
                Some(PrimitiveType::Isize | PrimitiveType::Usize)
            )
        };
        let source_c_abi = is_c_abi_pointer(&operand.ty);
        let target_c_abi = is_c_abi_pointer(&target);
        // Numeric casts cover integer-to-integer and floating-point casts
        // (ADR 0024, ADR 0029).
        let source_numeric = is_numeric_operand(&operand.ty);
        let target_numeric = is_numeric_operand(&target);
        let allowed = (source_pointer && target_integer && pointer_width(&target) && source_c_abi)
            || (source_integer && target_pointer && pointer_width(&operand.ty) && target_c_abi)
            || (source_numeric && target_numeric)
            || ((source_pointer && target_pointer) && source_c_abi && target_c_abi);
        if !allowed {
            let message = if (source_pointer && target_integer && !pointer_width(&target))
                || (source_integer && target_pointer && !pointer_width(&operand.ty))
            {
                format!(
                    "cannot cast '{}' to '{}'; pointer/integer casts must use 'isize' or 'usize'",
                    operand.ty, target
                )
            } else if (source_pointer && !source_c_abi) || (target_pointer && !target_c_abi) {
                format!(
                    "cannot cast '{}' to '{}'; pointer casts require C ABI-compatible pointee types",
                    operand.ty, target
                )
            } else {
                format!(
                    "cannot cast '{}' to '{}'; only numeric (integer and floating-point) casts and raw-pointer casts are supported",
                    operand.ty, target
                )
            };
            self.error("TGL-E2034", message, expression.span);
            return HirExpr::error(expression.span);
        }
        if source_pointer || target_pointer {
            self.require_unsafe_context(
                ctx,
                "raw-pointer casts require an unsafe block or an @Unsafe method",
                expression.span,
            );
        }
        HirExpr {
            ty: target.clone(),
            kind: HirExprKind::Cast {
                expression: Box::new(operand),
                ty: target,
            },
            span: expression.span,
        }
    }

    fn check_index(
        &mut self,
        ctx: &mut FnContext,
        expression: &Expression,
        target_ast: &Expression,
        index_ast: &Expression,
        write: bool,
    ) -> HirExpr {
        let span = expression.span;
        let pointer = self.check_value(ctx, target_ast);
        let index = self.check_value(ctx, index_ast);
        let Some(pointee) =
            self.check_index_operands(&pointer, &index, write.then_some("assign"), span)
        else {
            return HirExpr::error(span);
        };
        self.require_unsafe_context(
            ctx,
            "indexing a raw pointer requires an unsafe block or an @Unsafe method",
            span,
        );
        let pointer_ty = pointer.ty.clone();
        let address = HirExpr {
            ty: pointer_ty,
            kind: HirExprKind::Binary {
                left: Box::new(pointer),
                operator: BinaryOperator::Add,
                right: Box::new(index),
            },
            span,
        };
        HirExpr {
            ty: pointee,
            kind: HirExprKind::Unary {
                operator: UnaryOperator::Dereference,
                operand: Box::new(address),
            },
            span,
        }
    }

    fn check_address_of_index(
        &mut self,
        ctx: &mut FnContext,
        expression: &Expression,
        target_ast: &Expression,
        index_ast: &Expression,
        mutable: bool,
    ) -> HirExpr {
        let span = expression.span;
        let pointer = self.check_value(ctx, target_ast);
        let index = self.check_value(ctx, index_ast);
        let Some(pointee) = self.check_index_operands(
            &pointer,
            &index,
            mutable.then_some("take a mutable address"),
            span,
        ) else {
            return HirExpr::error(span);
        };
        HirExpr {
            ty: Type::pointer(pointee, !mutable),
            kind: HirExprKind::Binary {
                left: Box::new(pointer),
                operator: BinaryOperator::Add,
                right: Box::new(index),
            },
            span,
        }
    }

    fn check_index_operands(
        &mut self,
        pointer: &HirExpr,
        index: &HirExpr,
        write_verb: Option<&str>,
        span: SourceSpan,
    ) -> Option<Type> {
        if pointer.ty.is_error() || index.ty.is_error() {
            return None;
        }
        if !pointer.ty.is_pointer() {
            self.error(
                "TGL-E2034",
                format!(
                    "cannot index value of type '{}'; expected a raw pointer",
                    pointer.ty
                ),
                span,
            );
            return None;
        }
        if is_void_pointer(&pointer.ty) {
            self.error(
                "TGL-E2034",
                format!(
                    "cannot index void pointer '{}'; cast it to a typed pointer first",
                    pointer.ty
                ),
                span,
            );
            return None;
        }
        if !is_c_abi_pointer(&pointer.ty) {
            self.error(
                "TGL-E2034",
                format!(
                    "cannot index raw pointer '{}'; pointer indexing requires a C ABI-compatible pointee type",
                    pointer.ty
                ),
                span,
            );
            return None;
        }
        if let Some(verb) = write_verb {
            if matches!(&pointer.ty.kind, TypeKind::Pointer { is_const: true, .. }) {
                self.error(
                    "TGL-E2034",
                    format!(
                        "cannot {verb} through read-only pointer type '{}'",
                        pointer.ty
                    ),
                    span,
                );
                return None;
            }
        }
        if !is_integer_operand(&index.ty) {
            self.error(
                "TGL-E2034",
                format!("pointer index must be an integer, found '{}'", index.ty),
                span,
            );
            return None;
        }
        match &pointer.ty.kind {
            TypeKind::Pointer { target, .. } => Some((**target).clone()),
            _ => None,
        }
    }

    fn pointer_arithmetic_result(
        &mut self,
        ctx: &mut FnContext,
        left: &Type,
        right: &Type,
        operator: BinaryOperator,
        span: SourceSpan,
    ) -> Type {
        if left.is_error() || right.is_error() {
            return Type::error();
        }
        self.require_unsafe_context(
            ctx,
            "raw-pointer arithmetic requires an unsafe block or an @Unsafe method",
            span,
        );
        if let Some(void_pointer) = [left, right].into_iter().find(|ty| is_void_pointer(ty)) {
            self.error(
                "TGL-E2034",
                format!(
                    "cannot use pointer arithmetic on void pointer '{void_pointer}'; cast it to a typed pointer first"
                ),
                span,
            );
            return Type::error();
        }
        let left_pointer = left.is_pointer();
        let right_pointer = right.is_pointer();
        let arithmetic = (left_pointer || right_pointer)
            && [left, right]
                .into_iter()
                .filter(|ty| ty.is_pointer())
                .all(is_c_abi_pointer);
        if arithmetic {
            match operator {
                BinaryOperator::Add => {
                    if left_pointer && is_integer_operand(right) {
                        return left.clone();
                    }
                    if right_pointer && is_integer_operand(left) {
                        return right.clone();
                    }
                }
                BinaryOperator::Subtract => {
                    if left_pointer && is_integer_operand(right) {
                        return left.clone();
                    }
                    if left_pointer && right_pointer && same_pointer_target(left, right) {
                        return Type::primitive(PrimitiveType::Isize);
                    }
                }
                _ => {}
            }
        }
        let message = if !arithmetic {
            format!(
                "operator '{}' requires pointers to C ABI-compatible types, found '{}' and '{}'",
                operator.symbol(),
                left,
                right
            )
        } else {
            format!(
                "operator '{}' cannot be applied to raw pointers '{}' and '{}'",
                operator.symbol(),
                left,
                right
            )
        };
        self.error("TGL-E2034", message, span);
        Type::error()
    }

    fn check_assignment(
        &mut self,
        ctx: &mut FnContext,
        expression: &Expression,
        target_ast: &Expression,
        operator: AssignmentOperator,
        value_ast: &Expression,
    ) -> HirExpr {
        let target = self.check_lvalue(ctx, target_ast);
        let value = self.check_value(ctx, value_ast);
        self.reject_ephemeral_upgrade(&value, "an assignment value");
        if operator == AssignmentOperator::Assign {
            self.check_assignable(&target.ty, &value.ty, value_ast.span, "cannot assign value");
        } else if !target.ty.is_error() {
            let pointer_compound = target.ty.is_pointer()
                && matches!(
                    operator,
                    AssignmentOperator::AddAssign | AssignmentOperator::SubtractAssign
                );
            let result = if pointer_compound {
                let binary = if operator == AssignmentOperator::AddAssign {
                    BinaryOperator::Add
                } else {
                    BinaryOperator::Subtract
                };
                self.pointer_arithmetic_result(ctx, &target.ty, &value.ty, binary, expression.span)
            } else {
                match operator {
                    AssignmentOperator::AddAssign
                    | AssignmentOperator::SubtractAssign
                    | AssignmentOperator::MultiplyAssign
                    | AssignmentOperator::DivideAssign
                    | AssignmentOperator::RemainderAssign => self.numeric_result(
                        &target.ty,
                        &value.ty,
                        expression.span,
                        operator.symbol(),
                    ),
                    AssignmentOperator::BitAndAssign
                    | AssignmentOperator::BitOrAssign
                    | AssignmentOperator::BitXorAssign => self.integer_result(
                        &target.ty,
                        &value.ty,
                        expression.span,
                        operator.symbol(),
                    ),
                    AssignmentOperator::Assign => Type::error(),
                }
            };
            if !result.is_error() && !self.assignable(&target.ty, &result) {
                self.error(
                    "TGL-E2006",
                    format!(
                        "compound assignment produces '{result}' which cannot be assigned to '{}'",
                        target.ty
                    ),
                    expression.span,
                );
            }
        }
        if let HirExprKind::Local(id) = &target.kind {
            let id = *id;
            if let Some(ownership) = self.local_ownership(ctx, id) {
                match ownership {
                    OwnershipKind::Weak => {
                        self.error(
                            "TGL-E2033",
                            "cannot assign to a weak reference binding".to_owned(),
                            target_ast.span,
                        );
                    }
                    OwnershipKind::Shared if operator != AssignmentOperator::Assign => {
                        self.error(
                            "TGL-E2033",
                            "shared binding supports only simple '=' assignment".to_owned(),
                            expression.span,
                        );
                    }
                    OwnershipKind::Shared => {
                        let allowed = matches!(&value.kind, HirExprKind::New { .. })
                            || matches!(
                                &value.kind,
                                HirExprKind::Local(source)
                                    if self.local_ownership(ctx, *source)
                                        == Some(OwnershipKind::Shared)
                            );
                        if !allowed {
                            self.error(
                                "TGL-E2032",
                                "shared binding assignment requires 'new ...' or another 'shared' binding"
                                    .to_owned(),
                                value_ast.span,
                            );
                        }
                    }
                }
            }
        }
        if operator == AssignmentOperator::Assign && self.is_local_address_derived(&value) {
            match &target.kind {
                HirExprKind::Local(id) => {
                    self.local_address_locals.insert(*id);
                }
                HirExprKind::Field { field, .. } => {
                    self.local_address_fields.insert(*field);
                }
                HirExprKind::Unary {
                    operator: UnaryOperator::Dereference,
                    ..
                } => {
                    self.local_address_indirect = true;
                }
                _ => {}
            }
        }
        let ty = target.ty.clone();
        HirExpr {
            ty,
            kind: HirExprKind::Assignment {
                target: Box::new(target),
                operator,
                value: Box::new(value),
            },
            span: expression.span,
        }
    }

    fn check_lvalue(&mut self, ctx: &mut FnContext, target: &Expression) -> HirExpr {
        match &target.kind {
            ExpressionKind::Identifier(ident) => match self.resolve_name(ctx, &ident.name) {
                ResolvedName::Local(binding) => {
                    if binding.borrow.is_some() {
                        self.error_related(
                            "TGL-E2026",
                            format!("cannot assign to borrow binding '{}'", ident.name),
                            ident.span,
                            "borrow declared here",
                            binding.span,
                        );
                    } else if binding.is_final {
                        self.error_related(
                            "TGL-E2008",
                            format!("cannot assign to final variable '{}'", ident.name),
                            ident.span,
                            "declared here",
                            binding.span,
                        );
                    }
                    HirExpr {
                        ty: binding.ty,
                        kind: HirExprKind::Local(binding.id),
                        span: target.span,
                    }
                }
                ResolvedName::Field(field_id) => {
                    let Some(info) = self.field_info(field_id) else {
                        return HirExpr::error(target.span);
                    };
                    let _ = self.require_accessible_member(
                        ctx,
                        MemberAccess {
                            owner: info.owner,
                            visibility: info.visibility,
                            kind: "field",
                            name: &ident.name,
                            span: ident.span,
                            declaration_span: info.span,
                        },
                    );
                    self.require_extern_access(ctx, &info, &ident.name, ident.span);
                    if info.is_final {
                        self.error_related(
                            "TGL-E2008",
                            format!("cannot assign to final field '{}'", ident.name),
                            ident.span,
                            "declared here",
                            info.span,
                        );
                    }
                    let receiver = if info.is_static {
                        None
                    } else {
                        if ctx.is_static {
                            self.error(
                                "TGL-E2015",
                                format!(
                                    "cannot assign to instance field '{}' from a static context",
                                    ident.name
                                ),
                                ident.span,
                            );
                        }
                        Some(Box::new(Self::this_expr(ctx, target.span)))
                    };
                    HirExpr {
                        ty: info.ty,
                        kind: HirExprKind::Field {
                            receiver,
                            field: field_id,
                        },
                        span: target.span,
                    }
                }
                ResolvedName::Type => {
                    self.error(
                        "TGL-E2008",
                        format!("cannot assign to type '{}'", ident.name),
                        ident.span,
                    );
                    HirExpr::error(target.span)
                }
                ResolvedName::Unresolved => {
                    self.error(
                        "TGL-E2007",
                        format!("unresolved name '{}'", ident.name),
                        ident.span,
                    );
                    HirExpr::error(target.span)
                }
            },
            ExpressionKind::FieldAccess { receiver, name } => {
                self.check_field_lvalue(ctx, target, receiver, name)
            }
            ExpressionKind::Unary {
                operator: UnaryOperator::Dereference,
                operand,
            } => self.check_deref_lvalue(ctx, target, operand),
            ExpressionKind::Index { target, index } => {
                self.check_index(ctx, target, target, index, true)
            }
            _ => {
                self.error(
                    "TGL-E2008",
                    "invalid assignment target".to_owned(),
                    target.span,
                );
                let _ = self.check_expr(ctx, target);
                HirExpr::error(target.span)
            }
        }
    }

    fn check_deref_lvalue(
        &mut self,
        ctx: &mut FnContext,
        target: &Expression,
        operand: &Expression,
    ) -> HirExpr {
        self.require_unsafe_context(
            ctx,
            "writing through a raw pointer requires an unsafe block or an @Unsafe method",
            target.span,
        );
        let pointer = self.check_value(ctx, operand);
        let pointer_ty = pointer.ty.clone();
        let pointee = match &pointer_ty.kind {
            TypeKind::Pointer { is_const: true, .. } => {
                self.error(
                    "TGL-E2034",
                    format!("cannot assign through read-only pointer type '{pointer_ty}'"),
                    target.span,
                );
                return HirExpr::error(target.span);
            }
            TypeKind::Pointer {
                target: pointee, ..
            } if is_void_type(pointee) => {
                self.error(
                    "TGL-E2034",
                    format!(
                        "cannot write through void pointer '{pointer_ty}'; cast it to a typed pointer first"
                    ),
                    target.span,
                );
                return HirExpr::error(target.span);
            }
            TypeKind::Pointer {
                target: pointee, ..
            } => (**pointee).clone(),
            _ => {
                if !pointer_ty.is_error() {
                    self.error(
                        "TGL-E2034",
                        format!(
                            "cannot assign through type '{pointer_ty}'; expected a raw pointer"
                        ),
                        target.span,
                    );
                }
                return HirExpr::error(target.span);
            }
        };
        HirExpr {
            ty: pointee,
            kind: HirExprKind::Unary {
                operator: UnaryOperator::Dereference,
                operand: Box::new(pointer),
            },
            span: target.span,
        }
    }

    fn check_field_lvalue(
        &mut self,
        ctx: &mut FnContext,
        target: &Expression,
        receiver: &Expression,
        name: &Ident,
    ) -> HirExpr {
        if matches!(receiver.kind, ExpressionKind::Super) {
            return self.check_super_field_lvalue(ctx, target, receiver, name);
        }
        if let Some(type_id) = self.type_receiver(ctx, receiver) {
            let type_name = self.types[type_id.raw() as usize].name.clone();
            let Some(field_id) = self.lookup_field(type_id, &name.name) else {
                self.error(
                    "TGL-E2007",
                    format!("type '{type_name}' has no field '{}'", name.name),
                    name.span,
                );
                return HirExpr::error(target.span);
            };
            let Some(info) = self.field_info(field_id) else {
                return HirExpr::error(target.span);
            };
            let _ = self.require_accessible_member(
                ctx,
                MemberAccess {
                    owner: info.owner,
                    visibility: info.visibility,
                    kind: "field",
                    name: &name.name,
                    span: name.span,
                    declaration_span: info.span,
                },
            );
            self.require_extern_access(ctx, &info, &name.name, name.span);
            if !info.is_static {
                self.error(
                    "TGL-E2015",
                    format!(
                        "cannot assign to instance field '{}' through type name '{type_name}'",
                        name.name
                    ),
                    target.span,
                );
            }
            if info.is_final {
                self.error_related(
                    "TGL-E2008",
                    format!("cannot assign to final field '{}'", name.name),
                    name.span,
                    "declared here",
                    info.span,
                );
            }
            return HirExpr {
                ty: info.ty,
                kind: HirExprKind::Field {
                    receiver: None,
                    field: field_id,
                },
                span: target.span,
            };
        }

        let receiver_expr = self.check_value(ctx, receiver);
        let Some(type_id) = self.declared_type_for_member_access(&receiver_expr.ty, receiver.span)
        else {
            return HirExpr::error(target.span);
        };
        let type_name = self.types[type_id.raw() as usize].name.clone();
        let Some(field_id) = self.lookup_field(type_id, &name.name) else {
            self.error(
                "TGL-E2007",
                format!("type '{type_name}' has no field '{}'", name.name),
                name.span,
            );
            return HirExpr::error(target.span);
        };
        let Some(info) = self.field_info(field_id) else {
            return HirExpr::error(target.span);
        };
        let _ = self.require_accessible_member(
            ctx,
            MemberAccess {
                owner: info.owner,
                visibility: info.visibility,
                kind: "field",
                name: &name.name,
                span: name.span,
                declaration_span: info.span,
            },
        );
        self.require_extern_access(ctx, &info, &name.name, name.span);
        if info.is_final {
            self.error_related(
                "TGL-E2008",
                format!("cannot assign to final field '{}'", name.name),
                name.span,
                "declared here",
                info.span,
            );
        }
        HirExpr {
            ty: info.ty,
            kind: HirExprKind::Field {
                receiver: Some(Box::new(receiver_expr)),
                field: field_id,
            },
            span: target.span,
        }
    }

    // ------------------------------------------------------------------
    // Shared helpers
    // ------------------------------------------------------------------

    fn check_value(&mut self, ctx: &mut FnContext, expression: &Expression) -> HirExpr {
        let mut lowered = self.check_expr(ctx, expression);
        if is_void_type(&lowered.ty) {
            self.error(
                "TGL-E2006",
                "expected a value, found void expression".to_owned(),
                expression.span,
            );
            lowered.ty = Type::error();
        }
        lowered
    }

    fn check_condition(&mut self, ctx: &mut FnContext, expression: &Expression) -> HirExpr {
        let lowered = self.check_expr(ctx, expression);
        if !lowered.ty.is_error() && !is_boolean(&lowered.ty) {
            self.error(
                "TGL-E2006",
                format!("condition must have type boolean, found '{}'", lowered.ty),
                expression.span,
            );
        }
        lowered
    }

    fn reject_ephemeral_upgrade(&mut self, expression: &HirExpr, position: &str) {
        if upgrade_result(expression) {
            self.error(
                "TGL-E2033",
                format!(
                    "'upgrade()' produces a temporary reference valid only in its enclosing expression; it cannot be used as {position} (compare it with null instead)"
                ),
                expression.span,
            );
        }
    }

    fn reject_returned_local_address(&mut self, expression: &HirExpr, span: SourceSpan) {
        if self.is_local_address_derived(expression) {
            self.error(
                "TGL-E2034",
                "cannot return the address of a local variable: the pointer would dangle after the function returns"
                    .to_owned(),
                span,
            );
        }
    }

    /// Whether `expression` evaluates to the address of a local variable slot:
    /// `&local` / `&mut local`, `&`/`&mut` of a dereference of such a pointer, a
    /// local variable holding such an address, a load from a field, static
    /// field, or dereference that may hold one, or a cast, move,
    /// pointer-arithmetic result, or assignment of one (ADR 0032, ADR 0033,
    /// ADR 0036).
    fn is_local_address_derived(&self, expression: &HirExpr) -> bool {
        match &expression.kind {
            HirExprKind::Unary {
                operator: UnaryOperator::AddressOf | UnaryOperator::AddressOfMut,
                operand,
            } => match &operand.kind {
                HirExprKind::Local(_) => true,
                HirExprKind::Unary {
                    operator: UnaryOperator::Dereference,
                    operand,
                } => self.is_local_address_derived(operand),
                _ => false,
            },
            HirExprKind::Local(id) => self.local_address_locals.contains(id),
            HirExprKind::Field { field, .. } => self.local_address_fields.contains(field),
            HirExprKind::Unary {
                operator: UnaryOperator::Dereference,
                ..
            } => self.local_address_indirect,
            HirExprKind::Cast { expression, .. } | HirExprKind::Move(expression) => {
                self.is_local_address_derived(expression)
            }
            HirExprKind::Binary {
                left,
                operator: BinaryOperator::Add | BinaryOperator::Subtract,
                right,
            } => self.is_local_address_derived(left) || self.is_local_address_derived(right),
            HirExprKind::Assignment { target, value, .. } => {
                self.is_local_address_derived(target) || self.is_local_address_derived(value)
            }
            _ => false,
        }
    }

    fn check_assignable(
        &mut self,
        expected: &Type,
        actual: &Type,
        span: SourceSpan,
        context: &str,
    ) -> bool {
        if self.assignable(expected, actual) {
            return true;
        }
        if matches!(actual.kind, TypeKind::Null) && !expected.nullable {
            self.error(
                "TGL-E2012",
                format!("{context}: null cannot be assigned to non-nullable type '{expected}'"),
                span,
            );
        } else {
            self.error(
                "TGL-E2006",
                format!("{context}: expected '{expected}', found '{actual}'"),
                span,
            );
        }
        false
    }

    fn numeric_result(
        &mut self,
        left: &Type,
        right: &Type,
        span: SourceSpan,
        operator: &str,
    ) -> Type {
        if left.is_error() || right.is_error() {
            return Type::error();
        }
        if let Some(promoted) = promote_numeric(left, right) {
            return promoted;
        }
        self.error(
            "TGL-E2006",
            format!("operator '{operator}' cannot be applied to '{left}' and '{right}'"),
            span,
        );
        Type::error()
    }

    fn integer_result(
        &mut self,
        left: &Type,
        right: &Type,
        span: SourceSpan,
        operator: &str,
    ) -> Type {
        if left.is_error() || right.is_error() {
            return Type::error();
        }
        if left.array_dimensions != 0 || right.array_dimensions != 0 {
            self.error(
                "TGL-E2006",
                format!(
                    "operator '{operator}' requires integer operands, found '{left}' and '{right}'"
                ),
                span,
            );
            return Type::error();
        }
        let Some(left_primitive) = left.primitive_type() else {
            self.error(
                "TGL-E2006",
                format!(
                    "operator '{operator}' requires integer operands, found '{left}' and '{right}'"
                ),
                span,
            );
            return Type::error();
        };
        let Some(right_primitive) = right.primitive_type() else {
            self.error(
                "TGL-E2006",
                format!(
                    "operator '{operator}' requires integer operands, found '{left}' and '{right}'"
                ),
                span,
            );
            return Type::error();
        };
        if !is_integer_primitive(left_primitive) || !is_integer_primitive(right_primitive) {
            self.error(
                "TGL-E2006",
                format!(
                    "operator '{operator}' requires integer operands, found '{left}' and '{right}'"
                ),
                span,
            );
            return Type::error();
        }
        if let Some(promoted) = promote_numeric(left, right) {
            return promoted;
        }
        self.error(
            "TGL-E2006",
            format!(
                "operands '{left}' and '{right}' have incompatible integer types for '{operator}'"
            ),
            span,
        );
        Type::error()
    }

    fn declared_type_for_member_access(
        &mut self,
        ty: &Type,
        span: SourceSpan,
    ) -> Option<TypeDefId> {
        if ty.is_error() {
            return None;
        }
        let base = ty.clone().with_nullable(false);
        if ty.nullable {
            self.error(
                "TGL-E2012",
                format!("cannot access a member on nullable type '{ty}'"),
                span,
            );
        }
        if ty.array_dimensions > 0 {
            self.error(
                "TGL-E2007",
                format!("type '{base}' has no members in the initial subset"),
                span,
            );
            return None;
        }
        match &ty.kind {
            TypeKind::Named {
                definition: Some(id),
                ..
            } => Some(*id),
            TypeKind::Named {
                definition: None,
                name,
                ..
            } => {
                self.error(
                    "TGL-E2007",
                    format!("type '{name}' has no members in the initial subset"),
                    span,
                );
                None
            }
            TypeKind::Primitive(_) => {
                self.error(
                    "TGL-E2007",
                    format!("primitive type '{base}' has no members"),
                    span,
                );
                None
            }
            TypeKind::Pointer { .. } => {
                self.error(
                    "TGL-E2007",
                    format!("pointer type '{base}' has no members in the initial subset"),
                    span,
                );
                None
            }
            TypeKind::Null => {
                self.error(
                    "TGL-E2012",
                    "cannot access a member on null".to_owned(),
                    span,
                );
                None
            }
            TypeKind::Error => None,
        }
    }

    fn resolve_name(&self, ctx: &FnContext, name: &str) -> ResolvedName {
        if let Some(binding) = self.lookup_local(ctx, name) {
            return ResolvedName::Local(binding);
        }
        if let Some(field_id) = self.lookup_field(ctx.owner, name) {
            return ResolvedName::Field(field_id);
        }
        if self
            .lookup_type_name(self.module_of(ctx.owner), name)
            .is_some()
        {
            return ResolvedName::Type;
        }
        ResolvedName::Unresolved
    }

    fn lookup_local(&self, ctx: &FnContext, name: &str) -> Option<LocalBinding> {
        for scope in ctx.scopes.iter().rev() {
            if let Some(binding) = scope.get(name) {
                return Some(binding.clone());
            }
        }
        None
    }

    fn type_receiver(&mut self, ctx: &FnContext, expression: &Expression) -> Option<TypeDefId> {
        let ExpressionKind::Identifier(ident) = &expression.kind else {
            return None;
        };
        if self.lookup_local(ctx, &ident.name).is_some() {
            return None;
        }
        if self.lookup_field(ctx.owner, &ident.name).is_some() {
            return None;
        }
        let module = self.module_of(ctx.owner);
        let type_id = self.lookup_type_name(module, &ident.name)?;
        if !self.is_imported_binding(module, &ident.name, type_id) {
            // Report the visibility error but keep resolving so the caller does
            // not emit a misleading "type used as a value" follow-up error.
            let _ = self.require_accessible_type(module, type_id, expression.span);
        }
        Some(type_id)
    }

    fn field_info(&self, id: FieldId) -> Option<FieldInfo> {
        let field = self.hir.field(id)?;
        Some(FieldInfo {
            owner: field.owner,
            visibility: field.visibility,
            ty: field.ty.clone(),
            is_static: field.is_static,
            is_final: field.is_final,
            extern_symbol: field.extern_symbol.clone(),
            span: field.span,
        })
    }

    fn function_signature(&self, id: FunctionId) -> Option<FunctionSignature> {
        let function = self.hir.function(id)?;
        Some(FunctionSignature {
            owner: function.owner,
            visibility: function.visibility,
            is_static: function.is_static,
            is_abstract: function.is_abstract,
            is_unsafe: function.is_unsafe,
            parameters: function
                .parameters
                .iter()
                .map(|parameter| parameter.ty.clone())
                .collect(),
            return_type: function.return_type.clone(),
            span: function.span,
        })
    }

    fn hir_parameters(&self, id: FunctionId) -> Vec<HirParameter> {
        self.hir
            .function(id)
            .map(|function| function.parameters.clone())
            .unwrap_or_default()
    }

    fn type_span(&self, id: TypeDefId) -> SourceSpan {
        self.hir
            .type_decl(id)
            .map_or_else(|| empty_span_of(&self.hir), |declaration| declaration.span)
    }

    fn this_expr(ctx: &FnContext, span: SourceSpan) -> HirExpr {
        HirExpr {
            ty: Type::declared(ctx.owner, ctx.owner_name.clone()),
            kind: HirExprKind::This,
            span,
        }
    }

    fn next_local(&mut self) -> LocalId {
        let id = LocalId::new(self.next_local);
        self.next_local += 1;
        id
    }

    fn check_annotations(&mut self, annotations: &[Annotation]) {
        for annotation in annotations {
            self.error(
                "TGL-E2002",
                format!(
                    "annotation '@{}' is not supported yet",
                    qualified_name(&annotation.name)
                ),
                annotation.span,
            );
        }
    }

    fn check_field_annotations(&mut self, field: &FieldDecl) -> Option<String> {
        let mut extern_span: Option<SourceSpan> = None;
        let mut extern_symbol: Option<String> = None;
        for annotation in &field.annotations {
            if qualified_name(&annotation.name) == "Extern" {
                if let Some(first_span) = extern_span {
                    self.error_related(
                        "TGL-E2003",
                        format!(
                            "duplicate annotation '@Extern' on field '{}'",
                            field.name.name
                        ),
                        annotation.span,
                        "first declared here",
                        first_span,
                    );
                    continue;
                }
                extern_span = Some(annotation.span);
                match &annotation.value {
                    Some(symbol) if is_c_identifier(symbol) => {
                        extern_symbol = Some(symbol.clone());
                    }
                    Some(symbol) => self.error(
                        "TGL-E2034",
                        format!("invalid @Extern symbol '{symbol}': expected a C identifier"),
                        annotation.span,
                    ),
                    None => self.error(
                        "TGL-E2034",
                        "@Extern requires a string literal symbol argument, for example @Extern(\"tegal_counter\")"
                            .to_owned(),
                        annotation.span,
                    ),
                }
            } else {
                self.error(
                    "TGL-E2002",
                    format!(
                        "annotation '@{}' is not supported yet",
                        qualified_name(&annotation.name)
                    ),
                    annotation.span,
                );
            }
        }
        extern_symbol
    }

    fn check_method_annotations(
        &mut self,
        annotations: &[Annotation],
        method: &MethodDecl,
    ) -> MethodAnnotations {
        let mut no_heap_span: Option<SourceSpan> = None;
        let mut unsafe_span: Option<SourceSpan> = None;
        let mut extern_span: Option<SourceSpan> = None;
        let mut extern_symbol: Option<String> = None;
        for annotation in annotations {
            if qualified_name(&annotation.name) == "NoHeap" {
                if annotation.value.is_some() {
                    self.error(
                        "TGL-E2034",
                        "annotation '@NoHeap' does not take an argument".to_owned(),
                        annotation.span,
                    );
                }
                if let Some(first_span) = no_heap_span {
                    self.error_related(
                        "TGL-E2003",
                        format!(
                            "duplicate annotation '@NoHeap' on method '{}'",
                            method.name.name
                        ),
                        annotation.span,
                        "first declared here",
                        first_span,
                    );
                } else {
                    no_heap_span = Some(annotation.span);
                }
            } else if qualified_name(&annotation.name) == "Unsafe" {
                if annotation.value.is_some() {
                    self.error(
                        "TGL-E2034",
                        "annotation '@Unsafe' does not take an argument".to_owned(),
                        annotation.span,
                    );
                }
                if let Some(first_span) = unsafe_span {
                    self.error_related(
                        "TGL-E2003",
                        format!(
                            "duplicate annotation '@Unsafe' on method '{}'",
                            method.name.name
                        ),
                        annotation.span,
                        "first declared here",
                        first_span,
                    );
                } else {
                    unsafe_span = Some(annotation.span);
                }
            } else if qualified_name(&annotation.name) == "Extern" {
                if let Some(first_span) = extern_span {
                    self.error_related(
                        "TGL-E2003",
                        format!(
                            "duplicate annotation '@Extern' on method '{}'",
                            method.name.name
                        ),
                        annotation.span,
                        "first declared here",
                        first_span,
                    );
                    continue;
                }
                extern_span = Some(annotation.span);
                match &annotation.value {
                    Some(symbol) if is_c_identifier(symbol) => {
                        extern_symbol = Some(symbol.clone());
                    }
                    Some(symbol) => self.error(
                        "TGL-E2034",
                        format!(
                            "invalid @Extern symbol '{symbol}': expected a C identifier"
                        ),
                        annotation.span,
                    ),
                    None => self.error(
                        "TGL-E2034",
                        "@Extern requires a string literal symbol argument, for example @Extern(\"tegal_add\")".to_owned(),
                        annotation.span,
                    ),
                }
            } else {
                self.error(
                    "TGL-E2002",
                    format!(
                        "annotation '@{}' is not supported yet",
                        qualified_name(&annotation.name)
                    ),
                    annotation.span,
                );
            }
        }
        if let (Some(no_heap_span), Some(unsafe_span)) = (no_heap_span, unsafe_span) {
            self.error_related(
                "TGL-E2028",
                format!(
                    "method '{}' cannot be both @NoHeap and @Unsafe",
                    method.name.name
                ),
                unsafe_span,
                "@NoHeap declared here",
                no_heap_span,
            );
        }
        if let (Some(no_heap_span), Some(extern_span)) = (no_heap_span, extern_span) {
            self.error_related(
                "TGL-E2028",
                format!(
                    "method '{}' cannot be both @NoHeap and @Extern",
                    method.name.name
                ),
                extern_span,
                "@NoHeap declared here",
                no_heap_span,
            );
        }
        MethodAnnotations {
            is_no_heap: no_heap_span.is_some(),
            is_unsafe: unsafe_span.is_some() || extern_span.is_some(),
            is_extern: extern_span.is_some(),
            extern_symbol,
        }
    }

    fn check_extern_signature(
        &mut self,
        method_name: &str,
        parameters: &[HirParameter],
        return_type: &Type,
        span: SourceSpan,
    ) {
        if !is_void_type(return_type) && !return_type.is_error() && !is_c_abi_type(return_type) {
            self.error(
                "TGL-E2034",
                format!(
                    "extern method '{method_name}' cannot return type '{return_type}': only C ABI-compatible types are allowed"
                ),
                span,
            );
        }
        for parameter in parameters {
            if !parameter.ty.is_error() && !is_c_abi_type(&parameter.ty) {
                self.error(
                    "TGL-E2034",
                    format!(
                        "extern method '{method_name}' parameter '{}' has type '{}': only C ABI-compatible types are allowed",
                        parameter.name, parameter.ty
                    ),
                    parameter.span,
                );
            }
        }
    }

    fn error(&mut self, code: &str, message: String, span: SourceSpan) {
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
        span: SourceSpan,
        related_message: &str,
        related_span: SourceSpan,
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
}

fn empty_span_of(unit: &HirUnit) -> SourceSpan {
    unit.types
        .first()
        .map_or_else(
            || SourceSpan::new(tegal_source::FileId::new(0), 0, 0),
            |declaration| Some(declaration.span),
        )
        .unwrap_or_else(|| {
            SourceSpan::new(tegal_source::FileId::new(0), 0, 0)
                .expect("empty span with valid file ID is always valid")
        })
}

fn quoted_modifiers(modifiers: &[Modifier]) -> String {
    modifiers
        .iter()
        .map(|modifier| format!("'{}'", modifier.keyword()))
        .collect::<Vec<_>>()
        .join(" and ")
}

fn is_c_identifier(text: &str) -> bool {
    let mut chars = text.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|character| character.is_ascii_alphanumeric() || character == '_')
}

/// Whether `ty` is a raw pointer to a C ABI-compatible type or to `void`
/// (`void*` is an opaque C ABI pointer, ADR 0034).
fn is_c_abi_pointer(ty: &Type) -> bool {
    matches!(&ty.kind, TypeKind::Pointer { target, .. } if is_void_type(target) || is_c_abi_type(target))
}

/// Whether `ty` is an opaque `ptr<void>` / `ptr<const void>` raw pointer
/// (ADR 0034).
fn is_void_pointer(ty: &Type) -> bool {
    matches!(&ty.kind, TypeKind::Pointer { target, .. } if is_void_type(target))
}

/// Whether `ty` is a C ABI-compatible value type: a scalar of known size, a
/// pointer to one, or an opaque `ptr<void>` / `ptr<const void>` pointer
/// (ADR 0034). `void` itself is not a C ABI value type.
fn is_c_abi_type(ty: &Type) -> bool {
    if ty.array_dimensions > 0 || ty.nullable {
        return false;
    }
    match &ty.kind {
        TypeKind::Primitive(primitive) => matches!(
            primitive,
            PrimitiveType::Byte
                | PrimitiveType::Short
                | PrimitiveType::Int
                | PrimitiveType::Long
                | PrimitiveType::U8
                | PrimitiveType::U16
                | PrimitiveType::U32
                | PrimitiveType::U64
                | PrimitiveType::Isize
                | PrimitiveType::Usize
                | PrimitiveType::Float
                | PrimitiveType::Double
        ),
        TypeKind::Pointer { target, .. } => is_void_type(target) || is_c_abi_type(target),
        _ => false,
    }
}

fn qualified_name(name: &QualifiedName) -> String {
    name.segments
        .iter()
        .map(|segment| segment.name.as_str())
        .collect::<Vec<_>>()
        .join(".")
}

fn types_identical(left: &Type, right: &Type) -> bool {
    if left.is_error() || right.is_error() {
        return true;
    }
    left.nullable == right.nullable
        && left.array_dimensions == right.array_dimensions
        && same_non_nullable_kind(left, right)
}

fn visibility_rank(visibility: MemberVisibility) -> u8 {
    match visibility {
        MemberVisibility::Private => 0,
        MemberVisibility::Module => 1,
        MemberVisibility::Protected => 2,
        MemberVisibility::Public => 3,
    }
}

fn upgrade_result(expression: &HirExpr) -> bool {
    match &expression.kind {
        HirExprKind::WeakUpgrade { .. } => true,
        HirExprKind::Move(inner) => upgrade_result(inner),
        _ => false,
    }
}

fn is_void_type(ty: &Type) -> bool {
    ty.array_dimensions == 0 && matches!(ty.kind, TypeKind::Primitive(PrimitiveType::Void))
}

fn is_boolean(ty: &Type) -> bool {
    ty.array_dimensions == 0
        && !ty.nullable
        && matches!(ty.kind, TypeKind::Primitive(PrimitiveType::Boolean))
}

fn is_integer_primitive(primitive: PrimitiveType) -> bool {
    matches!(
        primitive,
        PrimitiveType::Byte
            | PrimitiveType::Short
            | PrimitiveType::Int
            | PrimitiveType::Long
            | PrimitiveType::U8
            | PrimitiveType::U16
            | PrimitiveType::U32
            | PrimitiveType::U64
            | PrimitiveType::Isize
            | PrimitiveType::Usize
    )
}

fn is_numeric_primitive(primitive: PrimitiveType) -> bool {
    is_integer_primitive(primitive)
        || matches!(primitive, PrimitiveType::Float | PrimitiveType::Double)
}

fn is_numeric_operand(ty: &Type) -> bool {
    ty.array_dimensions == 0
        && !ty.nullable
        && ty.primitive_type().is_some_and(is_numeric_primitive)
}

fn is_integer_operand(ty: &Type) -> bool {
    ty.array_dimensions == 0
        && !ty.nullable
        && ty.primitive_type().is_some_and(is_integer_primitive)
}

fn can_widen_primitive(expected: PrimitiveType, actual: PrimitiveType) -> bool {
    if expected == actual {
        return true;
    }
    use PrimitiveType::{Byte, Double, Float, Int, Long, Short, U8, U16, U32, U64};
    matches!(
        (expected, actual),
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

fn promote_numeric(left: &Type, right: &Type) -> Option<Type> {
    if left.array_dimensions != 0 || right.array_dimensions != 0 || left.nullable || right.nullable
    {
        return None;
    }
    let left_primitive = left.primitive_type()?;
    let right_primitive = right.primitive_type()?;
    if !is_numeric_primitive(left_primitive) || !is_numeric_primitive(right_primitive) {
        return None;
    }
    if left_primitive == right_primitive {
        return Some(Type::primitive(left_primitive));
    }
    if can_widen_primitive(left_primitive, right_primitive) {
        return Some(Type::primitive(left_primitive));
    }
    if can_widen_primitive(right_primitive, left_primitive) {
        return Some(Type::primitive(right_primitive));
    }
    None
}

fn same_non_nullable_kind(left: &Type, right: &Type) -> bool {
    match (&left.kind, &right.kind) {
        (TypeKind::Primitive(left_primitive), TypeKind::Primitive(right_primitive)) => {
            left_primitive == right_primitive
        }
        (
            TypeKind::Named {
                definition: left_definition,
                name: left_name,
                arguments: left_arguments,
            },
            TypeKind::Named {
                definition: right_definition,
                name: right_name,
                arguments: right_arguments,
            },
        ) => {
            left_definition == right_definition
                && left_name == right_name
                && left_arguments.len() == right_arguments.len()
                && left_arguments.iter().zip(right_arguments).all(
                    |(left_argument, right_argument)| {
                        same_non_nullable_kind(left_argument, right_argument)
                    },
                )
        }
        (
            TypeKind::Pointer {
                is_const: left_const,
                target: left_target,
            },
            TypeKind::Pointer {
                is_const: right_const,
                target: right_target,
            },
        ) => left_const == right_const && types_identical(left_target, right_target),
        (TypeKind::Null, TypeKind::Null) => true,
        _ => false,
    }
}

fn is_reference_like(ty: &Type) -> bool {
    ty.array_dimensions > 0 || matches!(ty.kind, TypeKind::Named { .. } | TypeKind::Pointer { .. })
}

fn same_pointer_target(left: &Type, right: &Type) -> bool {
    match (&left.kind, &right.kind) {
        (
            TypeKind::Pointer {
                target: left_target,
                ..
            },
            TypeKind::Pointer {
                target: right_target,
                ..
            },
        ) => left_target == right_target,
        _ => false,
    }
}

fn equality_compatible(left: &Type, right: &Type) -> bool {
    if left.is_error() || right.is_error() {
        return true;
    }
    let left_null = matches!(left.kind, TypeKind::Null);
    let right_null = matches!(right.kind, TypeKind::Null);
    if left_null || right_null {
        if left_null && right_null {
            return true;
        }
        let other = if left_null { right } else { left };
        return is_reference_like(other);
    }
    if left.array_dimensions != right.array_dimensions {
        return false;
    }
    if left.array_dimensions > 0 {
        return same_non_nullable_kind(left, right);
    }
    match (&left.kind, &right.kind) {
        (TypeKind::Primitive(left_primitive), TypeKind::Primitive(right_primitive)) => {
            match (left_primitive, right_primitive) {
                (PrimitiveType::Boolean, PrimitiveType::Boolean)
                | (PrimitiveType::Char, PrimitiveType::Char) => true,
                _ => promote_numeric(left, right).is_some(),
            }
        }
        (TypeKind::Named { .. }, TypeKind::Named { .. }) => same_non_nullable_kind(left, right),
        (
            TypeKind::Pointer {
                target: left_target,
                ..
            },
            TypeKind::Pointer {
                target: right_target,
                ..
            },
        ) => types_identical(left_target, right_target),
        _ => false,
    }
}

fn is_printable(ty: &Type) -> bool {
    if ty.array_dimensions > 0 {
        return false;
    }
    match &ty.kind {
        TypeKind::Primitive(primitive) => *primitive != PrimitiveType::Void,
        TypeKind::Named {
            definition: None,
            name,
            arguments,
        } => name == "String" && arguments.is_empty(),
        _ => false,
    }
}

fn integer_literal_type(text: &str) -> Option<Type> {
    let value = if let Some(hex) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        u128::from_str_radix(hex, 16).ok()?
    } else if let Some(binary) = text.strip_prefix("0b").or_else(|| text.strip_prefix("0B")) {
        u128::from_str_radix(binary, 2).ok()?
    } else {
        text.parse::<u128>().ok()?
    };
    if value <= i32::MAX as u128 {
        Some(Type::primitive(PrimitiveType::Int))
    } else if value <= i64::MAX as u128 {
        Some(Type::primitive(PrimitiveType::Long))
    } else {
        None
    }
}

fn builtin_call(callee: &Expression) -> Option<BuiltinFunction> {
    let ExpressionKind::FieldAccess { receiver, name } = &callee.kind else {
        return None;
    };
    let method = match name.name.as_str() {
        "print" => BuiltinFunction::Print,
        "println" => BuiltinFunction::Println,
        _ => return None,
    };
    let ExpressionKind::FieldAccess {
        receiver: stdout,
        name: field,
    } = &receiver.kind
    else {
        return None;
    };
    if field.name != "out" {
        return None;
    }
    let ExpressionKind::Identifier(system) = &stdout.kind else {
        return None;
    };
    if system.name != "System" {
        return None;
    }
    Some(method)
}

fn block_returns(block: &HirBlock) -> bool {
    block.statements.iter().any(statement_returns)
}

fn statement_returns(statement: &HirStatement) -> bool {
    match statement {
        HirStatement::Return { .. } => true,
        HirStatement::Block(block) | HirStatement::Unsafe { block, .. } => block_returns(block),
        HirStatement::If {
            then_branch,
            else_branch: Some(else_branch),
            ..
        } => statement_returns(then_branch) && statement_returns(else_branch),
        _ => false,
    }
}
