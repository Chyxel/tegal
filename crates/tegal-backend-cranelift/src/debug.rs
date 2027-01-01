//! DWARF debug-information emission for the Cranelift backend.
//!
//! The Phase 3 debug subset writes a DWARF 4 compilation unit with a line
//! table and one `DW_TAG_subprogram` DIE per lowered MIR function. Line rows
//! come from Cranelift source-location records attached to MIR instruction
//! spans; code addresses are relocations against the function symbols in the
//! object's text section, so the linker resolves the final addresses.
//!
//! A single compilation unit sits at offset zero of `.debug_info`, its
//! abbreviation table at offset zero of `.debug_abbrev`, and its line program
//! at offset zero of `.debug_line`. Those offsets are therefore literal zeros
//! and the only relocations in the debug sections are code addresses.
//!
//! Local-variable and parameter locations, type DIEs, inlining,
//! discriminators, and unwind information are not emitted yet.

use std::collections::HashMap;
use std::path::Path;

use gimli::write::{
    Address, AttributeValue, Dwarf, EndianVec, FileId as LineFileId, LineProgram, LineString,
    Sections, Unit, Writer,
};
use gimli::{Encoding, Format, LineEncoding, LittleEndian};
use object::write::{Object, Relocation, SectionKind, SymbolId};
use object::{RelocationEncoding, RelocationFlags, RelocationKind};
use tegal_source::{FileId, SourceMap, SourceSpan, TEGAL_VERSION};

use crate::BackendError;

/// A resolved, one-based source location.
pub(crate) struct SourceLocation {
    /// The source file.
    pub file: FileId,
    /// One-based source line.
    pub line: u64,
    /// One-based source column.
    pub column: u64,
}

/// Resolves `span` through `sources` into a file, line, and column.
///
/// Returns `None` when the file or span offset is not present in `sources` so
/// callers can omit the location instead of emitting a bogus row.
pub(crate) fn resolve_span(sources: &SourceMap, span: SourceSpan) -> Option<(FileId, u64, u64)> {
    let file = sources.file(span.file())?;
    let line_col = file.line_col(span.start())?;
    Some((
        span.file(),
        u64::from(line_col.line()),
        u64::from(line_col.column()),
    ))
}

/// A source-line row recorded for one compiled function.
pub(crate) struct DebugRow {
    /// Code offset relative to the start of the function.
    pub offset: u64,
    /// The source file.
    pub file: FileId,
    /// One-based source line.
    pub line: u64,
    /// One-based source column.
    pub column: u64,
}

/// Debug metadata collected for one compiled MIR function.
pub(crate) struct DebugFunction {
    /// Display name reported in `DW_AT_name`.
    pub name: String,
    /// Object-file symbol reported in `DW_AT_linkage_name`.
    pub symbol: String,
    /// Whether the function symbol is exported from the object file.
    pub exported: bool,
    /// Declaration location reported in `DW_AT_decl_*`.
    pub declaration: Option<(FileId, u64, u64)>,
    /// Size of the generated machine code in bytes.
    pub size: u64,
    /// Source-line rows ordered by code offset.
    pub rows: Vec<DebugRow>,
}

/// Writes DWARF 4 debug sections into `object`.
///
/// `symbols` holds the object symbol for each entry of `functions`, in the
/// same order. Address attributes and line sequences for a function are
/// relocated against `symbols[index]`.
pub(crate) fn write_dwarf(
    object: &mut Object<'static>,
    address_size: u8,
    sources: &SourceMap,
    functions: &[DebugFunction],
    symbols: &[SymbolId],
) -> Result<(), BackendError> {
    let encoding = Encoding {
        format: Format::Dwarf32,
        version: 4,
        address_size,
    };
    let mut file_entries: Vec<FileEntry> = Vec::new();
    for function in functions {
        let candidates = function
            .declaration
            .map(|(file, _, _)| file)
            .into_iter()
            .chain(function.rows.iter().map(|row| row.file));
        for file in candidates {
            if file_entries.iter().any(|entry| entry.file == file) {
                continue;
            }
            let Some(source) = sources.file(file) else {
                continue;
            };
            let (directory, name) = split_source_path(source.path());
            file_entries.push(FileEntry {
                file,
                directory,
                name,
            });
        }
    }

    let first_name = file_entries
        .first()
        .map_or_else(|| b"tegal".to_vec(), |entry| entry.name.clone());
    let mut line_program = LineProgram::new(
        encoding,
        LineEncoding::default(),
        LineString::String(b".".to_vec()),
        None,
        LineString::String(first_name),
        None,
    );
    let mut line_files: HashMap<FileId, LineFileId> = HashMap::new();
    for entry in &file_entries {
        let directory = line_program.add_directory(LineString::String(entry.directory.clone()));
        let line_file =
            line_program.add_file(LineString::String(entry.name.clone()), directory, None);
        line_files.insert(entry.file, line_file);
    }

    for (index, function) in functions.iter().enumerate() {
        let rows = function
            .rows
            .iter()
            .filter(|row| line_files.contains_key(&row.file))
            .collect::<Vec<_>>();
        if rows.is_empty() {
            continue;
        }
        line_program.begin_sequence(Some(Address::Symbol {
            symbol: index,
            addend: 0,
        }));
        for row in rows {
            let line_row = line_program.row();
            line_row.address_offset = row.offset;
            line_row.file = line_files[&row.file];
            line_row.line = row.line;
            line_row.column = row.column;
            line_row.is_statement = true;
            line_program.generate_row();
        }
        line_program.end_sequence(function.size);
    }

    let unit_name = file_entries
        .first()
        .map_or_else(|| b"tegal".to_vec(), |entry| entry.name.clone());
    let mut unit = Unit::new(encoding, line_program);
    let root = unit.root();
    {
        let entry = unit.get_mut(root);
        entry.set(
            gimli::DW_AT_producer,
            AttributeValue::String(format!("tegalc {TEGAL_VERSION}").into_bytes()),
        );
        // DWARF has no Tegal language code yet; `DW_LANG_C` describes the
        // scalar value model most closely until a code is registered.
        entry.set(
            gimli::DW_AT_language,
            AttributeValue::Language(gimli::DW_LANG_C),
        );
        entry.set(gimli::DW_AT_name, AttributeValue::String(unit_name));
        entry.set(gimli::DW_AT_comp_dir, AttributeValue::String(b".".to_vec()));
    }
    for (index, function) in functions.iter().enumerate() {
        let subprogram = unit.add(root, gimli::DW_TAG_subprogram);
        let entry = unit.get_mut(subprogram);
        entry.set(
            gimli::DW_AT_name,
            AttributeValue::String(sanitize_bytes(function.name.as_bytes())),
        );
        entry.set(
            gimli::DW_AT_linkage_name,
            AttributeValue::String(sanitize_bytes(function.symbol.as_bytes())),
        );
        if function.exported {
            entry.set(gimli::DW_AT_external, AttributeValue::Flag(true));
        }
        entry.set(
            gimli::DW_AT_low_pc,
            AttributeValue::Address(Address::Symbol {
                symbol: index,
                addend: 0,
            }),
        );
        entry.set(gimli::DW_AT_high_pc, AttributeValue::Udata(function.size));
        if let Some((file, line, column)) = function.declaration
            && let Some(line_file) = line_files.get(&file)
        {
            entry.set(
                gimli::DW_AT_decl_file,
                AttributeValue::FileIndex(Some(*line_file)),
            );
            entry.set(gimli::DW_AT_decl_line, AttributeValue::Udata(line));
            entry.set(gimli::DW_AT_decl_column, AttributeValue::Udata(column));
        }
    }

    let mut dwarf = Dwarf::new();
    let _ = dwarf.units.add(unit);
    let mut sections = Sections::new(SectionWriter::new());
    dwarf.write(&mut sections).map_err(|error| {
        BackendError::new(format!("failed to write DWARF debug information: {error}"))
    })?;

    add_debug_section(object, ".debug_abbrev", sections.debug_abbrev.0, symbols)?;
    add_debug_section(object, ".debug_info", sections.debug_info.0, symbols)?;
    add_debug_section(object, ".debug_line", sections.debug_line.0, symbols)?;
    add_debug_section(object, ".debug_str", sections.debug_str.0, symbols)?;
    Ok(())
}

struct FileEntry {
    file: FileId,
    directory: Vec<u8>,
    name: Vec<u8>,
}

fn add_debug_section(
    object: &mut Object<'static>,
    name: &str,
    writer: SectionWriter,
    symbols: &[SymbolId],
) -> Result<(), BackendError> {
    let SectionWriter { data, relocations } = writer;
    let bytes = data.into_vec();
    if bytes.is_empty() {
        return Ok(());
    }
    let section = object.add_section(Vec::new(), name.as_bytes().to_vec(), SectionKind::Debug);
    object.append_section_data(section, &bytes, 1);
    for relocation in relocations {
        let symbol = *symbols.get(relocation.symbol).ok_or_else(|| {
            BackendError::new(format!(
                "DWARF relocation in '{name}' references missing symbol #{}",
                relocation.symbol
            ))
        })?;
        object
            .add_relocation(
                section,
                Relocation {
                    offset: relocation.offset,
                    symbol,
                    addend: relocation.addend,
                    flags: RelocationFlags::Generic {
                        kind: RelocationKind::Absolute,
                        encoding: RelocationEncoding::Generic,
                        size: relocation.size * 8,
                    },
                },
            )
            .map_err(|error| {
                BackendError::new(format!("failed to add relocation in '{name}': {error}"))
            })?;
    }
    Ok(())
}

fn split_source_path(path: &Path) -> (Vec<u8>, Vec<u8>) {
    let name = path.file_name().map_or_else(
        || path.as_os_str().to_string_lossy().into_owned(),
        |name| name.to_string_lossy().into_owned(),
    );
    let directory = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => {
            parent.as_os_str().to_string_lossy().into_owned()
        }
        _ => ".".to_owned(),
    };
    let mut directory = sanitize_bytes(directory.as_bytes());
    if directory.is_empty() {
        directory = b".".to_vec();
    }
    let name = if name.is_empty() {
        b"<source>".to_vec()
    } else {
        sanitize_bytes(name.as_bytes())
    };
    (directory, name)
}

fn sanitize_bytes(bytes: &[u8]) -> Vec<u8> {
    bytes
        .iter()
        .map(|&byte| if byte == 0 { b'?' } else { byte })
        .collect()
}

/// A pending relocation in a debug section against a function symbol index.
#[derive(Clone)]
struct PendingRelocation {
    offset: u64,
    size: u8,
    symbol: usize,
    addend: i64,
}

/// A DWARF section writer that records code-address relocations.
#[derive(Clone)]
struct SectionWriter {
    data: EndianVec<LittleEndian>,
    relocations: Vec<PendingRelocation>,
}

impl SectionWriter {
    fn new() -> Self {
        Self {
            data: EndianVec::new(LittleEndian),
            relocations: Vec::new(),
        }
    }
}

impl Writer for SectionWriter {
    type Endian = LittleEndian;

    fn endian(&self) -> Self::Endian {
        LittleEndian
    }

    fn len(&self) -> usize {
        self.data.len()
    }

    fn write(&mut self, bytes: &[u8]) -> gimli::write::Result<()> {
        self.data.write(bytes)
    }

    fn write_at(&mut self, offset: usize, bytes: &[u8]) -> gimli::write::Result<()> {
        self.data.write_at(offset, bytes)
    }

    fn write_address(&mut self, address: Address, size: u8) -> gimli::write::Result<()> {
        match address {
            Address::Constant(value) => self.data.write_udata(value, size),
            Address::Symbol { symbol, addend } => {
                self.relocations.push(PendingRelocation {
                    offset: self.data.len() as u64,
                    size,
                    symbol,
                    addend,
                });
                self.data.write_udata(0, size)
            }
        }
    }
}
