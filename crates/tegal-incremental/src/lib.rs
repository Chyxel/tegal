//! Incremental compilation building blocks (Phase 6).
//!
//! [`content_hashes`] gives each definition a hash of its source tokens, so
//! whitespace, comments, and moving it around leave the hash unchanged
//! (ADR 0038). A hash covers only the definition's own text: it says nothing
//! about what that text depends on, so it is not yet a safe cache key.

#![forbid(unsafe_code)]

pub mod dependencies;
pub mod signature;

use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, HashMap};

use sha2::{Digest, Sha256};
use tegal_hir::HirUnit;
use tegal_hir::identity::{DefPath, DefinitionRef, DefinitionTable, IdentityError};
use tegal_lexer::{Token, lex};
use tegal_source::{FileId, SourceSpan};

/// Changes whenever the bytes fed to the hash change meaning.
const SCHEMA: &[u8] = b"tegal-content-v1";

/// A SHA-256 hash of one definition's tokens.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct ContentHash([u8; 32]);

impl ContentHash {
    /// Returns the hash bytes.
    #[must_use]
    pub const fn bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

/// Why content hashes could not be computed.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum HashError {
    /// Definition identities could not be built.
    Identity(IdentityError),
    /// The source text for a definition is missing or does not match its span.
    Source(DefPath),
}

/// Hashes every definition of a unit that type checked without errors.
///
/// `source` returns the exact text the unit was parsed from. A type's hash
/// covers its header and anything outside its fields and functions.
///
/// # Errors
///
/// Returns [`HashError`] rather than hashing incomplete input.
pub fn content_hashes<'a>(
    unit: &HirUnit,
    source: impl Fn(FileId) -> Option<&'a str>,
) -> Result<BTreeMap<DefPath, ContentHash>, HashError> {
    hash_definitions(unit, source, SCHEMA, |definition| spans(unit, definition))
}

/// Hashes the tokens of one span per definition, skipping the excluded spans.
fn hash_definitions<'a>(
    unit: &HirUnit,
    source: impl Fn(FileId) -> Option<&'a str>,
    schema: &[u8],
    select: impl Fn(DefinitionRef) -> Option<(SourceSpan, Vec<SourceSpan>)>,
) -> Result<BTreeMap<DefPath, ContentHash>, HashError> {
    let table = DefinitionTable::build(unit).map_err(HashError::Identity)?;
    let mut files: HashMap<FileId, (&str, Vec<Token>)> = HashMap::new();
    let mut hashes = BTreeMap::new();
    for (path, definition) in table.iter() {
        let missing = || HashError::Source(path.clone());
        let (span, excluded) = select(definition).ok_or_else(missing)?;
        let file = span.file();
        let (text, tokens) = match files.entry(file) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => {
                let text = source(file).ok_or_else(missing)?;
                entry.insert((text, lex(file, text).into_parts().0))
            }
        };

        let mut hasher = Sha256::new();
        hasher.update(schema);
        let first = tokens.partition_point(|token| token.span().start() < span.start());
        for token in tokens[first..]
            .iter()
            .take_while(|token| token.span().end() <= span.end())
        {
            if excluded.iter().any(|outer| contains(*outer, token.span())) {
                continue;
            }
            let lexeme = text
                .get(token.span().start() as usize..token.span().end() as usize)
                .ok_or_else(missing)?;
            // Length-prefixed, so adjacent tokens cannot run together.
            hasher.update((lexeme.len() as u64).to_le_bytes());
            hasher.update(lexeme.as_bytes());
        }
        hashes.insert(path.clone(), ContentHash(hasher.finalize().into()));
    }
    Ok(hashes)
}

/// The span of a definition, and the member spans to leave out of it.
fn spans(unit: &HirUnit, definition: DefinitionRef) -> Option<(SourceSpan, Vec<SourceSpan>)> {
    match definition {
        DefinitionRef::Type(id) => {
            let declaration = unit.type_decl(id)?;
            let mut members: Vec<_> = declaration.fields.iter().map(|field| field.span).collect();
            for function in &declaration.functions {
                members.push(unit.function(*function)?.span);
            }
            Some((declaration.span, members))
        }
        DefinitionRef::Field(id) => Some((unit.field(id)?.span, Vec::new())),
        DefinitionRef::Function(id) => Some((unit.function(id)?.span, Vec::new())),
    }
}

fn contains(outer: SourceSpan, inner: SourceSpan) -> bool {
    outer.start() <= inner.start() && inner.end() <= outer.end()
}
