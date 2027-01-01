//! Integration tests for Cranelift object-file emission.

use object::{Object, ObjectSection, ObjectSymbol};
use tegal_backend_cranelift::{emit_object, emit_object_with_debug};
use tegal_mir::{
    MirBlock, MirBlockId, MirConst, MirFunction, MirFunctionId, MirInstruction, MirLocal,
    MirLocalId, MirTerminator, MirType, MirUnit,
};
use tegal_parser::parse;
use tegal_source::{FileId, SourceMap, SourceSpan};
use tegal_typeck::check;

fn span() -> SourceSpan {
    SourceSpan::new(FileId::new(0), 0, 0).expect("valid span")
}

fn handcrafted_unit() -> MirUnit {
    handcrafted_unit_with_span(span())
}

fn handcrafted_unit_with_span(span: SourceSpan) -> MirUnit {
    let local = MirLocalId::new(0);
    MirUnit {
        globals: Vec::new(),
        externals: Vec::new(),
        functions: vec![MirFunction {
            id: MirFunctionId::new(0),
            symbol: "main".to_owned(),
            name: "main".to_owned(),
            exported: true,
            parameters: Vec::new(),
            locals: vec![MirLocal {
                id: local,
                name: None,
                ty: MirType::Int,
                scope: 0,
            }],
            scope_parents: vec![0],
            return_type: MirType::Int,
            blocks: vec![MirBlock {
                id: MirBlockId::new(0),
                instructions: vec![MirInstruction::Const {
                    dest: local,
                    value: MirConst::Integer(7),
                    span,
                }],
                terminator: MirTerminator::Return {
                    value: Some(local),
                    span,
                },
            }],
            span,
        }],
    }
}

fn mir_from_source(source: &str) -> MirUnit {
    let (ast, parse_diagnostics) = parse(FileId::new(0), source).into_parts();
    assert!(
        parse_diagnostics.is_empty(),
        "unexpected parse diagnostics: {parse_diagnostics:?}"
    );
    let (hir, diagnostics) = check(&ast).into_parts();
    assert!(
        diagnostics.is_empty(),
        "unexpected semantic diagnostics: {diagnostics:?}"
    );
    tegal_mir::lower(&hir).unwrap_or_else(|diagnostics| {
        panic!("unexpected MIR diagnostics: {diagnostics:?}");
    })
}

fn symbol_names(bytes: &[u8], definitions_only: bool) -> Vec<String> {
    let file = object::File::parse(bytes).expect("emitted object must parse");
    file.symbols()
        .filter(|symbol| !definitions_only || symbol.is_definition())
        .filter_map(|symbol| symbol.name().ok().map(str::to_owned))
        .collect()
}

#[test]
fn handcrafted_unit_emits_an_object_defining_main() {
    let bytes = emit_object(&handcrafted_unit()).expect("object emission");
    assert!(!bytes.is_empty());

    let file = object::File::parse(bytes.as_slice()).expect("emitted object parses");
    let main_symbols: Vec<_> = file
        .symbols()
        .filter(|symbol| symbol.name() == Ok("main"))
        .collect();
    assert_eq!(main_symbols.len(), 1, "expected one 'main' symbol");
    assert!(main_symbols[0].is_definition());
    assert!(
        symbol_names(&bytes, true).contains(&"main".to_owned()),
        "defined symbols: {:?}",
        symbol_names(&bytes, true)
    );
}

#[test]
fn hello_world_object_references_runtime_print_helpers() {
    let unit = mir_from_source(
        r#"class Main {
    public static void main(String[] args) {
        System.out.println("Hello, Tegal!");
    }
}
"#,
    );
    let bytes = emit_object(&unit).expect("object emission");

    let defined = symbol_names(&bytes, true);
    assert!(defined.contains(&"main".to_owned()), "{defined:?}");

    let file = object::File::parse(bytes.as_slice()).expect("emitted object parses");
    let undefined: Vec<String> = file
        .symbols()
        .filter(|symbol| symbol.is_undefined())
        .filter_map(|symbol| symbol.name().ok().map(str::to_owned))
        .collect();
    assert!(
        undefined.contains(&"tegal_print_newline".to_owned()),
        "undefined symbols: {undefined:?}"
    );
    assert!(
        undefined.contains(&"tegal_runtime_init".to_owned()),
        "undefined symbols: {undefined:?}"
    );
    // The string literal is stored in the object's data or read-only section.
    let contains_string = file
        .sections()
        .filter_map(|section| section.data().ok())
        .any(|data| {
            data.windows(b"Hello, Tegal!".len())
                .any(|window| window == b"Hello, Tegal!")
        });
    assert!(contains_string, "string literal missing from object data");
}

#[test]
fn oop_object_references_alloc_null_check_and_global_symbol() {
    let unit = mir_from_source(
        r#"class Counter {
    static int total;
    int value;

    Counter(int value) {
        this.value = value;
    }

    int get() {
        return this.value;
    }
}

class Main {
    public static void main(String[] args) {
        Counter counter = new Counter(3);
        Counter.total = counter.get();
        System.out.println(counter.value);
    }
}
"#,
    );
    let bytes = emit_object(&unit).expect("object emission");

    let defined = symbol_names(&bytes, true);
    assert!(defined.contains(&"main".to_owned()), "{defined:?}");
    assert!(
        defined.contains(&"tegal_global_0".to_owned()),
        "defined symbols: {defined:?}"
    );

    let file = object::File::parse(bytes.as_slice()).expect("emitted object parses");
    let undefined: Vec<String> = file
        .symbols()
        .filter(|symbol| symbol.is_undefined())
        .filter_map(|symbol| symbol.name().ok().map(str::to_owned))
        .collect();
    assert!(
        undefined.contains(&"tegal_alloc".to_owned()),
        "undefined symbols: {undefined:?}"
    );
    assert!(
        undefined.contains(&"tegal_null_check".to_owned()),
        "undefined symbols: {undefined:?}"
    );
}

#[test]
fn emission_is_deterministic_for_the_same_unit() {
    let unit = mir_from_source(
        r#"class Main {
    public static void main(String[] args) {
        System.out.println(1 + 2);
    }
}
"#,
    );
    let first = emit_object(&unit).expect("first emission");
    let second = emit_object(&unit).expect("second emission");
    assert_eq!(first, second);
}

#[test]
fn function_without_blocks_is_rejected() {
    let mut unit = handcrafted_unit();
    unit.functions[0].blocks.clear();
    let error = emit_object(&unit).expect_err("empty function must be rejected");
    assert!(error.to_string().contains("has no basic blocks"), "{error}");
}

#[test]
fn non_sequential_function_ids_are_rejected() {
    let mut unit = handcrafted_unit();
    unit.functions[0].id = MirFunctionId::new(1);
    let error = emit_object(&unit).expect_err("bad function ID must be rejected");
    assert!(
        error.to_string().contains("non-sequential function ID"),
        "{error}"
    );
}

#[test]
fn non_sequential_local_ids_are_rejected() {
    let mut unit = handcrafted_unit();
    unit.functions[0].locals[0].id = MirLocalId::new(1);
    let error = emit_object(&unit).expect_err("bad local ID must be rejected");
    assert!(
        error.to_string().contains("non-sequential local ID"),
        "{error}"
    );
}

#[test]
fn void_typed_local_is_rejected() {
    let mut unit = handcrafted_unit();
    unit.functions[0].locals[0].ty = MirType::Void;
    let error = emit_object(&unit).expect_err("void local must be rejected");
    assert!(error.to_string().contains("has void type"), "{error}");
}

#[test]
fn parameter_referencing_missing_local_is_rejected() {
    let mut unit = handcrafted_unit();
    unit.functions[0].parameters.push(MirLocalId::new(3));
    let error = emit_object(&unit).expect_err("missing parameter local must be rejected");
    assert!(error.to_string().contains("is missing"), "{error}");
}

#[test]
fn non_sequential_block_ids_are_rejected() {
    let mut unit = handcrafted_unit();
    unit.functions[0].blocks[0].id = MirBlockId::new(2);
    let error = emit_object(&unit).expect_err("bad block ID must be rejected");
    assert!(
        error.to_string().contains("non-sequential block ID"),
        "{error}"
    );
}

const DEBUG_SAMPLE: &str = "class Main {\n    public static void main(String[] args) {\n        int x = 1;\n        System.out.println(x + 2);\n    }\n}\n";

fn debug_mir(source: &str) -> (MirUnit, SourceMap) {
    let mut sources = SourceMap::new();
    let file = sources
        .add_file("Sample.tgl", source)
        .expect("source file fits in the source map");
    let (ast, parse_diagnostics) = parse(file, source).into_parts();
    assert!(
        parse_diagnostics.is_empty(),
        "unexpected parse diagnostics: {parse_diagnostics:?}"
    );
    let (hir, diagnostics) = check(&ast).into_parts();
    assert!(
        diagnostics.is_empty(),
        "unexpected semantic diagnostics: {diagnostics:?}"
    );
    let unit = tegal_mir::lower(&hir).unwrap_or_else(|diagnostics| {
        panic!("unexpected MIR diagnostics: {diagnostics:?}");
    });
    (unit, sources)
}

fn section_names(bytes: &[u8]) -> Vec<String> {
    let file = object::File::parse(bytes).expect("emitted object must parse");
    file.sections()
        .filter_map(|section| section.name().ok().map(str::to_owned))
        .collect()
}

fn load_dwarf<'a>(
    file: &object::File<'a>,
) -> gimli::Dwarf<gimli::EndianSlice<'a, gimli::LittleEndian>> {
    let load = |id: gimli::SectionId|
        -> Result<gimli::EndianSlice<'a, gimli::LittleEndian>, gimli::Error> {
        let data = file
            .section_by_name(id.name())
            .and_then(|section| section.data().ok())
            .unwrap_or(&[]);
        Ok(gimli::EndianSlice::new(data, gimli::LittleEndian))
    };
    gimli::Dwarf::load(load).expect("DWARF sections must load")
}

fn line_rows(bytes: &[u8]) -> Vec<(String, Option<u64>, u64)> {
    let file = object::File::parse(bytes).expect("emitted object must parse");
    let dwarf = load_dwarf(&file);
    let mut rows = Vec::new();
    let mut units = dwarf.units();
    while let Some(header) = units.next().expect("unit header") {
        let unit = dwarf.unit(header).expect("unit parses");
        let Some(program) = unit.line_program.clone() else {
            continue;
        };
        let mut line_rows = program.rows();
        while let Some((header, row)) = line_rows.next_row().expect("line row") {
            if row.end_sequence() {
                continue;
            }
            let path = row
                .file(header)
                .and_then(|file| dwarf.attr_string(&unit, file.path_name()).ok())
                .map_or_else(String::new, |name| {
                    String::from_utf8_lossy(name.slice()).into_owned()
                });
            let line = row.line().map(std::num::NonZeroU64::get);
            let column = match row.column() {
                gimli::ColumnType::Column(value) => value.get(),
                gimli::ColumnType::LeftEdge => 0,
            };
            rows.push((path, line, column));
        }
    }
    rows
}

fn subprogram_dies(bytes: &[u8]) -> Vec<(String, Option<u64>)> {
    let file = object::File::parse(bytes).expect("emitted object must parse");
    let dwarf = load_dwarf(&file);
    let mut result = Vec::new();
    let mut units = dwarf.units();
    while let Some(header) = units.next().expect("unit header") {
        let unit = dwarf.unit(header).expect("unit parses");
        let mut entries = unit.entries();
        while let Some(entry) = entries.next_dfs().expect("DIE") {
            if entry.tag() != gimli::DW_TAG_subprogram {
                continue;
            }
            let name = entry
                .attr_value(gimli::DW_AT_name)
                .and_then(|value| dwarf.attr_string(&unit, value).ok())
                .map_or_else(String::new, |name| {
                    String::from_utf8_lossy(name.slice()).into_owned()
                });
            let decl_line = entry.attr(gimli::DW_AT_decl_file).and_then(|_| {
                entry
                    .attr_value(gimli::DW_AT_decl_line)
                    .and_then(|value| match value {
                        gimli::AttributeValue::Udata(line) => Some(line),
                        gimli::AttributeValue::Data1(line) => Some(u64::from(line)),
                        gimli::AttributeValue::Data2(line) => Some(u64::from(line)),
                        gimli::AttributeValue::Data4(line) => Some(u64::from(line)),
                        gimli::AttributeValue::Data8(line) => Some(line),
                        _ => None,
                    })
            });
            result.push((name, decl_line));
        }
    }
    result
}

#[test]
fn debug_object_contains_dwarf_line_table_and_function_dies() {
    let (unit, sources) = debug_mir(DEBUG_SAMPLE);
    let bytes = emit_object_with_debug(&unit, &sources).expect("debug emission");
    let names = section_names(&bytes);
    for expected in [".debug_abbrev", ".debug_info", ".debug_line"] {
        assert!(
            names.iter().any(|name| name == expected),
            "missing {expected}; sections: {names:?}"
        );
    }

    let file = object::File::parse(bytes.as_slice()).expect("object parses");
    let debug_line = file
        .section_by_name(".debug_line")
        .expect("debug_line section");
    assert!(
        debug_line.relocations().count() > 0,
        "expected function-address relocations in .debug_line"
    );
    let debug_info = file
        .section_by_name(".debug_info")
        .expect("debug_info section");
    assert!(
        debug_info.relocations().count() > 0,
        "expected function-address relocations in .debug_info"
    );

    let rows = line_rows(&bytes);
    assert!(!rows.is_empty(), "expected line-table rows");
    assert!(
        rows.iter().all(|(path, _, _)| path.ends_with("Sample.tgl")),
        "rows: {rows:?}"
    );
    assert!(
        rows.iter()
            .any(|(_, line, column)| *line == Some(4) && *column >= 1),
        "expected a row for line 4; rows: {rows:?}"
    );

    let dies = subprogram_dies(&bytes);
    assert!(
        dies.iter()
            .any(|(name, decl_line)| name.contains("Main.main") && *decl_line == Some(2)),
        "subprogram DIEs: {dies:?}"
    );
    assert!(
        dies.iter().any(|(name, _)| name == "<entry wrapper>"),
        "subprogram DIEs: {dies:?}"
    );
}

#[test]
fn debug_object_skips_unresolved_source_locations() {
    let bytes =
        emit_object_with_debug(&handcrafted_unit(), &SourceMap::new()).expect("debug emission");
    assert!(
        line_rows(&bytes).is_empty(),
        "unresolved files must not produce rows"
    );
    let dies = subprogram_dies(&bytes);
    assert_eq!(dies.len(), 1);
    assert_eq!(dies[0].1, None, "unexpected declaration line: {dies:?}");

    let mut sources = SourceMap::new();
    let file = sources
        .add_file("a.tgl", "x")
        .expect("source file fits in the source map");
    let out_of_range = SourceSpan::new(file, 10, 10).expect("valid span");
    let bytes = emit_object_with_debug(&handcrafted_unit_with_span(out_of_range), &sources)
        .expect("debug emission");
    assert!(
        line_rows(&bytes).is_empty(),
        "out-of-range offsets must not produce rows"
    );
    let dies = subprogram_dies(&bytes);
    assert_eq!(dies[0].1, None, "unexpected declaration line: {dies:?}");
}

#[test]
fn debug_emission_is_deterministic_for_the_same_unit() {
    let (unit, sources) = debug_mir(DEBUG_SAMPLE);
    let first = emit_object_with_debug(&unit, &sources).expect("first debug emission");
    let second = emit_object_with_debug(&unit, &sources).expect("second debug emission");
    assert_eq!(first, second);
}

#[test]
fn plain_objects_do_not_include_debug_sections() {
    let bytes = emit_object(&handcrafted_unit()).expect("object emission");
    let names = section_names(&bytes);
    assert!(
        !names.iter().any(|name| name.starts_with(".debug")),
        "unexpected debug sections: {names:?}"
    );
}

#[test]
fn extern_declarations_reference_imported_c_symbols() {
    let unit = mir_from_source(
        r#"class Native {
    @Extern("tegal_add")
    static int add(int left, int right);
}

class Main {
    public static void main(String[] args) {
        int value = 0;
        unsafe {
            value = Native.add(1, 2);
        }
        System.out.println(value);
    }
}
"#,
    );
    let bytes = emit_object(&unit).expect("object emission");
    let file = object::File::parse(bytes.as_slice()).expect("emitted object parses");
    let extern_symbols: Vec<_> = file
        .symbols()
        .filter(|symbol| symbol.name() == Ok("tegal_add"))
        .collect();
    assert_eq!(extern_symbols.len(), 1, "expected one 'tegal_add' symbol");
    assert!(
        extern_symbols[0].is_undefined(),
        "@Extern symbols must be imported, not defined, by the Tegal object"
    );
}

#[test]
fn extern_data_references_imported_c_symbols() {
    let unit = mir_from_source(
        r#"class Native {
    @Extern("tegal_counter")
    static int counter;
}

class Main {
    public static void main(String[] args) {
        int value = 0;
        unsafe {
            Native.counter = 4;
            value = Native.counter;
        }
        System.out.println(value);
    }
}
"#,
    );
    let bytes = emit_object(&unit).expect("object emission");
    let file = object::File::parse(bytes.as_slice()).expect("emitted object parses");
    let extern_symbols: Vec<_> = file
        .symbols()
        .filter(|symbol| symbol.name() == Ok("tegal_counter"))
        .collect();
    assert_eq!(
        extern_symbols.len(),
        1,
        "expected one 'tegal_counter' symbol"
    );
    assert!(
        extern_symbols[0].is_undefined(),
        "@Extern data symbols must be imported, not defined, by the Tegal object"
    );
    assert_eq!(extern_symbols[0].kind(), object::SymbolKind::Data);
}
