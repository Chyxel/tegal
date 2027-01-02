//! Definition identity model (ADR 0037, Phase 6).
//!
//! [`TypeDefId`], [`FieldId`], and [`FunctionId`] are positions inside one
//! [`HirUnit`]: adding or reordering a declaration renumbers them. A
//! [`DefPath`] instead names a definition by what the programmer wrote, so it
//! can be compared across compilations. Nothing caches by it yet.

use std::collections::BTreeMap;
use std::fmt;

use crate::{FieldId, FunctionId, HirUnit, TypeDefId};

/// The member part of a [`DefPath`].
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum MemberPath {
    /// A field, by name.
    Field(String),
    /// A method (including the `drop()` destructor), by name.
    Method(String),
    /// The single constructor of a type.
    Constructor,
}

/// A position-independent name for one definition.
///
/// Method overloading is not supported, so a method is identified without
/// its signature.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct DefPath {
    /// The declaring package, if any. The source file is deliberately absent.
    pub package: Option<String>,
    /// The type name.
    pub type_name: String,
    /// The member within the type, or `None` for the type itself.
    pub member: Option<MemberPath>,
}

impl fmt::Display for DefPath {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(package) = &self.package {
            write!(formatter, "{package}::")?;
        }
        formatter.write_str(&self.type_name)?;
        match &self.member {
            None => Ok(()),
            Some(MemberPath::Field(name)) => write!(formatter, "::field:{name}"),
            Some(MemberPath::Method(name)) => write!(formatter, "::method:{name}"),
            Some(MemberPath::Constructor) => formatter.write_str("::constructor"),
        }
    }
}

/// The per-compilation ID that a [`DefPath`] currently refers to.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DefinitionRef {
    /// A class, interface, struct, or enum.
    Type(TypeDefId),
    /// A field.
    Field(FieldId),
    /// A method or constructor.
    Function(FunctionId),
}

/// Why a [`DefinitionTable`] could not be built.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum IdentityError {
    /// Two definitions share one path.
    Duplicate(DefPath),
    /// A definition refers to a module or type missing from the unit.
    Dangling,
}

/// Every definition of one [`HirUnit`], ordered by [`DefPath`].
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct DefinitionTable {
    entries: BTreeMap<DefPath, DefinitionRef>,
}

impl DefinitionTable {
    /// Builds the table for a unit that type checked without errors.
    ///
    /// # Errors
    ///
    /// Returns [`IdentityError`] if two definitions have the same path or an
    /// owner cannot be found. It never merges definitions silently.
    pub fn build(unit: &HirUnit) -> Result<Self, IdentityError> {
        let mut table = Self::default();
        for declaration in &unit.types {
            let module = unit
                .module(declaration.module)
                .ok_or(IdentityError::Dangling)?;
            let path = DefPath {
                package: module.package.clone(),
                type_name: declaration.name.clone(),
                member: None,
            };
            for field in &declaration.fields {
                table.insert(
                    DefPath {
                        member: Some(MemberPath::Field(field.name.clone())),
                        ..path.clone()
                    },
                    DefinitionRef::Field(field.id),
                )?;
            }
            table.insert(path, DefinitionRef::Type(declaration.id))?;
        }
        for function in &unit.functions {
            let owner = unit
                .type_decl(function.owner)
                .ok_or(IdentityError::Dangling)?;
            let module = unit.module(owner.module).ok_or(IdentityError::Dangling)?;
            let member = if function.is_constructor {
                MemberPath::Constructor
            } else {
                MemberPath::Method(function.name.clone())
            };
            table.insert(
                DefPath {
                    package: module.package.clone(),
                    type_name: owner.name.clone(),
                    member: Some(member),
                },
                DefinitionRef::Function(function.id),
            )?;
        }
        Ok(table)
    }

    fn insert(&mut self, path: DefPath, target: DefinitionRef) -> Result<(), IdentityError> {
        if self.entries.contains_key(&path) {
            return Err(IdentityError::Duplicate(path));
        }
        self.entries.insert(path, target);
        Ok(())
    }

    /// Looks up the current ID for a path.
    #[must_use]
    pub fn get(&self, path: &DefPath) -> Option<DefinitionRef> {
        self.entries.get(path).copied()
    }

    /// Iterates over all definitions in path order.
    pub fn iter(&self) -> impl Iterator<Item = (&DefPath, DefinitionRef)> {
        self.entries.iter().map(|(path, target)| (path, *target))
    }
}
