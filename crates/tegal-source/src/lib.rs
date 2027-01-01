//! Source identities, spans, and source text management for Tegal.
//!
//! The compiler keeps source locations as typed identifiers and byte spans.
//! Line and column numbers are derived on demand for diagnostics so every
//! frontend stage can preserve the same span representation.

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

/// The user-facing Tegal release label.
///
/// Cargo requires SemVer, where `pre-alpha-0.00.1` is not a valid version or
/// pre-release identifier (a version needs a numeric major component and
/// pre-release numeric identifiers must not have leading zeroes). The
/// workspace therefore keeps the minimal valid `0.0.1` package version and
/// exposes this exact label for compiler output and debug metadata.
pub const TEGAL_VERSION: &str = "pre-alpha-0.00.1";

/// Identifies a source file loaded into a [`SourceMap`].
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct FileId(u32);

impl FileId {
    /// Creates a file identifier from its raw index.
    #[must_use]
    pub const fn new(raw: u32) -> Self {
        Self(raw)
    }

    /// Returns the raw identifier value.
    #[must_use]
    pub const fn raw(self) -> u32 {
        self.0
    }
}

/// Identifies a Tegal module.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct ModuleId(u32);

impl ModuleId {
    /// Creates a module identifier from its raw index.
    #[must_use]
    pub const fn new(raw: u32) -> Self {
        Self(raw)
    }

    /// Returns the raw identifier value.
    #[must_use]
    pub const fn raw(self) -> u32 {
        self.0
    }
}

/// Identifies a definition within a module.
///
/// Definition identifiers are intentionally composite so a definition can be
/// addressed without resolving it through a stringly typed name.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct DefinitionId {
    module: ModuleId,
    local: u32,
}

impl DefinitionId {
    /// Creates a definition identifier from its module and module-local index.
    #[must_use]
    pub const fn new(module: ModuleId, local: u32) -> Self {
        Self { module, local }
    }

    /// Returns the module containing the definition.
    #[must_use]
    pub const fn module(self) -> ModuleId {
        self.module
    }

    /// Returns the module-local definition index.
    #[must_use]
    pub const fn local(self) -> u32 {
        self.local
    }
}

/// A half-open byte range in a specific source file.
///
/// `start` is inclusive and `end` is exclusive. The constructor enforces
/// `start <= end`; use [`SourceSpan::new`] rather than constructing fields
/// directly.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct SourceSpan {
    file: FileId,
    start: u32,
    end: u32,
}

impl SourceSpan {
    /// Creates a source span when `start <= end`.
    ///
    /// Returns `None` when the range is reversed.
    #[must_use]
    pub const fn new(file: FileId, start: u32, end: u32) -> Option<Self> {
        if start <= end {
            Some(Self { file, start, end })
        } else {
            None
        }
    }

    /// Returns the file containing the span.
    #[must_use]
    pub const fn file(self) -> FileId {
        self.file
    }

    /// Returns the inclusive byte offset where the span starts.
    #[must_use]
    pub const fn start(self) -> u32 {
        self.start
    }

    /// Returns the exclusive byte offset where the span ends.
    #[must_use]
    pub const fn end(self) -> u32 {
        self.end
    }

    /// Returns the length of the span in bytes.
    #[must_use]
    pub const fn len(self) -> u32 {
        self.end - self.start
    }

    /// Returns whether the span covers zero bytes.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.start == self.end
    }
}

/// A one-based line and Unicode scalar column.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct LineCol {
    line: u32,
    column: u32,
}

impl LineCol {
    /// Creates a one-based line and column pair.
    #[must_use]
    pub const fn new(line: u32, column: u32) -> Self {
        Self { line, column }
    }

    /// Returns the one-based line number.
    #[must_use]
    pub const fn line(self) -> u32 {
        self.line
    }

    /// Returns the one-based Unicode scalar column.
    #[must_use]
    pub const fn column(self) -> u32 {
        self.column
    }
}

/// A loaded source file with a precomputed line index.
#[derive(Debug)]
pub struct SourceFile {
    id: FileId,
    path: PathBuf,
    text: String,
    line_starts: Vec<u32>,
}

impl SourceFile {
    fn new(id: FileId, path: PathBuf, text: String) -> Self {
        let mut line_starts = vec![0];
        for (index, byte) in text.bytes().enumerate() {
            if byte == b'\n' {
                // SourceMap limits files to u32::MAX bytes, so index + 1 fits.
                line_starts.push((index + 1) as u32);
            }
        }

        Self {
            id,
            path,
            text,
            line_starts,
        }
    }

    /// Returns the file identifier.
    #[must_use]
    pub const fn id(&self) -> FileId {
        self.id
    }

    /// Returns the path used when the file was loaded.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Returns the complete source text.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Returns the source text length in bytes.
    #[must_use]
    pub fn len(&self) -> usize {
        self.text.len()
    }

    /// Returns whether the source file is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// Converts a byte offset into a one-based line and Unicode scalar column.
    ///
    /// Returns `None` when `offset` is outside the file or does not lie on a
    /// UTF-8 character boundary.
    #[must_use]
    pub fn line_col(&self, offset: u32) -> Option<LineCol> {
        let offset = usize::try_from(offset).ok()?;
        if offset > self.text.len() || !self.text.is_char_boundary(offset) {
            return None;
        }

        let line_index = self
            .line_starts
            .partition_point(|&start| start as usize <= offset)
            .checked_sub(1)?;
        let line_start = self.line_starts[line_index] as usize;
        let line = u32::try_from(line_index + 1).ok()?;
        let column = u32::try_from(self.text[line_start..offset].chars().count() + 1).ok()?;

        Some(LineCol::new(line, column))
    }

    /// Returns the text covered by `span` when it belongs to this file and is
    /// a valid UTF-8 range.
    #[must_use]
    pub fn span_text(&self, span: SourceSpan) -> Option<&str> {
        if span.file() != self.id {
            return None;
        }

        let start = usize::try_from(span.start()).ok()?;
        let end = usize::try_from(span.end()).ok()?;
        self.text.get(start..end)
    }
}

/// Owns loaded source files and assigns their stable [`FileId`] values.
#[derive(Debug, Default)]
pub struct SourceMap {
    files: Vec<SourceFile>,
}

impl SourceMap {
    /// Creates an empty source map.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds source text already in memory.
    ///
    /// Returns an error if the file exceeds the 32-bit byte-offset limit.
    pub fn add_file(
        &mut self,
        path: impl Into<PathBuf>,
        text: impl Into<String>,
    ) -> Result<FileId, SourceError> {
        let path = path.into();
        let text = text.into();
        let len = text.len();
        let raw = u32::try_from(self.files.len()).map_err(|_| SourceError::TooManyFiles)?;
        if u32::try_from(len).is_err() {
            return Err(SourceError::FileTooLarge { path, len });
        }

        let id = FileId::new(raw);
        self.files.push(SourceFile::new(id, path, text));
        Ok(id)
    }

    /// Reads a UTF-8 source file from disk and adds it to the map.
    pub fn load_file(&mut self, path: impl AsRef<Path>) -> Result<FileId, SourceError> {
        let path = path.as_ref();
        let text = std::fs::read_to_string(path).map_err(|source| SourceError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        self.add_file(path, text)
    }

    /// Returns the file with the given identifier.
    #[must_use]
    pub fn file(&self, id: FileId) -> Option<&SourceFile> {
        self.files.get(id.raw() as usize)
    }

    /// Returns the text covered by `span` when its file is in this map.
    #[must_use]
    pub fn span_text(&self, span: SourceSpan) -> Option<&str> {
        self.file(span.file())?.span_text(span)
    }

    /// Returns the number of loaded files.
    #[must_use]
    pub fn len(&self) -> usize {
        self.files.len()
    }

    /// Returns whether no files have been loaded.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }
}

/// An error while loading or adding source text.
#[derive(Debug)]
pub enum SourceError {
    /// The source file exceeds the 32-bit span offset limit.
    FileTooLarge {
        /// Path associated with the source file.
        path: PathBuf,
        /// Number of bytes in the file.
        len: usize,
    },
    /// Too many files were added for 32-bit file identifiers.
    TooManyFiles,
    /// Reading the file from disk failed.
    Io {
        /// Path that could not be read.
        path: PathBuf,
        /// Underlying I/O error.
        source: io::Error,
    },
}

impl fmt::Display for SourceError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::FileTooLarge { path, len } => write!(
                formatter,
                "source file '{}' is {len} bytes; Tegal spans use 32-bit byte offsets",
                path.display()
            ),
            Self::TooManyFiles => formatter
                .write_str("too many source files; Tegal file identifiers use 32-bit indices"),
            Self::Io { path, source } => {
                write!(formatter, "failed to read '{}': {source}", path.display())
            }
        }
    }
}

impl std::error::Error for SourceError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            Self::FileTooLarge { .. } | Self::TooManyFiles => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn source_span_rejects_reversed_ranges() {
        let file = FileId::new(1);

        assert!(SourceSpan::new(file, 0, 4).is_some());
        assert!(SourceSpan::new(file, 4, 4).is_some());
        assert!(SourceSpan::new(file, 5, 4).is_none());
    }

    #[test]
    fn source_span_exposes_its_parts() {
        let span = SourceSpan::new(FileId::new(2), 3, 8).unwrap();

        assert_eq!(span.file(), FileId::new(2));
        assert_eq!(span.start(), 3);
        assert_eq!(span.end(), 8);
        assert_eq!(span.len(), 5);
        assert!(!span.is_empty());
        assert!(SourceSpan::new(FileId::new(2), 8, 8).unwrap().is_empty());
    }

    #[test]
    fn definition_ids_keep_module_and_local_parts() {
        let id = DefinitionId::new(ModuleId::new(7), 12);

        assert_eq!(id.module(), ModuleId::new(7));
        assert_eq!(id.local(), 12);
        assert_eq!(ModuleId::new(7).raw(), 7);
        assert_eq!(FileId::new(3).raw(), 3);
    }

    #[test]
    fn source_map_assigns_sequential_file_ids() {
        let mut map = SourceMap::new();
        let first = map.add_file("a.tgl", "a").unwrap();
        let second = map.add_file("b.tgl", "b").unwrap();

        assert_eq!(first, FileId::new(0));
        assert_eq!(second, FileId::new(1));
        assert_eq!(map.len(), 2);
        assert!(!map.is_empty());
        assert_eq!(map.file(first).unwrap().path(), Path::new("a.tgl"));
        assert_eq!(map.file(second).unwrap().text(), "b");
    }

    #[test]
    fn line_col_is_one_based_and_unicode_aware() {
        let mut map = SourceMap::new();
        let id = map.add_file("unicode.tgl", "a\nβc\n").unwrap();
        let file = map.file(id).unwrap();

        assert_eq!(file.line_col(0), Some(LineCol::new(1, 1)));
        assert_eq!(file.line_col(1), Some(LineCol::new(1, 2)));
        assert_eq!(file.line_col(2), Some(LineCol::new(2, 1)));
        assert_eq!(file.line_col(4), Some(LineCol::new(2, 2)));
        assert_eq!(file.line_col(5), Some(LineCol::new(2, 3)));
        assert_eq!(file.line_col(6), Some(LineCol::new(3, 1)));
        assert_eq!(file.line_col(3), None);
        assert_eq!(file.line_col(7), None);
    }

    #[test]
    fn span_text_requires_a_matching_file_and_character_boundaries() {
        let mut map = SourceMap::new();
        let first = map.add_file("one.tgl", "αβ").unwrap();
        let second = map.add_file("two.tgl", "text").unwrap();

        assert_eq!(
            map.span_text(SourceSpan::new(first, 0, 2).unwrap()),
            Some("α")
        );
        assert_eq!(map.span_text(SourceSpan::new(first, 1, 4).unwrap()), None);
        assert_eq!(
            map.span_text(SourceSpan::new(second, 0, 4).unwrap()),
            Some("text")
        );
        assert_eq!(map.span_text(SourceSpan::new(second, 0, 5).unwrap()), None);
    }

    #[test]
    fn load_file_reads_utf8_text() {
        let mut path = std::env::temp_dir();
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        path.push(format!("tegal-source-{}-{nanos}.tgl", std::process::id()));
        std::fs::write(&path, "package example;\n").unwrap();

        let mut map = SourceMap::new();
        let id = map.load_file(&path).unwrap();
        assert_eq!(map.file(id).unwrap().path(), path.as_path());
        assert_eq!(map.file(id).unwrap().text(), "package example;\n");

        std::fs::remove_file(&path).unwrap();
        assert!(!map.is_empty());
    }

    #[test]
    fn load_file_reports_io_errors() {
        let mut path = std::env::temp_dir();
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        path.push(format!(
            "tegal-source-missing-{}-{nanos}.tgl",
            std::process::id()
        ));

        let mut map = SourceMap::new();
        let error = map.load_file(&path).unwrap_err();

        assert!(matches!(error, SourceError::Io { .. }));
        assert!(error.to_string().contains("failed to read"));
        assert!(std::error::Error::source(&error).is_some());
    }
}
