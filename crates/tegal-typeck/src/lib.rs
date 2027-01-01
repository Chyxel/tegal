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
//!   inheritance, `super`).
//! - `TGL-E2003`: duplicate declaration.
//! - `TGL-E2004`: invalid declaration shape (constructor name, method body,
//!   abstract class rules).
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

use std::collections::HashMap;

use tegal_ast::{
    Annotation, AssignmentOperator, BinaryOperator, Block, CompilationUnit, ConstructorDecl,
    Expression, ExpressionKind, FieldDecl, Ident, Literal, LocalVarDecl, Member, MethodDecl,
    Modifier, Parameter, PrimitiveType, QualifiedName, Statement, TypeDeclKind, TypeRef,
    TypeRefKind, UnaryOperator,
};
use tegal_diagnostics::{Diagnostic, DiagnosticCode, RelatedDiagnostic, Severity};
use tegal_hir::{
    BuiltinFunction, CallTarget, FieldId, FunctionId, HirBlock, HirEnumVariant, HirExpr,
    HirExprKind, HirField, HirFunction, HirLocal, HirModule, HirParameter, HirStatement, HirType,
    HirUnit, LocalId, MemberVisibility, ModuleId, Type, TypeDefId, TypeKind,
};
use tegal_source::SourceSpan;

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
    is_public: bool,
    type_params: Vec<String>,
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
    span: SourceSpan,
}

#[derive(Clone)]
struct FunctionSignature {
    owner: TypeDefId,
    visibility: MemberVisibility,
    is_static: bool,
    is_abstract: bool,
    parameters: Vec<Type>,
    return_type: Type,
    span: SourceSpan,
}

#[derive(Clone)]
struct LocalBinding {
    id: LocalId,
    ty: Type,
    is_final: bool,
    span: SourceSpan,
}

struct FnContext {
    owner: TypeDefId,
    owner_name: String,
    type_params: Vec<String>,
    is_static: bool,
    is_constructor: bool,
    return_type: Type,
    scopes: Vec<HashMap<String, LocalBinding>>,
    loop_depth: usize,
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
            return_type,
            scopes: vec![HashMap::new()],
            loop_depth: 0,
        }
    }

    fn declare_parameter(&mut self, id: LocalId, name: String, ty: Type, span: SourceSpan) {
        if let Some(scope) = self.scopes.last_mut() {
            scope.entry(name).or_insert(LocalBinding {
                id,
                ty,
                is_final: false,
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
        }
    }

    fn run(&mut self, units: &[CompilationUnit]) {
        self.register_types(units);
        self.resolve_imports(units);
        self.register_members(units);
        self.lower_bodies(units);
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
                if !declaration.extends.is_empty() || !declaration.implements.is_empty() {
                    let span = declaration
                        .extends
                        .first()
                        .or_else(|| declaration.implements.first())
                        .map_or(declaration.span, |ty| ty.span);
                    self.error(
                        "TGL-E2002",
                        format!(
                            "inheritance on '{}' is not supported yet",
                            declaration.name.name
                        ),
                        span,
                    );
                }

                let is_abstract = declaration.modifiers.contains(&Modifier::Abstract);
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
                    is_public,
                    type_params,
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
    // Pass B: member signatures
    // ------------------------------------------------------------------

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
                            self.check_annotations(&field.annotations);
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
                            self.check_annotations(&method.annotations);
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
        _owner_name: &str,
        field: &FieldDecl,
        type_params: &[String],
    ) -> FieldId {
        let field_id = FieldId::new(self.next_field);
        self.next_field += 1;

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
        if kind == TypeDeclKind::Class && !is_abstract && method.body.is_none() {
            self.error(
                "TGL-E2004",
                format!("method '{}' requires a body", method.name.name),
                method.span,
            );
        }

        let module = self.types[type_index].module;
        let return_type = self.resolve_type(module, &method.return_type, type_params);
        let parameters = self.register_parameters(module, &method.parameters, type_params);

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

        let visibility = self.resolve_member_visibility(
            &method.modifiers,
            &format!("method '{}'", method.name.name),
            method.name.span,
        );
        self.hir.functions.push(HirFunction {
            id: function_id,
            owner,
            name: method.name.name.clone(),
            is_constructor: false,
            visibility,
            is_static,
            is_abstract,
            parameters,
            return_type,
            body: None,
            span: method.span,
        });
        self.hir.types[type_index].functions.push(function_id);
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
            MemberVisibility::Module | MemberVisibility::Protected => {
                owner_module == accessing_module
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
                "{kind} '{name}' is protected and cannot be accessed from another module yet"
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
        for statement in &block.statements {
            statements.push(self.check_statement(ctx, statement));
        }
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
        }
    }

    fn check_local_var(&mut self, ctx: &mut FnContext, local: &LocalVarDecl) -> HirStatement {
        let initializer = local
            .initializer
            .as_ref()
            .map(|initializer| self.check_value(ctx, initializer));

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
                (None, _) => {
                    self.error(
                        "TGL-E2009",
                        format!(
                            "local variable '{}' must be initialized in the initial typed subset",
                            local.name.name
                        ),
                        local.span,
                    );
                }
                _ => {}
            }
        }

        let id = self.next_local();
        let binding = LocalBinding {
            id,
            ty: ty.clone(),
            is_final: local.is_final,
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
                span: local.span,
            },
            initializer,
            span: local.span,
        }
    }

    fn check_return(
        &mut self,
        ctx: &mut FnContext,
        value: Option<&Expression>,
        span: SourceSpan,
    ) -> HirStatement {
        let lowered_value = if let Some(expression) = value {
            let lowered = self.check_expr(ctx, expression);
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
                    "TGL-E2002",
                    "'super' is not supported in the initial typed subset".to_owned(),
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

    fn check_field_access(
        &mut self,
        ctx: &mut FnContext,
        expression: &Expression,
        receiver: &Expression,
        name: &Ident,
    ) -> HirExpr {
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
            let Some(field_id) = self.types[type_id.raw() as usize]
                .fields
                .get(&name.name)
                .copied()
            else {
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
        let Some(field_id) = self.types[type_id.raw() as usize]
            .fields
            .get(&name.name)
            .copied()
        else {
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
        HirExpr {
            ty: info.ty,
            kind: HirExprKind::Field {
                receiver: Some(Box::new(receiver_expr)),
                field: field_id,
            },
            span: expression.span,
        }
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

    fn check_unqualified_call(
        &mut self,
        ctx: &mut FnContext,
        expression: &Expression,
        ident: &Ident,
        arguments: &[Expression],
    ) -> HirExpr {
        let Some(method_id) = self.types[ctx.owner.raw() as usize]
            .methods
            .get(&ident.name)
            .copied()
        else {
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
        if let Some(type_id) = self.type_receiver(ctx, receiver) {
            let type_name = self.types[type_id.raw() as usize].name.clone();
            let Some(method_id) = self.types[type_id.raw() as usize]
                .methods
                .get(&name.name)
                .copied()
            else {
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
        let Some(method_id) = self.types[type_id.raw() as usize]
            .methods
            .get(&name.name)
            .copied()
        else {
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
                } else if equality_compatible(&left.ty, &right.ty) {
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
        if operator == AssignmentOperator::Assign {
            self.check_assignable(&target.ty, &value.ty, value_ast.span, "cannot assign value");
        } else if !target.ty.is_error() {
            let result = match operator {
                AssignmentOperator::AddAssign
                | AssignmentOperator::SubtractAssign
                | AssignmentOperator::MultiplyAssign
                | AssignmentOperator::DivideAssign
                | AssignmentOperator::RemainderAssign => {
                    self.numeric_result(&target.ty, &value.ty, expression.span, operator.symbol())
                }
                AssignmentOperator::BitAndAssign
                | AssignmentOperator::BitOrAssign
                | AssignmentOperator::BitXorAssign => {
                    self.integer_result(&target.ty, &value.ty, expression.span, operator.symbol())
                }
                AssignmentOperator::Assign => Type::error(),
            };
            if !result.is_error() && !is_assignable(&target.ty, &result) {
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
                    if binding.is_final {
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

    fn check_field_lvalue(
        &mut self,
        ctx: &mut FnContext,
        target: &Expression,
        receiver: &Expression,
        name: &Ident,
    ) -> HirExpr {
        if let Some(type_id) = self.type_receiver(ctx, receiver) {
            let type_name = self.types[type_id.raw() as usize].name.clone();
            let Some(field_id) = self.types[type_id.raw() as usize]
                .fields
                .get(&name.name)
                .copied()
            else {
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
        let Some(field_id) = self.types[type_id.raw() as usize]
            .fields
            .get(&name.name)
            .copied()
        else {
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

    fn check_assignable(
        &mut self,
        expected: &Type,
        actual: &Type,
        span: SourceSpan,
        context: &str,
    ) -> bool {
        if is_assignable(expected, actual) {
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
        if let Some(field_id) = self.types[ctx.owner.raw() as usize]
            .fields
            .get(name)
            .copied()
        {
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
        if self.types[ctx.owner.raw() as usize]
            .fields
            .contains_key(&ident.name)
        {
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

fn qualified_name(name: &QualifiedName) -> String {
    name.segments
        .iter()
        .map(|segment| segment.name.as_str())
        .collect::<Vec<_>>()
        .join(".")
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
        (TypeKind::Null, TypeKind::Null) => true,
        _ => false,
    }
}

fn is_assignable(expected: &Type, actual: &Type) -> bool {
    if expected.is_error() || actual.is_error() {
        return true;
    }
    if matches!(actual.kind, TypeKind::Null) {
        return expected.nullable || matches!(expected.kind, TypeKind::Null);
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
        (TypeKind::Named { .. }, TypeKind::Named { .. }) => {
            same_non_nullable_kind(expected, actual)
        }
        _ => false,
    }
}

fn is_reference_like(ty: &Type) -> bool {
    ty.array_dimensions > 0 || matches!(ty.kind, TypeKind::Named { .. })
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
        HirStatement::Block(block) => block_returns(block),
        HirStatement::If {
            then_branch,
            else_branch: Some(else_branch),
            ..
        } => statement_returns(then_branch) && statement_returns(else_branch),
        _ => false,
    }
}
