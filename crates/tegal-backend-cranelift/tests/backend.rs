//! Integration tests for Cranelift object-file emission.

use object::{Object, ObjectSection, ObjectSymbol};
use tegal_backend_cranelift::emit_object;
use tegal_mir::{
    MirBlock, MirBlockId, MirConst, MirFunction, MirFunctionId, MirInstruction, MirLocal,
    MirLocalId, MirTerminator, MirType, MirUnit,
};
use tegal_parser::parse;
use tegal_source::{FileId, SourceSpan};
use tegal_typeck::check;

fn span() -> SourceSpan {
    SourceSpan::new(FileId::new(0), 0, 0).expect("valid span")
}

fn handcrafted_unit() -> MirUnit {
    let local = MirLocalId::new(0);
    MirUnit {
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
            }],
            return_type: MirType::Int,
            blocks: vec![MirBlock {
                id: MirBlockId::new(0),
                instructions: vec![MirInstruction::Const {
                    dest: local,
                    value: MirConst::Integer(7),
                    span: span(),
                }],
                terminator: MirTerminator::Return {
                    value: Some(local),
                    span: span(),
                },
            }],
            span: span(),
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
