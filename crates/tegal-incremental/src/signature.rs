//! The part of a definition visible without reading its body (ADR 0040).

use std::collections::{BTreeMap, BTreeSet, HashMap};

use tegal_hir::identity::{DefPath, DefinitionRef, DefinitionTable, IdentityError};
use tegal_hir::{HirUnit, Type, TypeDefId, TypeKind};
use tegal_source::FileId;

use crate::dependencies::DependencyGraph;
use crate::{ContentHash, HashError, hash_definitions, spans};

const SCHEMA: &[u8] = b"tegal-signature-v1";

/// Like [`crate::content_hashes`], but leaves out method and constructor bodies.
///
/// Field initializers stay in the signature.
///
/// # Errors
///
/// Returns [`HashError`] rather than hashing incomplete input.
pub fn signature_hashes<'a>(
    unit: &HirUnit,
    source: impl Fn(FileId) -> Option<&'a str>,
) -> Result<BTreeMap<DefPath, ContentHash>, HashError> {
    hash_definitions(unit, source, SCHEMA, |definition| {
        let (span, mut excluded) = spans(unit, definition)?;
        if let DefinitionRef::Function(id) = definition {
            excluded.extend(unit.function(id)?.body.as_ref().map(|body| body.span));
        }
        Some((span, excluded))
    })
}

/// The definitions that each signature mentions: owners, supertypes, and
/// declared types. References made only in bodies are not included.
///
/// # Errors
///
/// Returns [`IdentityError`] if a definition or reference cannot be named.
pub fn signature_dependencies(unit: &HirUnit) -> Result<DependencyGraph, IdentityError> {
    let table = DefinitionTable::build(unit)?;
    let types: HashMap<TypeDefId, &DefPath> = table
        .iter()
        .filter_map(|(path, definition)| match definition {
            DefinitionRef::Type(id) => Some((id, path)),
            _ => None,
        })
        .collect();
    let mut graph = DependencyGraph::new();
    for (path, definition) in table.iter() {
        let mut found = Vec::new();
        match definition {
            DefinitionRef::Type(id) => {
                let declaration = unit.type_decl(id).ok_or(IdentityError::Dangling)?;
                for ty in declaration.extends.iter().chain(&declaration.implements) {
                    named(ty, &mut found);
                }
            }
            DefinitionRef::Field(id) => {
                let field = unit.field(id).ok_or(IdentityError::Dangling)?;
                found.push(field.owner);
                named(&field.ty, &mut found);
            }
            DefinitionRef::Function(id) => {
                let function = unit.function(id).ok_or(IdentityError::Dangling)?;
                found.push(function.owner);
                named(&function.return_type, &mut found);
                for parameter in &function.parameters {
                    named(&parameter.ty, &mut found);
                }
            }
        }
        let mut targets = BTreeSet::new();
        for id in found {
            let target = *types.get(&id).ok_or(IdentityError::Dangling)?;
            if target != path {
                targets.insert(target.clone());
            }
        }
        graph.insert(path.clone(), targets);
    }
    Ok(graph)
}

fn named(ty: &Type, found: &mut Vec<TypeDefId>) {
    match &ty.kind {
        TypeKind::Named {
            definition,
            arguments,
            ..
        } => {
            found.extend(*definition);
            for argument in arguments {
                named(argument, found);
            }
        }
        TypeKind::Pointer { target, .. } => named(target, found),
        TypeKind::Primitive(_) | TypeKind::Null | TypeKind::Error => {}
    }
}
