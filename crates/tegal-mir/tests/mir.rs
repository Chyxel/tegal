//! Integration tests for MIR lowering, dumps, and rejection diagnostics.

use tegal_diagnostics::Diagnostic;
use tegal_mir::{
    MirBinaryOp, MirBlockId, MirCallee, MirConst, MirFunction, MirFunctionId, MirInstruction,
    MirLocalId, MirObjectStorage, MirReleaseKind, MirTerminator, MirType, MirUnit, dump, lower,
};
use tegal_parser::parse;
use tegal_source::FileId;
use tegal_typeck::{check, check_program};

const HELLO_WORLD: &str = r#"package com.example;

public class Main {
    public static void main(String[] args) {
        System.out.println("Hello, Tegal!");
    }
}
"#;

const SUM_PROGRAM: &str = r#"class Main {
    static int sum(int n) {
        int total = 0;
        int i = 1;
        while (i <= n) {
            total = total + i;
            i = i + 1;
        }
        return total;
    }

    public static void main(String[] args) {
        System.out.println(sum(10));
    }
}
"#;

const WIDEN_PROGRAM: &str = r#"class Main {
    static long widen(int x) {
        long big = x;
        double d = big;
        return big + 1;
    }

    public static void main(String[] args) {
        System.out.println(widen(2));
    }
}
"#;

const LOOP_PROGRAM: &str = r#"class Main {
    static int firstOver(int limit) {
        int i = 0;
        while (true) {
            i = i + 1;
            if (i > limit) {
                break;
            }
            if (i == 1) {
                continue;
            }
        }
        return i;
    }

    public static void main(String[] args) {
        System.out.println(firstOver(5));
    }
}
"#;

fn lower_source(source: &str) -> Result<MirUnit, Vec<Diagnostic>> {
    let (ast, parse_diagnostics) = parse(FileId::new(0), source).into_parts();
    let parse_messages: Vec<(String, String)> = parse_diagnostics
        .iter()
        .map(|diagnostic| {
            (
                diagnostic.code().as_str().to_owned(),
                diagnostic.message().to_owned(),
            )
        })
        .collect();
    assert!(
        parse_diagnostics.is_empty(),
        "unexpected parse diagnostics: {parse_messages:?}"
    );
    let (unit, diagnostics) = check(&ast).into_parts();
    let check_messages: Vec<(String, String)> = diagnostics
        .iter()
        .map(|diagnostic| {
            (
                diagnostic.code().as_str().to_owned(),
                diagnostic.message().to_owned(),
            )
        })
        .collect();
    assert!(
        diagnostics.is_empty(),
        "unexpected semantic diagnostics: {check_messages:?}"
    );
    lower(&unit)
}

fn mir_ok(source: &str) -> MirUnit {
    lower_source(source).unwrap_or_else(|diagnostics| {
        let messages: Vec<(String, String)> = diagnostics
            .iter()
            .map(|diagnostic| {
                (
                    diagnostic.code().as_str().to_owned(),
                    diagnostic.message().to_owned(),
                )
            })
            .collect();
        panic!("unexpected MIR diagnostics: {messages:?}")
    })
}

fn mir_program(sources: &[&str]) -> Result<MirUnit, Vec<Diagnostic>> {
    let mut units = Vec::with_capacity(sources.len());
    for (index, source) in sources.iter().enumerate() {
        let (ast, diagnostics) = parse(FileId::new(index as u32), source).into_parts();
        assert!(
            diagnostics.is_empty(),
            "unexpected parse diagnostics: {:?}",
            diagnostics
                .iter()
                .map(|diagnostic| diagnostic.code().as_str())
                .collect::<Vec<_>>()
        );
        units.push(ast);
    }
    let (unit, diagnostics) = check_program(&units).into_parts();
    assert!(
        diagnostics.is_empty(),
        "unexpected semantic diagnostics: {:?}",
        diagnostics
            .iter()
            .map(|diagnostic| diagnostic.code().as_str())
            .collect::<Vec<_>>()
    );
    lower(&unit)
}

fn mir_program_ok(sources: &[&str]) -> MirUnit {
    mir_program(sources).unwrap_or_else(|diagnostics| {
        let messages: Vec<String> = diagnostics
            .iter()
            .map(|diagnostic| diagnostic.code().as_str().to_owned())
            .collect();
        panic!("unexpected MIR diagnostics: {messages:?}")
    })
}

fn mir_program_errors(sources: &[&str]) -> Vec<(String, String)> {
    mir_program(sources)
        .expect_err("expected MIR errors")
        .iter()
        .map(|diagnostic| {
            (
                diagnostic.code().as_str().to_owned(),
                diagnostic.message().to_owned(),
            )
        })
        .collect()
}

fn lower_errors(source: &str) -> Vec<(String, String)> {
    let diagnostics = lower_source(source).expect_err("expected MIR errors");
    diagnostics
        .iter()
        .map(|diagnostic| {
            (
                diagnostic.code().as_str().to_owned(),
                diagnostic.message().to_owned(),
            )
        })
        .collect()
}

fn function<'a>(unit: &'a MirUnit, name: &str) -> &'a MirFunction {
    unit.functions
        .iter()
        .find(|function| function.name == name)
        .unwrap_or_else(|| panic!("missing MIR function '{name}'"))
}

fn entry_wrapper(unit: &MirUnit) -> &MirFunction {
    unit.functions
        .iter()
        .find(|function| function.symbol == "main")
        .expect("missing exported entry wrapper")
}

fn block(function: &MirFunction, index: u32) -> &tegal_mir::MirBlock {
    function
        .block(MirBlockId::new(index))
        .unwrap_or_else(|| panic!("missing block b{index} in '{}'", function.name))
}

fn local_type(function: &MirFunction, id: MirLocalId) -> MirType {
    function
        .local(id)
        .unwrap_or_else(|| panic!("missing local #{} in '{}'", id.raw(), function.name))
        .ty
}

#[test]
fn hello_world_dump_is_stable_and_shows_entry_wrapper() {
    let unit = mir_ok(HELLO_WORLD);
    let expected = "\
mir
  function #0 tegal_fn_0 Main.main(local#0: ref): void
    local#0 args: ref
    local#1: ref
    block b0
      local#1 = const string(\"Hello, Tegal!\")
      println local#1
      return
  function #1 tegal_fn_1 Main.<default constructor>(local#0: ref): void
    local#0 this: ref
    block b0
      return
  function #2 main <entry wrapper>(): int exported
    local#0 args: ref
    local#1: int
    block b0
      local#0 = const null
      local#1 = const int(0)
      _ = call fn#0 tegal_fn_0(local#0)
      return local#1
";
    assert_eq!(dump::unit(&unit), expected);
    assert_eq!(dump::unit(&mir_ok(HELLO_WORLD)), expected);
}

#[test]
fn cross_module_calls_lower_to_function_calls() {
    const MATH: &str = r#"package app;

public class Math {
    public static int add(int left, int right) {
        return left + right;
    }
}
"#;
    const MAIN: &str = r#"package app;

import app.Math;

public class Main {
    public static void main(String[] args) {
        System.out.println(Math.add(20, 22));
    }
}
"#;
    let unit = mir_program_ok(&[MATH, MAIN]);
    let add = function(&unit, "Math.add");
    let main = function(&unit, "Main.main");
    let wrapper = entry_wrapper(&unit);
    assert_eq!(wrapper.name, "<entry wrapper>");

    let call = block(main, 0)
        .instructions
        .iter()
        .find_map(|instruction| match instruction {
            MirInstruction::Call {
                callee, arguments, ..
            } => Some((*callee, arguments.len())),
            _ => None,
        })
        .expect("call to Math.add in Main.main");
    assert_eq!(call, (MirCallee::Function(add.id), 2));
    let dumped = dump::unit(&unit);
    assert!(dumped.contains("Math.add"));
    assert!(dumped.contains("Main.main"));
    assert!(dumped.contains("<entry wrapper>"));
}

#[test]
fn lowering_is_deterministic() {
    let first = mir_ok(SUM_PROGRAM);
    let second = mir_ok(SUM_PROGRAM);
    assert_eq!(first, second);
    assert_eq!(dump::unit(&first), dump::unit(&second));
}

#[test]
fn helpers_calls_and_entry_wrapper_reference_function_ids() {
    let unit = mir_ok(SUM_PROGRAM);
    assert_eq!(unit.functions.len(), 4);

    let sum = function(&unit, "Main.sum");
    assert_eq!(sum.id, MirFunctionId::new(0));
    assert_eq!(sum.symbol, "tegal_fn_0");
    assert!(!sum.exported);
    assert_eq!(sum.return_type, MirType::Int);
    assert_eq!(sum.parameters, vec![MirLocalId::new(0)]);
    assert_eq!(local_type(sum, MirLocalId::new(0)), MirType::Int);

    let main = function(&unit, "Main.main");
    assert_eq!(main.id, MirFunctionId::new(1));
    assert!(!main.exported);
    let call = main
        .blocks
        .iter()
        .flat_map(|block| &block.instructions)
        .find_map(|instruction| match instruction {
            MirInstruction::Call {
                dest,
                callee,
                arguments,
                ..
            } => Some((*dest, *callee, arguments.clone())),
            _ => None,
        })
        .expect("call to Main.sum in Main.main");
    assert_eq!(call.1, MirCallee::Function(sum.id));
    assert_eq!(call.2.len(), 1);
    let dest = call.0.expect("non-void call destination");
    assert_eq!(local_type(main, dest), MirType::Int);

    let default_constructor = function(&unit, "Main.<default constructor>");
    assert_eq!(default_constructor.id, MirFunctionId::new(2));
    assert_eq!(default_constructor.parameters.len(), 1);
    assert_eq!(
        local_type(default_constructor, default_constructor.parameters[0]),
        MirType::Reference
    );

    let wrapper = entry_wrapper(&unit);
    assert_eq!(wrapper.id, MirFunctionId::new(3));
    assert_eq!(wrapper.symbol, "main");
    assert!(wrapper.exported);
    assert_eq!(wrapper.return_type, MirType::Int);
    assert!(wrapper.parameters.is_empty());
    let terminator = &block(wrapper, 0).terminator;
    let MirTerminator::Return {
        value: Some(value), ..
    } = terminator
    else {
        panic!("entry wrapper must return a value, found {terminator:?}");
    };
    assert_eq!(local_type(wrapper, *value), MirType::Int);
}

#[test]
fn literals_lower_to_typed_constant_instructions() {
    let unit = mir_ok(
        r#"class Main {
    public static void main(String[] args) {
        System.out.println("hi");
        System.out.println(true);
        System.out.println('Z');
        System.out.println(2.5);
        System.out.println(5000000000);
    }
}
"#,
    );
    let main = function(&unit, "Main.main");
    let entry = block(main, 0);
    let constants: Vec<(&MirConst, MirType)> = entry
        .instructions
        .iter()
        .filter_map(|instruction| match instruction {
            MirInstruction::Const { dest, value, .. } => Some((value, local_type(main, *dest))),
            _ => None,
        })
        .collect();
    assert_eq!(
        constants,
        vec![
            (&MirConst::String("hi".to_owned()), MirType::Reference),
            (&MirConst::Boolean(true), MirType::Boolean),
            (&MirConst::Char('Z'), MirType::Char),
            (&MirConst::Float(2.5), MirType::Double),
            (&MirConst::Integer(5_000_000_000), MirType::Long),
        ]
    );
    let prints = entry
        .instructions
        .iter()
        .filter(|instruction| matches!(instruction, MirInstruction::Print { newline: true, .. }))
        .count();
    assert_eq!(prints, 5);
}

#[test]
fn numeric_widening_inserts_cast_instructions() {
    let unit = mir_ok(WIDEN_PROGRAM);
    let widen = function(&unit, "Main.widen");
    let casts: Vec<(MirType, MirType)> = block(widen, 0)
        .instructions
        .iter()
        .filter_map(|instruction| match instruction {
            MirInstruction::Cast { dest, source, .. } => {
                Some((local_type(widen, *source), local_type(widen, *dest)))
            }
            _ => None,
        })
        .collect();
    assert!(casts.contains(&(MirType::Int, MirType::Long)), "{casts:?}");
    assert!(
        casts.contains(&(MirType::Long, MirType::Double)),
        "{casts:?}"
    );
    assert_eq!(local_type(widen, MirLocalId::new(1)), MirType::Long);
    assert_eq!(local_type(widen, MirLocalId::new(4)), MirType::Double);
    assert!(dump::unit(&unit).contains("(int -> long)"));
    assert!(dump::unit(&unit).contains("(long -> double)"));
}

#[test]
fn control_flow_lowers_while_if_break_and_continue_to_branches() {
    let unit = mir_ok(LOOP_PROGRAM);
    let first_over = function(&unit, "Main.firstOver");
    assert_eq!(first_over.blocks.len(), 10);

    let entry = block(first_over, 0);
    assert!(
        matches!(
            &entry.terminator,
            MirTerminator::Jump { target, .. } if *target == MirBlockId::new(1)
        ),
        "entry block must jump to the condition block, found {:?}",
        entry.terminator
    );

    let condition = block(first_over, 1);
    let MirTerminator::Branch {
        condition: cond_local,
        then_block,
        else_block,
        ..
    } = &condition.terminator
    else {
        panic!(
            "while condition must branch, found {:?}",
            condition.terminator
        );
    };
    assert_eq!(local_type(first_over, *cond_local), MirType::Boolean);
    assert_eq!(*then_block, MirBlockId::new(2));
    assert_eq!(*else_block, MirBlockId::new(3));

    let break_jump = &block(first_over, 4).terminator;
    assert!(
        matches!(
            break_jump,
            MirTerminator::Jump { target, .. } if *target == MirBlockId::new(3)
        ),
        "break must jump to the loop exit block, found {break_jump:?}"
    );
    let continue_jump = &block(first_over, 7).terminator;
    assert!(
        matches!(
            continue_jump,
            MirTerminator::Jump { target, .. } if *target == MirBlockId::new(1)
        ),
        "continue must jump to the loop condition block, found {continue_jump:?}"
    );
    let loop_back = &block(first_over, 9).terminator;
    assert!(
        matches!(
            loop_back,
            MirTerminator::Jump { target, .. } if *target == MirBlockId::new(1)
        ),
        "loop body must jump back to the condition block, found {loop_back:?}"
    );

    let comparisons: Vec<MirBinaryOp> = first_over
        .blocks
        .iter()
        .flat_map(|block| &block.instructions)
        .filter_map(|instruction| match instruction {
            MirInstruction::Binary { operator, .. } => Some(*operator),
            _ => None,
        })
        .filter(|operator| matches!(operator, MirBinaryOp::Greater | MirBinaryOp::Equal))
        .collect();
    assert!(
        comparisons.contains(&MirBinaryOp::Greater),
        "{comparisons:?}"
    );
    assert!(comparisons.contains(&MirBinaryOp::Equal), "{comparisons:?}");
}

#[test]
fn no_argument_main_is_accepted_without_entry_arguments() {
    let unit = mir_ok("class A { static void main() { System.out.println(\"ok\"); } }\n");
    let main = function(&unit, "A.main");
    assert!(main.parameters.is_empty());
    let wrapper = entry_wrapper(&unit);
    assert_eq!(wrapper.blocks.len(), 1);
    let MirTerminator::Return {
        value: Some(value), ..
    } = &block(wrapper, 0).terminator
    else {
        panic!("entry wrapper must return zero");
    };
    assert_eq!(local_type(wrapper, *value), MirType::Int);
    let call = block(wrapper, 0)
        .instructions
        .iter()
        .find_map(|instruction| match instruction {
            MirInstruction::Call {
                callee, arguments, ..
            } => Some((*callee, arguments.len())),
            _ => None,
        })
        .expect("entry wrapper call");
    assert_eq!(call, (MirCallee::Function(main.id), 0));
    assert_eq!(block(wrapper, 0).instructions.len(), 2);
}

#[test]
fn multiple_main_across_modules_reports_e3002() {
    let errors = mir_program_errors(&[
        "package app;\n\nclass A { public static void main() {} }\n",
        "package app;\n\nclass B { public static void main() {} }\n",
    ]);
    assert!(
        errors.iter().all(|(code, _)| code == "TGL-E3002"),
        "unexpected diagnostic codes: {errors:?}"
    );
    assert!(
        errors
            .iter()
            .any(|(_, message)| message.contains("multiple 'main'")),
        "expected a multiple-main error in {errors:?}"
    );
}

#[test]
fn entry_point_problems_report_e3002() {
    let cases: [(&str, &str); 5] = [
        (
            "class A { static void helper() {} }\n",
            "no 'main' function",
        ),
        (
            "class A { static void main() {} }\nclass B { static void main() {} }\n",
            "multiple 'main'",
        ),
        (
            "class A { public void main() {} }\n",
            "must be a static method",
        ),
        (
            "class A { public static int main(String[] args) { return 0; } }\n",
            "must return void",
        ),
        (
            "class A { static void main(int x) {} }\n",
            "must take no parameters",
        ),
    ];
    for (source, expected_message) in cases {
        let errors = lower_errors(source);
        assert!(
            errors.iter().all(|(code, _)| code == "TGL-E3002"),
            "unexpected diagnostic codes for {source:?}: {errors:?}"
        );
        assert!(
            errors
                .iter()
                .any(|(_, message)| message.contains(expected_message)),
            "expected '{expected_message}' in {errors:?}"
        );
    }
}

#[test]
fn object_construction_fields_and_static_globals_lower() {
    const PROGRAM: &str = r#"class Base {
    int baseField;
    Base(int value) { this.baseField = value; }
    int compute() { return this.baseField; }
}
class Derived extends Base {
    int extra;
    static int counter = 5;
    Derived(int baseValue, int extraValue) {
        super(baseValue);
        this.extra = extraValue;
    }
    int compute() { return this.extra; }
}
class Main {
    public static void main(String[] args) {
        Base object = new Derived(1, 2);
        System.out.println(object.compute());
        System.out.println(Derived.counter);
    }
}
"#;
    let unit = mir_ok(PROGRAM);
    assert_eq!(unit.globals.len(), 1);
    let global = &unit.globals[0];
    assert_eq!(global.id.raw(), 0);
    assert_eq!(global.symbol, "tegal_global_0");
    assert_eq!(global.name, "Derived.counter");
    assert_eq!(global.ty, MirType::Int);
    assert_eq!(global.initializer, MirConst::Integer(5));

    let base_constructor = function(&unit, "Base.Base");
    assert_eq!(base_constructor.parameters.len(), 2);
    let this_local = base_constructor.parameters[0];
    assert_eq!(local_type(base_constructor, this_local), MirType::Reference);
    assert_eq!(
        base_constructor
            .local(this_local)
            .and_then(|local| local.name.as_deref()),
        Some("this")
    );
    let base_store = base_constructor
        .blocks
        .iter()
        .flat_map(|block| &block.instructions)
        .find_map(|instruction| match instruction {
            MirInstruction::StoreField { object, offset, .. } => Some((*object, *offset)),
            _ => None,
        })
        .expect("store of the base field in Base.Base");
    assert_eq!(base_store, (this_local, 8));

    let derived_constructor = function(&unit, "Derived.Derived");
    let derived_instructions: Vec<&MirInstruction> = derived_constructor
        .blocks
        .iter()
        .flat_map(|block| &block.instructions)
        .collect();
    assert!(
        derived_instructions.iter().any(|instruction| matches!(
            instruction,
            MirInstruction::Call { callee: MirCallee::Function(id), arguments, .. }
                if unit.function(*id).is_some_and(|function| function.name == "Base.Base")
                    && arguments.first() == Some(&derived_constructor.parameters[0])
                    && arguments.len() == 2
        )),
        "Derived.Derived must call its superclass constructor with this"
    );
    assert!(
        derived_instructions.iter().any(|instruction| matches!(
            instruction,
            MirInstruction::StoreField { offset: 16, .. }
        )),
        "derived field must live at offset 16"
    );

    let main = function(&unit, "Main.main");
    let main_instructions: Vec<&MirInstruction> = main
        .blocks
        .iter()
        .flat_map(|block| &block.instructions)
        .collect();
    let (new_dest, type_id, size) = main_instructions
        .iter()
        .find_map(|instruction| match instruction {
            MirInstruction::NewObject {
                dest,
                type_id,
                size,
                ..
            } => Some((*dest, *type_id, *size)),
            _ => None,
        })
        .expect("new Derived");
    assert_eq!(type_id, 1, "Derived is type #1");
    assert_eq!(size, 24, "8-byte header plus two instance fields");
    assert_eq!(local_type(main, new_dest), MirType::Reference);
    assert!(
        main_instructions.iter().any(|instruction| matches!(
            instruction,
            MirInstruction::Call { callee: MirCallee::Function(id), arguments, .. }
                if arguments.first() == Some(&new_dest)
                    && unit.function(*id).is_some_and(|function| function.name == "Derived.Derived")
        )),
        "new Derived must call the Derived constructor with the new reference"
    );
    assert!(
        main_instructions
            .iter()
            .any(|instruction| matches!(instruction, MirInstruction::CheckNonNull { .. }))
    );
    assert!(main_instructions.iter().any(|instruction| matches!(
        instruction,
        MirInstruction::LoadGlobal { global: id, .. } if *id == global.id
    )));

    let dispatcher = function(&unit, "Base.compute <dispatch>");
    let type_load = dispatcher.blocks[0]
        .instructions
        .first()
        .expect("dispatcher loads the type id");
    assert!(matches!(
        type_load,
        MirInstruction::LoadField { object, offset: 0, .. } if *object == dispatcher.parameters[0]
    ));
    let dispatched: Vec<String> = dispatcher
        .blocks
        .iter()
        .flat_map(|block| &block.instructions)
        .filter_map(|instruction| match instruction {
            MirInstruction::Call {
                callee: MirCallee::Function(id),
                ..
            } => unit.function(*id).map(|function| function.name.clone()),
            _ => None,
        })
        .collect();
    assert!(
        dispatched.iter().any(|name| name == "Base.compute"),
        "{dispatched:?}"
    );
    assert!(
        dispatched.iter().any(|name| name == "Derived.compute"),
        "{dispatched:?}"
    );
    assert!(
        dispatcher
            .blocks
            .iter()
            .any(|block| matches!(block.terminator, MirTerminator::Trap { .. }))
    );
}

#[test]
fn static_fields_and_defaults_lower_to_globals() {
    const PROGRAM: &str = r#"class Settings {
    static boolean flag;
    static int counter;
    static char letter = 'z';
    static double ratio = -1.5;
    static long big = 9000000000;
    static String? label;
}
class Main {
    static int run() {
        Settings.counter = Settings.counter + 1;
        return Settings.counter;
    }
    public static void main(String[] args) {
        System.out.println(run());
    }
}
"#;
    let unit = mir_ok(PROGRAM);
    let globals: Vec<(String, String, MirType, MirConst)> = unit
        .globals
        .iter()
        .map(|global| {
            (
                global.name.clone(),
                global.symbol.clone(),
                global.ty,
                global.initializer.clone(),
            )
        })
        .collect();
    assert_eq!(
        globals,
        vec![
            (
                "Settings.flag".to_owned(),
                "tegal_global_0".to_owned(),
                MirType::Boolean,
                MirConst::Boolean(false),
            ),
            (
                "Settings.counter".to_owned(),
                "tegal_global_1".to_owned(),
                MirType::Int,
                MirConst::Integer(0),
            ),
            (
                "Settings.letter".to_owned(),
                "tegal_global_2".to_owned(),
                MirType::Char,
                MirConst::Char('z'),
            ),
            (
                "Settings.ratio".to_owned(),
                "tegal_global_3".to_owned(),
                MirType::Double,
                MirConst::Float(-1.5),
            ),
            (
                "Settings.big".to_owned(),
                "tegal_global_4".to_owned(),
                MirType::Long,
                MirConst::Integer(9_000_000_000),
            ),
            (
                "Settings.label".to_owned(),
                "tegal_global_5".to_owned(),
                MirType::Reference,
                MirConst::Null,
            ),
        ]
    );
    let run = function(&unit, "Main.run");
    let instructions: Vec<&MirInstruction> = run
        .blocks
        .iter()
        .flat_map(|block| &block.instructions)
        .collect();
    assert!(instructions.iter().any(|instruction| matches!(
        instruction,
        MirInstruction::LoadGlobal { global: id, .. } if id.raw() == 1
    )));
    assert!(instructions.iter().any(|instruction| matches!(
        instruction,
        MirInstruction::StoreGlobal { global: id, .. } if id.raw() == 1
    )));
}

#[test]
fn unsupported_static_initializers_and_struct_fields_report_e3001() {
    let cases: [(&str, &str); 3] = [
        (
            r#"class A {
    static int counter = 1 + 2;
}
class Main {
    public static void main(String[] args) {}
}
"#,
            "static field 'counter' initializer is not a compile-time constant supported by code generation yet",
        ),
        (
            r#"struct Pair {
    int first;
    int second;
}
class Box {
    Pair pair;
}
class Main {
    public static void main(String[] args) {}
}
"#,
            "field 'pair' of type 'Pair' is not supported by code generation yet",
        ),
        (
            r#"struct Pair {
    int first;
}
class Box {
    static Pair pair;
}
class Main {
    public static void main(String[] args) {}
}
"#,
            "static field 'Box.pair' has type 'Pair', which is not supported by code generation yet",
        ),
    ];
    for (source, expected_message) in cases {
        let errors = lower_errors(source);
        assert!(
            errors.iter().any(|(code, _)| code == "TGL-E3001"),
            "expected TGL-E3001 for {source:?}, found {errors:?}"
        );
        assert!(
            errors
                .iter()
                .any(|(_, message)| message.contains(expected_message)),
            "expected '{expected_message}' in {errors:?}"
        );
    }
}

#[test]
fn enum_constants_lower_to_declaration_order_ordinals() {
    const PROGRAM: &str = r#"enum Color {
    RED,
    GREEN,
    BLUE
}

class Main {
    static Color pick(Color fallback, boolean flag) {
        if (flag) {
            return Color.GREEN;
        }
        return fallback;
    }

    public static void main(String[] args) {
        Color color = pick(Color.RED, true);
        System.out.println(color == Color.GREEN);
    }
}
"#;
    let unit = mir_ok(PROGRAM);

    let pick = function(&unit, "Main.pick");
    assert_eq!(pick.return_type, MirType::Int);
    assert_eq!(local_type(pick, pick.parameters[0]), MirType::Int);
    assert_eq!(local_type(pick, pick.parameters[1]), MirType::Boolean);
    let mut ordinals: Vec<i64> = Vec::new();
    for block in &pick.blocks {
        for instruction in &block.instructions {
            if let MirInstruction::Const {
                dest,
                value: MirConst::Integer(value),
                ..
            } = instruction
            {
                assert_eq!(local_type(pick, *dest), MirType::Int);
                ordinals.push(*value);
            }
        }
    }
    ordinals.sort_unstable();
    assert_eq!(ordinals, [1], "GREEN is ordinal 1");

    let main = function(&unit, "Main.main");
    let color = main
        .locals
        .iter()
        .find(|local| local.name.as_deref() == Some("color"))
        .expect("local 'color' in Main.main");
    assert_eq!(color.ty, MirType::Int);
    let mut integers: Vec<i64> = main
        .blocks
        .iter()
        .flat_map(|block| &block.instructions)
        .filter_map(|instruction| match instruction {
            MirInstruction::Const {
                value: MirConst::Integer(value),
                ..
            } => Some(*value),
            _ => None,
        })
        .collect();
    integers.sort_unstable();
    assert_eq!(
        integers,
        [0, 1],
        "Color.RED and Color.GREEN should lower to ordinals 0 and 1"
    );
}

#[test]
fn enum_equality_lowers_to_integer_comparison() {
    const PROGRAM: &str = r#"enum Color {
    RED,
    GREEN
}

class Main {
    public static void main(String[] args) {
        Color color = Color.RED;
        System.out.println(color == Color.GREEN);
    }
}
"#;
    let unit = mir_ok(PROGRAM);
    let main = function(&unit, "Main.main");
    let comparison = main
        .blocks
        .iter()
        .flat_map(|block| &block.instructions)
        .find_map(|instruction| match instruction {
            MirInstruction::Binary {
                dest,
                operator: MirBinaryOp::Equal,
                left,
                right,
                ..
            } => Some((*dest, *left, *right)),
            _ => None,
        })
        .expect("enum equality comparison");
    let (dest, left, right) = comparison;
    assert_eq!(local_type(main, left), MirType::Int);
    assert_eq!(local_type(main, right), MirType::Int);
    assert_eq!(local_type(main, dest), MirType::Boolean);
    assert_eq!(local_type(main, MirLocalId::new(0)), MirType::Reference);
    let _ = dump::unit(&unit);
}

fn new_object_storages(function: &MirFunction) -> Vec<MirObjectStorage> {
    function
        .blocks
        .iter()
        .flat_map(|block| &block.instructions)
        .filter_map(|instruction| match instruction {
            MirInstruction::NewObject { storage, .. } => Some(*storage),
            _ => None,
        })
        .collect()
}

#[test]
fn non_escaping_object_uses_stack_storage() {
    const PROGRAM: &str = r#"class Counter {
    int value;

    Counter(int start) {
        this.value = start;
    }
}

class Main {
    static int read(Counter counter) {
        return counter.value;
    }

    public static void main(String[] args) {
        Counter counter = new Counter(3);
        counter.value = counter.value + 1;
        System.out.println(read(counter));
    }
}
"#;
    let unit = mir_ok(PROGRAM);
    let main = function(&unit, "Main.main");
    assert_eq!(
        new_object_storages(main),
        vec![MirObjectStorage::Stack],
        "counter never outlives Main.main"
    );
    assert!(
        dump::unit(&unit).contains("new stack type#"),
        "MIR dump must show stack storage"
    );
}

#[test]
fn returned_object_uses_heap_storage() {
    const PROGRAM: &str = r#"class Box {
    int value;

    Box(int value) {
        this.value = value;
    }
}

class Main {
    static Box make() {
        return new Box(7);
    }

    public static void main(String[] args) {
        Box box = make();
        System.out.println(box.value);
    }
}
"#;
    let unit = mir_ok(PROGRAM);
    let make = function(&unit, "Main.make");
    assert_eq!(new_object_storages(make), vec![MirObjectStorage::Heap]);
}

#[test]
fn object_passed_to_escaping_parameter_uses_heap_storage() {
    const PROGRAM: &str = r#"class Box {
    int value;

    Box(int value) {
        this.value = value;
    }
}

class Main {
    static Box keep(Box box) {
        return box;
    }

    public static void main(String[] args) {
        Box box = new Box(1);
        Box kept = keep(box);
        System.out.println(kept.value);
    }
}
"#;
    let unit = mir_ok(PROGRAM);
    let main = function(&unit, "Main.main");
    assert_eq!(
        new_object_storages(main),
        vec![MirObjectStorage::Heap],
        "keep returns its parameter, so the argument escapes"
    );
}

#[test]
fn object_allocated_in_loop_uses_heap_storage() {
    const PROGRAM: &str = r#"class Box {
    int value;

    Box(int value) {
        this.value = value;
    }
}

class Main {
    public static void main(String[] args) {
        int i = 0;
        while (i < 3) {
            Box box = new Box(i);
            i = i + box.value + 1;
        }
        System.out.println(i);
    }
}
"#;
    let unit = mir_ok(PROGRAM);
    let main = function(&unit, "Main.main");
    assert_eq!(
        new_object_storages(main),
        vec![MirObjectStorage::Heap],
        "a loop block may execute the allocation more than once"
    );
}

#[test]
fn explicit_heap_local_uses_heap_storage() {
    const PROGRAM: &str = r#"class Box {
    int value;

    Box(int value) {
        this.value = value;
    }
}

class Main {
    static Box make() {
        heap Box box = new Box(1);
        return box;
    }

    public static void main(String[] args) {
        heap Box box = new Box(2);
        System.out.println(box.value + make().value);
    }
}
"#;
    let unit = mir_ok(PROGRAM);
    let main = function(&unit, "Main.main");
    let make = function(&unit, "Main.make");
    assert_eq!(
        new_object_storages(main),
        vec![MirObjectStorage::Heap],
        "explicit heap storage must not be moved to the stack"
    );
    assert_eq!(new_object_storages(make), vec![MirObjectStorage::Heap]);
    assert!(dump::unit(&unit).contains("new heap type#"));
}

#[test]
fn explicit_stack_local_uses_stack_storage() {
    const PROGRAM: &str = r#"class Box {
    int value;

    Box(int value) {
        this.value = value;
    }
}

class Main {
    public static void main(String[] args) {
        stack Box box = new Box(1);
        System.out.println(box.value);
    }
}
"#;
    let unit = mir_ok(PROGRAM);
    let main = function(&unit, "Main.main");
    assert_eq!(new_object_storages(main), vec![MirObjectStorage::Stack]);
    assert!(dump::unit(&unit).contains("new stack type#"));
}

#[test]
fn explicit_inline_local_uses_inline_storage() {
    const PROGRAM: &str = r#"class Box {
    int value;

    Box(int value) {
        this.value = value;
    }
}

class Main {
    public static void main(String[] args) {
        inline var box = new Box(1);
        System.out.println(box.value);
    }
}
"#;
    let unit = mir_ok(PROGRAM);
    let main = function(&unit, "Main.main");
    assert_eq!(new_object_storages(main), vec![MirObjectStorage::Inline]);
    assert!(dump::unit(&unit).contains("new inline type#"));
}

#[test]
fn escaping_explicit_stack_local_is_rejected() {
    const PROGRAM: &str = r#"class Box {
    int value;

    Box(int value) {
        this.value = value;
    }
}

class Main {
    static Box make() {
        stack Box box = new Box(1);
        return box;
    }

    public static void main(String[] args) {
        System.out.println(Main.make().value);
    }
}
"#;
    let diagnostics = lower_source(PROGRAM).expect_err("escaping stack local must fail");
    assert!(
        diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code().as_str() == "TGL-E2030"),
        "expected TGL-E2030 in {:?}",
        diagnostics
            .iter()
            .map(|diagnostic| (diagnostic.code().as_str(), diagnostic.message()))
            .collect::<Vec<_>>()
    );
}

#[test]
fn escaping_explicit_inline_local_is_rejected() {
    const PROGRAM: &str = r#"class Box {
    int value;

    Box(int value) {
        this.value = value;
    }
}

class Main {
    static Box make() {
        inline Box box = new Box(1);
        return box;
    }

    public static void main(String[] args) {
        System.out.println(Main.make().value);
    }
}
"#;
    let diagnostics = lower_source(PROGRAM).expect_err("escaping inline local must fail");
    assert!(
        diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code().as_str() == "TGL-E2030"),
        "expected TGL-E2030 in {:?}",
        diagnostics
            .iter()
            .map(|diagnostic| (diagnostic.code().as_str(), diagnostic.message()))
            .collect::<Vec<_>>()
    );
}

#[test]
fn explicit_stack_local_in_loop_is_rejected() {
    const PROGRAM: &str = r#"class Box {
    int value;

    Box(int value) {
        this.value = value;
    }
}

class Main {
    public static void main(String[] args) {
        int i = 0;
        while (i < 3) {
            stack Box box = new Box(i);
            i = i + box.value + 1;
        }
        System.out.println(i);
    }
}
"#;
    let diagnostics = lower_source(PROGRAM).expect_err("stack local in loop must fail");
    assert!(
        diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code().as_str() == "TGL-E2030"),
        "expected TGL-E2030 in {:?}",
        diagnostics
            .iter()
            .map(|diagnostic| (diagnostic.code().as_str(), diagnostic.message()))
            .collect::<Vec<_>>()
    );
}

fn free_objects(function: &MirFunction) -> Vec<MirLocalId> {
    function
        .blocks
        .iter()
        .flat_map(|block| &block.instructions)
        .filter_map(|instruction| match instruction {
            MirInstruction::FreeObject { object, .. } => Some(*object),
            _ => None,
        })
        .collect()
}

#[test]
fn non_escaping_explicit_heap_local_is_freed_before_return() {
    const PROGRAM: &str = r#"class Box {
    int value;

    Box(int value) {
        this.value = value;
    }
}

class Main {
    public static void main(String[] args) {
        heap Box box = new Box(1);
        System.out.println(box.value);
    }
}
"#;
    let unit = mir_ok(PROGRAM);
    let main = function(&unit, "Main.main");
    assert_eq!(new_object_storages(main), vec![MirObjectStorage::Heap]);
    assert_eq!(free_objects(main).len(), 1);
    assert!(
        dump::unit(&unit).contains("free local#"),
        "MIR dump must show deterministic deallocation"
    );
    let return_blocks = main
        .blocks
        .iter()
        .filter(|block| matches!(block.terminator, MirTerminator::Return { .. }))
        .count();
    assert_eq!(
        free_objects(main).len(),
        return_blocks,
        "every return path must free the non-escaping heap object"
    );
}

#[test]
fn escaping_explicit_heap_local_is_not_freed() {
    const PROGRAM: &str = r#"class Box {
    int value;

    Box(int value) {
        this.value = value;
    }
}

class Main {
    static Box make() {
        heap Box box = new Box(1);
        return box;
    }

    public static void main(String[] args) {
        System.out.println(Main.make().value);
    }
}
"#;
    let unit = mir_ok(PROGRAM);
    let make = function(&unit, "Main.make");
    assert_eq!(new_object_storages(make), vec![MirObjectStorage::Heap]);
    assert!(
        free_objects(make).is_empty(),
        "returned heap objects must not be freed"
    );
}

#[test]
fn explicit_heap_local_stored_in_a_field_is_not_freed() {
    const PROGRAM: &str = r#"class Box {
    int value;

    Box(int value) {
        this.value = value;
    }
}

class Holder {
    Box box;

    Holder(Box box) {
        this.box = box;
    }
}

class Main {
    public static void main(String[] args) {
        heap Box box = new Box(1);
        Holder holder = new Holder(box);
        System.out.println(holder.box.value);
    }
}
"#;
    let unit = mir_ok(PROGRAM);
    let main = function(&unit, "Main.main");
    assert!(
        free_objects(main).is_empty(),
        "objects stored into a field escape and must not be freed"
    );
}

#[test]
fn explicit_heap_local_in_nested_block_is_freed_at_scope_exit() {
    const PROGRAM: &str = r#"class Box {
    int value;

    Box(int value) {
        this.value = value;
    }
}

class Main {
    public static void main(String[] args) {
        int total = 0;
        {
            heap Box box = new Box(1);
            total = box.value;
        }
        System.out.println(total);
    }
}
"#;
    let unit = mir_ok(PROGRAM);
    let main = function(&unit, "Main.main");
    let block = &main.blocks[0];
    let free_index = block
        .instructions
        .iter()
        .position(|instruction| matches!(instruction, MirInstruction::FreeObject { .. }))
        .expect("nested block heap local must be freed");
    let print_index = block
        .instructions
        .iter()
        .position(|instruction| matches!(instruction, MirInstruction::Print { .. }))
        .expect("println must be lowered");
    assert_eq!(free_objects(main).len(), 1);
    assert!(
        free_index < print_index,
        "the release must happen at the nested block exit, not only before return"
    );
}

#[test]
fn explicit_heap_local_in_loop_is_freed_each_iteration() {
    const PROGRAM: &str = r#"class Box {
    int value;

    Box(int value) {
        this.value = value;
    }
}

class Main {
    public static void main(String[] args) {
        int i = 0;
        while (i < 3) {
            heap Box box = new Box(i);
            i = i + box.value + 1;
        }
        System.out.println(i);
    }
}
"#;
    let unit = mir_ok(PROGRAM);
    let main = function(&unit, "Main.main");
    assert_eq!(new_object_storages(main), vec![MirObjectStorage::Heap]);
    let frees = free_objects(main);
    assert_eq!(
        frees.len(),
        1,
        "loop-body heap local must be freed once per iteration"
    );
    assert!(
        main.blocks.iter().any(|block| {
            matches!(block.terminator, MirTerminator::Jump { .. })
                && block
                    .instructions
                    .iter()
                    .any(|instruction| matches!(instruction, MirInstruction::FreeObject { .. }))
        }),
        "the release must be emitted at the loop body exit before jumping back"
    );
}

#[test]
fn explicit_heap_local_is_freed_before_break_and_continue() {
    const PROGRAM: &str = r#"class Box {
    int value;

    Box(int value) {
        this.value = value;
    }
}

class Main {
    public static void main(String[] args) {
        int i = 0;
        while (i < 5) {
            heap Box box = new Box(i);
            if (i == 1) {
                continue;
            }
            if (i == 3) {
                break;
            }
            i = i + box.value + 1;
        }
        System.out.println(i);
    }
}
"#;
    let unit = mir_ok(PROGRAM);
    let main = function(&unit, "Main.main");
    assert_eq!(
        free_objects(main).len(),
        3,
        "normal iteration, continue, and break exits must each release the object"
    );
}

#[test]
fn explicit_heap_local_copied_to_outer_local_is_not_freed() {
    const PROGRAM: &str = r#"class Box {
    int value;

    Box(int value) {
        this.value = value;
    }
}

class Main {
    public static void main(String[] args) {
        Box outer;
        {
            heap Box box = new Box(1);
            outer = box;
        }
        System.out.println(outer.value);
    }
}
"#;
    let unit = mir_ok(PROGRAM);
    let main = function(&unit, "Main.main");
    assert!(
        free_objects(main).is_empty(),
        "a reference copied to an outer-scope local may outlive the scope exit"
    );
}

fn drop_objects(function: &MirFunction) -> Vec<(MirLocalId, MirFunctionId)> {
    function
        .blocks
        .iter()
        .flat_map(|block| &block.instructions)
        .filter_map(|instruction| match instruction {
            MirInstruction::DropObject {
                object,
                destructor: MirCallee::Function(destructor),
                ..
            } => Some((*object, *destructor)),
            _ => None,
        })
        .collect()
}

fn function_id(unit: &MirUnit, name: &str) -> MirFunctionId {
    unit.functions
        .iter()
        .find(|function| function.name == name)
        .unwrap_or_else(|| panic!("missing function '{name}'"))
        .id
}

#[test]
fn destructor_runs_at_scope_exit_for_non_escaping_allocations() {
    const PROGRAM: &str = r#"class Box {
    int value;

    Box(int value) {
        this.value = value;
    }

    void drop() {
        System.out.println(this.value);
    }
}

class Main {
    public static void main(String[] args) {
        heap Box heapBox = new Box(1);
        stack Box stackBox = new Box(2);
        Box automatic = new Box(3);
        System.out.println(heapBox.value + stackBox.value + automatic.value);
    }
}
"#;
    let unit = mir_ok(PROGRAM);
    let main = function(&unit, "Main.main");
    let drops = drop_objects(main);
    assert_eq!(
        drops.len(),
        3,
        "every non-escaping allocation with a destructor must be destroyed at scope exit"
    );
    assert_eq!(
        free_objects(main).len(),
        1,
        "only the explicit heap allocation is freed"
    );
    let box_drop = function_id(&unit, "Box.drop");
    assert!(drops.iter().all(|(_, destructor)| *destructor == box_drop));
    assert!(
        dump::unit(&unit).contains("drop local#"),
        "MIR dump must show destructor invocation"
    );
    // Destruction runs in reverse declaration order and, for the explicit
    // heap local, before the release.
    let instructions: Vec<_> = main
        .blocks
        .iter()
        .flat_map(|block| &block.instructions)
        .collect();
    let drop_positions: Vec<usize> = instructions
        .iter()
        .enumerate()
        .filter_map(|(index, instruction)| {
            matches!(instruction, MirInstruction::DropObject { .. }).then_some(index)
        })
        .collect();
    let free_position = instructions
        .iter()
        .position(|instruction| matches!(instruction, MirInstruction::FreeObject { .. }))
        .expect("free marker");
    assert!(
        drop_positions[0] < drop_positions[1] && drop_positions[1] < drop_positions[2],
        "destructors must run in reverse declaration order"
    );
    assert!(
        free_position > drop_positions[2],
        "the explicit heap allocation must be destroyed before it is freed"
    );
}

#[test]
fn destructor_chain_runs_most_derived_first() {
    const PROGRAM_OK: &str = r#"class Base {
    void drop() {
        System.out.println(1);
    }
}

class Derived extends Base {
    void drop() {
        System.out.println(2);
    }
}

class Main {
    public static void main(String[] args) {
        inline Derived derived = new Derived();
        System.out.println(0);
    }
}
"#;
    let unit = mir_ok(PROGRAM_OK);
    let main = function(&unit, "Main.main");
    let drops = drop_objects(main);
    assert_eq!(
        drops.len(),
        2,
        "both the derived and the base destructor must run"
    );
    assert_eq!(drops[0].1, function_id(&unit, "Derived.drop"));
    assert_eq!(drops[1].1, function_id(&unit, "Base.drop"));
}

#[test]
fn escaping_allocation_does_not_run_destructor() {
    const PROGRAM: &str = r#"class Box {
    int value;

    Box(int value) {
        this.value = value;
    }

    void drop() {
        System.out.println(this.value);
    }
}

class Main {
    static Box make() {
        heap Box box = new Box(1);
        return box;
    }

    public static void main(String[] args) {
        System.out.println(Main.make().value);
    }
}
"#;
    let unit = mir_ok(PROGRAM);
    let make = function(&unit, "Main.make");
    assert!(
        drop_objects(make).is_empty(),
        "an allocation that escapes the function must not be destroyed"
    );
}

#[test]
fn destructor_runs_on_every_early_return_path() {
    const PROGRAM: &str = r#"class Box {
    int value;

    Box(int value) {
        this.value = value;
    }

    void drop() {
        System.out.println(this.value);
    }
}

class Main {
    static int check(int arg) {
        heap Box box = new Box(arg);
        if (arg > 0) {
            return 1;
        }
        return 2;
    }

    public static void main(String[] args) {
        System.out.println(Main.check(-1));
    }
}
"#;
    let unit = mir_ok(PROGRAM);
    let check = function(&unit, "Main.check");
    assert_eq!(
        drop_objects(check).len(),
        2,
        "each return path must destroy the non-escaping allocation once"
    );
}

#[test]
fn destructor_storing_this_in_static_field_suppresses_drop_and_free() {
    const PROGRAM: &str = r#"class Keep {
    static Box saved;
}

class Box {
    int value;

    Box(int value) {
        this.value = value;
    }

    void drop() {
        Keep.saved = this;
    }
}

class Main {
    public static void main(String[] args) {
        Box automatic = new Box(1);
        heap Box pinned = new Box(2);
        System.out.println(automatic.value + pinned.value);
    }
}
"#;
    let unit = mir_ok(PROGRAM);
    let main = function(&unit, "Main.main");
    assert!(
        drop_objects(main).is_empty(),
        "a destructor that stores 'this' into a static field must not run"
    );
    assert!(
        free_objects(main).is_empty(),
        "an allocation whose destructor may publish 'this' must not be freed"
    );
    assert_eq!(
        new_object_storages(main),
        vec![MirObjectStorage::Heap, MirObjectStorage::Heap],
        "neither the automatic nor the pinned allocation may be frame-placed"
    );
}

#[test]
fn destructor_storing_this_in_instance_field_suppresses_drop_and_free() {
    const PROGRAM: &str = r#"class Holder {
    Box slot;
}

class Box {
    int value;

    Box(int value) {
        this.value = value;
    }

    void drop() {
        Holder holder = new Holder();
        holder.slot = this;
    }
}

class Main {
    public static void main(String[] args) {
        heap Box box = new Box(1);
        System.out.println(box.value);
    }
}
"#;
    let unit = mir_ok(PROGRAM);
    let main = function(&unit, "Main.main");
    assert!(
        drop_objects(main).is_empty(),
        "a destructor that stores 'this' into a field must not run"
    );
    assert!(
        free_objects(main).is_empty(),
        "an allocation whose destructor may publish 'this' must not be freed"
    );
}

#[test]
fn destructor_helper_storing_this_suppresses_drop_and_free() {
    const PROGRAM: &str = r#"class Keep {
    static Box saved;
}

class Helper {
    static void capture(Box box) {
        Keep.saved = box;
    }
}

class Box {
    int value;

    Box(int value) {
        this.value = value;
    }

    void drop() {
        Helper.capture(this);
    }
}

class Main {
    public static void main(String[] args) {
        heap Box box = new Box(1);
        System.out.println(box.value);
    }
}
"#;
    let unit = mir_ok(PROGRAM);
    let main = function(&unit, "Main.main");
    assert!(
        drop_objects(main).is_empty(),
        "a destructor that passes 'this' to an escaping helper must not run"
    );
    assert!(
        free_objects(main).is_empty(),
        "an allocation whose destructor may publish 'this' must not be freed"
    );
}

#[test]
fn destructor_chain_with_escaping_destructor_suppresses_whole_chain() {
    const BASE_ESCAPES: &str = r#"class Keep {
    static Base saved;
}

class Base {
    void drop() {
        Keep.saved = this;
    }
}

class Derived extends Base {
    void drop() {
        System.out.println(1);
    }
}

class Main {
    public static void main(String[] args) {
        heap Derived derived = new Derived();
        System.out.println(2);
    }
}
"#;
    let unit = mir_ok(BASE_ESCAPES);
    let main = function(&unit, "Main.main");
    assert!(
        drop_objects(main).is_empty(),
        "an escaping base destructor must suppress the whole destructor chain"
    );
    assert!(
        free_objects(main).is_empty(),
        "a derived allocation with an escaping base destructor must not be freed"
    );

    const DERIVED_ESCAPES: &str = r#"class Keep {
    static Derived saved;
}

class Base {
    void drop() {
        System.out.println(1);
    }
}

class Derived extends Base {
    void drop() {
        Keep.saved = this;
    }
}

class Main {
    public static void main(String[] args) {
        heap Derived derived = new Derived();
        System.out.println(2);
    }
}
"#;
    let unit = mir_ok(DERIVED_ESCAPES);
    let main = function(&unit, "Main.main");
    assert!(
        drop_objects(main).is_empty(),
        "an escaping derived destructor must suppress the whole destructor chain"
    );
    assert!(
        free_objects(main).is_empty(),
        "a derived allocation with an escaping destructor must not be freed"
    );
}

#[test]
fn virtual_call_in_destructor_that_escapes_this_suppresses_drop_and_free() {
    const PROGRAM: &str = r#"class Keep {
    static LeakyBox saved;
}

class Box {
    int value;

    Box(int value) {
        this.value = value;
    }

    void drop() {
        this.publish();
    }

    void publish() {
    }
}

class LeakyBox extends Box {
    LeakyBox(int value) {
        super(value);
    }

    void publish() {
        Keep.saved = this;
    }
}

class Main {
    public static void main(String[] args) {
        heap Box box = new Box(1);
        System.out.println(box.value);
    }
}
"#;
    let unit = mir_ok(PROGRAM);
    let main = function(&unit, "Main.main");
    assert!(
        drop_objects(main).is_empty(),
        "a virtual call that may publish 'this' must suppress the destructor"
    );
    assert!(
        free_objects(main).is_empty(),
        "an allocation with a destructor that may publish 'this' must not be freed"
    );
}

#[test]
fn confined_destructor_with_virtual_call_keeps_drop_and_free() {
    const PROGRAM: &str = r#"class Box {
    int value;

    Box(int value) {
        this.value = value;
    }

    void drop() {
        this.report();
    }

    void report() {
        System.out.println(this.value);
    }
}

class Main {
    public static void main(String[] args) {
        heap Box box = new Box(5);
        box.report();
    }
}
"#;
    let unit = mir_ok(PROGRAM);
    let main = function(&unit, "Main.main");
    assert_eq!(
        drop_objects(main).len(),
        1,
        "a destructor that keeps 'this' confined must still run"
    );
    assert_eq!(
        free_objects(main).len(),
        1,
        "an allocation with a confined destructor must still be freed"
    );
}

#[test]
fn explicit_frame_storage_with_escaping_destructor_is_rejected() {
    for (storage, declaration) in [
        ("stack", "stack Box box = new Box(1);"),
        ("inline", "inline Box box = new Box(1);"),
    ] {
        let program = format!(
            r#"class Keep {{
    static Box saved;
}}

class Box {{
    int value;

    Box(int value) {{
        this.value = value;
    }}

    void drop() {{
        Keep.saved = this;
    }}
}}

class Main {{
    public static void main(String[] args) {{
        {declaration}
        System.out.println(box.value);
    }}
}}
"#
        );
        let diagnostics =
            lower_source(&program).expect_err("escaping destructor must reject frame storage");
        assert!(
            diagnostics.iter().any(|diagnostic| {
                diagnostic.code().as_str() == "TGL-E2030"
                    && diagnostic.message().contains("destructor")
            }),
            "expected a destructor TGL-E2030 for '{storage}' in {:?}",
            diagnostics
                .iter()
                .map(|diagnostic| (diagnostic.code().as_str(), diagnostic.message()))
                .collect::<Vec<_>>()
        );
    }
}

fn instruction_count(function: &MirFunction, predicate: impl Fn(&MirInstruction) -> bool) -> usize {
    function
        .blocks
        .iter()
        .flat_map(|block| &block.instructions)
        .filter(|instruction| predicate(instruction))
        .count()
}

#[test]
fn shared_locals_allocate_retain_and_release_at_scope_exit() {
    const PROGRAM: &str = r#"class Box {
    int value;

    Box(int value) {
        this.value = value;
    }
}

class Main {
    public static void main(String[] args) {
        shared Box first = new Box(1);
        shared Box second = first;
        System.out.println(first.value + second.value);
    }
}
"#;
    let unit = mir_ok(PROGRAM);
    let main = function(&unit, "Main.main");
    assert_eq!(
        instruction_count(main, |instruction| matches!(
            instruction,
            MirInstruction::NewSharedObject { .. }
        )),
        1
    );
    assert_eq!(
        instruction_count(main, |instruction| matches!(
            instruction,
            MirInstruction::RetainShared { .. }
        )),
        1,
        "aliasing a shared binding retains one additional strong reference"
    );
    assert_eq!(
        instruction_count(main, |instruction| matches!(
            instruction,
            MirInstruction::ReleaseObject {
                kind: MirReleaseKind::Shared,
                ..
            }
        )),
        2,
        "both shared bindings are released at scope exit"
    );
    assert_eq!(
        instruction_count(main, |instruction| matches!(
            instruction,
            MirInstruction::ReleaseObject {
                kind: MirReleaseKind::Weak,
                ..
            }
        )),
        0
    );
    let dump = dump::unit(&unit);
    assert!(dump.contains("newshared"), "dump: {dump}");
    assert!(dump.contains("retain"), "dump: {dump}");
    assert!(dump.contains("release shared"), "dump: {dump}");
}

#[test]
fn weak_bindings_downgrade_upgrade_and_release() {
    const PROGRAM: &str = r#"class Box {
    int value;

    Box(int value) {
        this.value = value;
    }
}

class Main {
    public static void main(String[] args) {
        shared Box first = new Box(1);
        weak Box observer = first;
        if (observer.upgrade() != null) {
            System.out.println(1);
        }
    }
}
"#;
    let unit = mir_ok(PROGRAM);
    let main = function(&unit, "Main.main");
    assert_eq!(
        instruction_count(main, |instruction| matches!(
            instruction,
            MirInstruction::WeakDowngrade { .. }
        )),
        1
    );
    assert_eq!(
        instruction_count(main, |instruction| matches!(
            instruction,
            MirInstruction::WeakUpgrade { .. }
        )),
        1
    );
    assert_eq!(
        instruction_count(main, |instruction| matches!(
            instruction,
            MirInstruction::ReleaseObject {
                kind: MirReleaseKind::Weak,
                ..
            }
        )),
        1,
        "the weak binding is released at scope exit"
    );
    assert_eq!(
        instruction_count(main, |instruction| matches!(
            instruction,
            MirInstruction::ReleaseObject {
                kind: MirReleaseKind::Shared,
                ..
            }
        )),
        2,
        "the upgraded temporary and the shared binding are both released"
    );
    let dump = dump::unit(&unit);
    assert!(dump.contains("weak local#"), "dump: {dump}");
    assert!(dump.contains("upgrade local#"), "dump: {dump}");
    assert!(dump.contains("release weak"), "dump: {dump}");
}

#[test]
fn shared_assignment_releases_previous_reference() {
    const PROGRAM: &str = r#"class Box {
    int value;

    Box(int value) {
        this.value = value;
    }
}

class Main {
    public static void main(String[] args) {
        shared Box first = new Box(1);
        shared Box second = first;
        first = new Box(2);
        System.out.println(first.value + second.value);
    }
}
"#;
    let unit = mir_ok(PROGRAM);
    let main = function(&unit, "Main.main");
    assert_eq!(
        instruction_count(main, |instruction| matches!(
            instruction,
            MirInstruction::NewSharedObject { .. }
        )),
        2
    );
    let instructions: Vec<_> = main
        .blocks
        .iter()
        .flat_map(|block| &block.instructions)
        .collect();
    let last_allocation = instructions
        .iter()
        .rposition(|instruction| matches!(instruction, MirInstruction::NewSharedObject { .. }))
        .expect("shared allocation");
    let first_release = instructions
        .iter()
        .position(|instruction| {
            matches!(
                instruction,
                MirInstruction::ReleaseObject {
                    kind: MirReleaseKind::Shared,
                    ..
                }
            )
        })
        .expect("shared release");
    assert_eq!(
        instructions
            .iter()
            .filter(|instruction| matches!(
                instruction,
                MirInstruction::ReleaseObject {
                    kind: MirReleaseKind::Shared,
                    ..
                }
            ))
            .count(),
        3,
        "the old reference plus both bindings at scope exit"
    );
    assert!(
        first_release > last_allocation,
        "the previous reference is released after evaluating the new allocation"
    );
}

#[test]
fn shared_allocation_with_escaping_constructor_is_rejected() {
    const PROGRAM: &str = r#"class Holder {
    Node node;

    Holder() {
    }
}

class Node {
    Node(Holder holder) {
        holder.node = this;
    }
}

class Main {
    static void make() {
        Holder holder = new Holder();
        shared Node node = new Node(holder);
    }

    public static void main(String[] args) {
        System.out.println(0);
    }
}
"#;
    let errors = lower_errors(PROGRAM);
    assert!(
        errors
            .iter()
            .any(|(code, message)| code == "TGL-E2032" && message.contains("shared")),
        "expected a shared constructor escape diagnostic in {errors:?}"
    );
}

const POINTER_EXTERN_PROGRAM: &str = r#"class Native {
    @Extern("tegal_add")
    static int add(int left, int right);
}

class Main {
    static int bump(int value) {
        int result = value;
        unsafe {
            ptr<int> writable = &mut result;
            ptr<const int> readonly = &result;
            *writable = *readonly + 1;
        }
        return result;
    }

    public static void main(String[] args) {
        int value = Main.bump(1);
        unsafe {
            System.out.println(Native.add(value, 2));
        }
    }
}
"#;

#[test]
fn pointer_operations_lower_to_address_of_and_indirect_access() {
    let unit = mir_ok(POINTER_EXTERN_PROGRAM);
    let bump = function(&unit, "Main.bump");
    let result = bump
        .locals
        .iter()
        .find(|local| local.name.as_deref() == Some("result"))
        .expect("result local")
        .id;
    let mut address_of_result = 0;
    let mut loads = 0;
    let mut stores = 0;
    for block in &bump.blocks {
        for instruction in &block.instructions {
            match instruction {
                MirInstruction::AddressOfLocal { local, .. } if *local == result => {
                    address_of_result += 1;
                }
                MirInstruction::LoadIndirect { pointer, .. } => {
                    assert_eq!(local_type(bump, *pointer), MirType::Pointer);
                    loads += 1;
                }
                MirInstruction::StoreIndirect { pointer, value, .. } => {
                    assert_eq!(local_type(bump, *pointer), MirType::Pointer);
                    assert_eq!(local_type(bump, *value), MirType::Int);
                    stores += 1;
                }
                _ => {}
            }
        }
    }
    assert_eq!(
        address_of_result, 2,
        "both `&mut result` and `&result` take the address of `result`"
    );
    assert_eq!(loads, 1, "`*readonly` lowers to one indirect load");
    assert_eq!(stores, 1, "`*writable = ...` lowers to one indirect store");
    let text = dump::unit(&unit);
    assert!(text.contains("addrof local#"));
    assert!(text.contains("loadindirect local#"));
    assert!(text.contains("storeindirect local#"));
}

#[test]
fn extern_declarations_lower_to_external_calls() {
    let unit = mir_ok(POINTER_EXTERN_PROGRAM);
    assert_eq!(unit.externals.len(), 1);
    let external = &unit.externals[0];
    assert_eq!(external.id.raw(), 0);
    assert_eq!(external.symbol, "tegal_add");
    assert_eq!(external.name, "Native.add");
    assert_eq!(external.parameters, vec![MirType::Int, MirType::Int]);
    assert_eq!(external.return_type, MirType::Int);

    let main = function(&unit, "Main.main");
    let external_calls: Vec<MirCallee> = main
        .blocks
        .iter()
        .flat_map(|block| &block.instructions)
        .filter_map(|instruction| match instruction {
            MirInstruction::Call { callee, .. } if matches!(callee, MirCallee::External(_)) => {
                Some(*callee)
            }
            _ => None,
        })
        .collect();
    assert_eq!(external_calls, vec![MirCallee::External(external.id)]);

    let text = dump::unit(&unit);
    assert!(text.contains("extern #0 tegal_add Native.add (int, int) -> int"));
    assert!(text.contains("call extern#0 tegal_add("));
}

#[test]
fn address_taken_heap_object_is_kept_on_the_heap_and_not_freed() {
    const PROGRAM: &str = r#"class Box {
    int value;

    Box(int value) {
        this.value = value;
    }
}

class Main {
    public static void main(String[] args) {
        heap Box box = new Box(1);
        int total = 0;
        unsafe {
            ptr<Box> pointer = &mut box;
            total = (*pointer).value;
        }
        System.out.println(total);
    }
}
"#;
    let unit = mir_ok(PROGRAM);
    let main = function(&unit, "Main.main");
    assert_eq!(new_object_storages(main), vec![MirObjectStorage::Heap]);
    assert!(
        free_objects(main).is_empty(),
        "an object whose address is taken may escape through the pointer"
    );
}

#[test]
fn casts_and_pointer_arithmetic_lower_to_typed_instructions() {
    const PROGRAM: &str = r#"class Main {
    static u8 truncate(int value) {
        return value as u8;
    }

    static ptr<int> advance(ptr<int> base, int index) {
        unsafe {
            return base + index;
        }
    }

    static isize distance(ptr<int> left, ptr<int> right) {
        unsafe {
            return left - right;
        }
    }

    static usize address(ptr<int> pointer) {
        unsafe {
            return pointer as usize;
        }
    }

    public static void main(String[] args) {
        int seed = 7;
        System.out.println(truncate(seed));
    }
}
"#;
    let unit = mir_ok(PROGRAM);

    let truncate = function(&unit, "Main.truncate");
    let cast = truncate
        .blocks
        .iter()
        .flat_map(|block| &block.instructions)
        .find_map(|instruction| match instruction {
            MirInstruction::Cast { dest, source, .. } => Some((*dest, *source)),
            _ => None,
        })
        .expect("integer cast instruction");
    assert_eq!(local_type(truncate, cast.1), MirType::Int);
    assert_eq!(local_type(truncate, cast.0), MirType::U8);

    let advance = function(&unit, "Main.advance");
    let mut scaled_pointer_add = false;
    let mut pointer_add = false;
    for block in &advance.blocks {
        for instruction in &block.instructions {
            if let MirInstruction::Binary {
                dest,
                operator: MirBinaryOp::Multiply,
                left,
                right,
                ..
            } = instruction
            {
                assert_eq!(local_type(advance, *left), MirType::Usize);
                assert_eq!(local_type(advance, *right), MirType::Usize);
                assert_eq!(local_type(advance, *dest), MirType::Usize);
                scaled_pointer_add = true;
            }
            if let MirInstruction::Binary {
                dest,
                operator: MirBinaryOp::Add,
                left,
                right,
                ..
            } = instruction
            {
                assert_eq!(local_type(advance, *left), MirType::Pointer);
                assert_eq!(local_type(advance, *right), MirType::Pointer);
                assert_eq!(local_type(advance, *dest), MirType::Pointer);
                pointer_add = true;
            }
        }
    }
    assert!(scaled_pointer_add, "index must be scaled by element size");
    assert!(
        pointer_add,
        "pointer addition must operate on pointer locals"
    );

    let distance = function(&unit, "Main.distance");
    let mut pointer_difference = false;
    let mut signed_division = false;
    for block in &distance.blocks {
        for instruction in &block.instructions {
            match instruction {
                MirInstruction::Binary {
                    dest,
                    operator: MirBinaryOp::Subtract,
                    left,
                    right,
                    ..
                } => {
                    assert_eq!(local_type(distance, *left), MirType::Pointer);
                    assert_eq!(local_type(distance, *right), MirType::Pointer);
                    assert_eq!(local_type(distance, *dest), MirType::Pointer);
                    pointer_difference = true;
                }
                MirInstruction::Binary {
                    operator: MirBinaryOp::Divide,
                    left,
                    right,
                    ..
                } => {
                    assert_eq!(local_type(distance, *left), MirType::Isize);
                    assert_eq!(local_type(distance, *right), MirType::Isize);
                    signed_division = true;
                }
                MirInstruction::Cast { dest, source, .. } => {
                    assert_eq!(local_type(distance, *source), MirType::Pointer);
                    assert_eq!(local_type(distance, *dest), MirType::Isize);
                }
                _ => {}
            }
        }
    }
    assert!(
        pointer_difference,
        "pointer subtraction must use raw values"
    );
    assert!(
        signed_division,
        "element-size scaling must use signed division"
    );

    let address = function(&unit, "Main.address");
    let address_cast = address
        .blocks
        .iter()
        .flat_map(|block| &block.instructions)
        .find_map(|instruction| match instruction {
            MirInstruction::Cast { dest, source, .. } => Some((*dest, *source)),
            _ => None,
        })
        .expect("pointer to integer cast instruction");
    assert_eq!(local_type(address, address_cast.1), MirType::Pointer);
    assert_eq!(local_type(address, address_cast.0), MirType::Usize);

    let text = dump::unit(&unit);
    assert!(text.contains(" -> u8)"));
    assert!(text.contains(" -> ptr)"));
    assert!(text.contains(" -> usize)"));
}

#[test]
fn pointer_ordering_lowers_to_pointer_comparisons() {
    const PROGRAM: &str = r#"class Main {
    static boolean before(ptr<int> left, ptr<int> right) {
        unsafe {
            return left < right;
        }
    }

    static boolean same(ptr<int> left, ptr<int> right) {
        return left == right;
    }

    public static void main(String[] args) {
        int seed = 1;
        System.out.println(seed);
    }
}
"#;
    let unit = mir_ok(PROGRAM);

    let before = function(&unit, "Main.before");
    let ordering = before
        .blocks
        .iter()
        .flat_map(|block| &block.instructions)
        .find_map(|instruction| match instruction {
            MirInstruction::Binary {
                dest,
                operator: MirBinaryOp::Less,
                left,
                right,
                ..
            } => Some((*dest, *left, *right)),
            _ => None,
        })
        .expect("pointer ordering instruction");
    assert_eq!(local_type(before, ordering.0), MirType::Boolean);
    assert_eq!(local_type(before, ordering.1), MirType::Pointer);
    assert_eq!(local_type(before, ordering.2), MirType::Pointer);

    let same = function(&unit, "Main.same");
    assert!(
        same.blocks
            .iter()
            .flat_map(|block| &block.instructions)
            .any(|instruction| matches!(
                instruction,
                MirInstruction::Binary {
                    operator: MirBinaryOp::Equal,
                    left,
                    right,
                    ..
                } if local_type(same, *left) == MirType::Pointer
                    && local_type(same, *right) == MirType::Pointer
            ))
    );
}

#[test]
fn pointer_indexing_lowers_to_scaled_addition_and_indirect_access() {
    const PROGRAM: &str = r#"class Main {
    static int read(ptr<int> values, int index) {
        unsafe {
            return values[index];
        }
    }

    static void write(ptr<int> values, int index, int value) {
        unsafe {
            values[index] = value;
        }
    }

    public static void main(String[] args) {
        int seed = 1;
        System.out.println(seed);
    }
}
"#;
    let unit = mir_ok(PROGRAM);

    let read = function(&unit, "Main.read");
    let mut scaled = false;
    let mut added = false;
    let mut loaded = false;
    for block in &read.blocks {
        for instruction in &block.instructions {
            match instruction {
                MirInstruction::Binary {
                    dest,
                    operator: MirBinaryOp::Multiply,
                    left,
                    right,
                    ..
                } => {
                    assert_eq!(local_type(read, *left), MirType::Usize);
                    assert_eq!(local_type(read, *right), MirType::Usize);
                    assert_eq!(local_type(read, *dest), MirType::Usize);
                    scaled = true;
                }
                MirInstruction::Binary {
                    dest,
                    operator: MirBinaryOp::Add,
                    left,
                    right,
                    ..
                } => {
                    assert_eq!(local_type(read, *left), MirType::Pointer);
                    assert_eq!(local_type(read, *right), MirType::Pointer);
                    assert_eq!(local_type(read, *dest), MirType::Pointer);
                    added = true;
                }
                MirInstruction::LoadIndirect { dest, pointer, .. } => {
                    assert_eq!(local_type(read, *dest), MirType::Int);
                    assert_eq!(local_type(read, *pointer), MirType::Pointer);
                    loaded = true;
                }
                _ => {}
            }
        }
    }
    assert!(scaled, "index must be scaled by the element size");
    assert!(added, "pointer indexing must use pointer addition");
    assert!(loaded, "pointer indexing must load through the pointer");

    let write = function(&unit, "Main.write");
    let store = write
        .blocks
        .iter()
        .flat_map(|block| &block.instructions)
        .find_map(|instruction| match instruction {
            MirInstruction::StoreIndirect { pointer, value, .. } => Some((*pointer, *value)),
            _ => None,
        })
        .expect("indirect store instruction");
    assert_eq!(local_type(write, store.0), MirType::Pointer);
    assert_eq!(local_type(write, store.1), MirType::Int);

    let text = dump::unit(&unit);
    assert!(text.contains("loadindirect"));
    assert!(text.contains("storeindirect"));
}

#[test]
fn address_of_pointer_index_lowers_to_scaled_addition_without_load() {
    const PROGRAM: &str = r#"class Main {
    static ptr<int> slot(ptr<int> values, int index) {
        unsafe {
            return &mut values[index];
        }
    }

    public static void main(String[] args) {
        int seed = 1;
        System.out.println(seed);
    }
}
"#;
    let unit = mir_ok(PROGRAM);
    let slot = function(&unit, "Main.slot");
    let mut scaled = false;
    let mut added = false;
    for block in &slot.blocks {
        for instruction in &block.instructions {
            match instruction {
                MirInstruction::Binary {
                    dest,
                    operator: MirBinaryOp::Multiply,
                    left,
                    right,
                    ..
                } => {
                    assert_eq!(local_type(slot, *dest), MirType::Usize);
                    assert_eq!(local_type(slot, *left), MirType::Usize);
                    assert_eq!(local_type(slot, *right), MirType::Usize);
                    scaled = true;
                }
                MirInstruction::Binary {
                    dest,
                    operator: MirBinaryOp::Add,
                    left,
                    right,
                    ..
                } => {
                    assert_eq!(local_type(slot, *dest), MirType::Pointer);
                    assert_eq!(local_type(slot, *left), MirType::Pointer);
                    assert_eq!(local_type(slot, *right), MirType::Pointer);
                    added = true;
                }
                MirInstruction::LoadIndirect { .. } | MirInstruction::StoreIndirect { .. } => {
                    panic!("address-of a pointer index must not load or store the pointee");
                }
                _ => {}
            }
        }
    }
    assert!(scaled, "index must be scaled by the element size");
    assert!(
        added,
        "address-of a pointer index must use pointer addition"
    );
}

#[test]
fn address_of_field_lowers_to_field_address_without_indirect_access() {
    const PROGRAM: &str = r#"class Box {
    int value;
    int other;

    Box() {
        this.value = 1;
        this.other = 2;
    }
}

class Main {
    static ptr<int> slot(Box box) {
        unsafe {
            return &mut box.value;
        }
    }

    static int read(Box box) {
        return box.value;
    }

    public static void main(String[] args) {
        int seed = 1;
        System.out.println(seed);
    }
}
"#;
    let unit = mir_ok(PROGRAM);
    let slot = function(&unit, "Main.slot");
    let read = function(&unit, "Main.read");
    let mut read_offset = None;
    for block in &read.blocks {
        for instruction in &block.instructions {
            if let MirInstruction::LoadField { offset, .. } = instruction {
                read_offset = Some(*offset);
            }
        }
    }
    let read_offset = read_offset.expect("a plain field read must load the field");
    let mut addressed_offset = None;
    for block in &slot.blocks {
        for instruction in &block.instructions {
            match instruction {
                MirInstruction::FieldAddress {
                    dest,
                    object,
                    offset,
                    ..
                } => {
                    assert_eq!(local_type(slot, *dest), MirType::Pointer);
                    assert_eq!(local_type(slot, *object), MirType::Reference);
                    addressed_offset = Some(*offset);
                }
                MirInstruction::LoadIndirect { .. } | MirInstruction::StoreIndirect { .. } => {
                    panic!("address-of a field must not load or store the field");
                }
                _ => {}
            }
        }
    }
    assert_eq!(
        addressed_offset,
        Some(read_offset),
        "address-of a field must use the field layout offset"
    );
}

#[test]
fn address_of_static_field_lowers_to_global_address_without_load() {
    const PROGRAM: &str = r#"class Counter {
    static int count = 5;
    static int total;

    static ptr<int> mutableSlot() {
        unsafe {
            return &mut Counter.count;
        }
    }

    static ptr<const int> readonlySlot() {
        unsafe {
            return &Counter.total;
        }
    }

    public static void main(String[] args) {
        System.out.println(Counter.count);
    }
}
"#;
    let unit = mir_ok(PROGRAM);
    for (function_name, field_name) in [
        ("Counter.mutableSlot", "Counter.count"),
        ("Counter.readonlySlot", "Counter.total"),
    ] {
        let global_id = unit
            .globals
            .iter()
            .find(|global| global.name == field_name)
            .map(|global| global.id)
            .unwrap_or_else(|| panic!("missing global for {field_name}"));
        let pointer = function(&unit, function_name);
        let mut addressed = None;
        for block in &pointer.blocks {
            for instruction in &block.instructions {
                match instruction {
                    MirInstruction::GlobalAddress { dest, global, .. } => {
                        assert_eq!(local_type(pointer, *dest), MirType::Pointer);
                        assert_eq!(*global, global_id);
                        addressed = Some(*dest);
                    }
                    MirInstruction::LoadGlobal { .. }
                    | MirInstruction::StoreGlobal { .. }
                    | MirInstruction::LoadIndirect { .. }
                    | MirInstruction::StoreIndirect { .. } => {
                        panic!("address-of a static field must not load or store the field");
                    }
                    _ => {}
                }
            }
        }
        assert!(
            addressed.is_some(),
            "{function_name} must emit GlobalAddress"
        );
    }
    assert!(dump::unit(&unit).contains("= globaladdr global#"));
}

#[test]
fn address_of_dereference_lowers_without_indirect_access() {
    const PROGRAM: &str = r#"class Main {
    static ptr<int> slot(ptr<int> values) {
        unsafe {
            return &mut *values;
        }
    }

    static ptr<const int> peek(ptr<const int> values) {
        unsafe {
            return &*values;
        }
    }

    public static void main(String[] args) {
        int seed = 1;
        System.out.println(seed);
    }
}
"#;
    let unit = mir_ok(PROGRAM);
    for name in ["Main.slot", "Main.peek"] {
        let pointer = function(&unit, name);
        let parameter = pointer.parameters[0];
        assert_eq!(local_type(pointer, parameter), MirType::Pointer);
        let mut returned = None;
        let mut copies = Vec::new();
        for block in &pointer.blocks {
            for instruction in &block.instructions {
                match instruction {
                    MirInstruction::LoadIndirect { .. }
                    | MirInstruction::StoreIndirect { .. }
                    | MirInstruction::AddressOfLocal { .. }
                    | MirInstruction::FieldAddress { .. } => {
                        panic!(
                            "address of a dereference must not access memory or take a local or field address"
                        );
                    }
                    MirInstruction::Copy { dest, source, .. } => copies.push((*dest, *source)),
                    _ => {}
                }
            }
            if let MirTerminator::Return {
                value: Some(value), ..
            } = &block.terminator
            {
                returned = Some(*value);
            }
        }
        let returned = returned.expect("function must return a pointer");
        assert_eq!(local_type(pointer, returned), MirType::Pointer);
        assert!(
            returned == parameter || copies.contains(&(returned, parameter)),
            "address of a dereference must return the pointer value itself"
        );
    }
}

#[test]
fn floating_point_casts_lower_to_typed_cast_instructions() {
    const PROGRAM: &str = r#"class Main {
    static double widen(int value) {
        return value as double;
    }

    static int truncate(double value) {
        return value as int;
    }

    static float narrow(double value) {
        return value as float;
    }

    static double promote(float value) {
        return value as double;
    }

    static u8 wrap(float value) {
        return value as u8;
    }

    public static void main(String[] args) {
        int seed = 7;
        System.out.println(widen(seed));
    }
}
"#;
    let unit = mir_ok(PROGRAM);
    for (name, from, to) in [
        ("Main.widen", MirType::Int, MirType::Double),
        ("Main.truncate", MirType::Double, MirType::Int),
        ("Main.narrow", MirType::Double, MirType::Float),
        ("Main.promote", MirType::Float, MirType::Double),
        ("Main.wrap", MirType::Float, MirType::U8),
    ] {
        let function = function(&unit, name);
        let cast = function
            .blocks
            .iter()
            .flat_map(|block| &block.instructions)
            .find_map(|instruction| match instruction {
                MirInstruction::Cast { dest, source, .. } => Some((*dest, *source)),
                _ => None,
            })
            .unwrap_or_else(|| panic!("{name} must lower to a cast instruction"));
        assert_eq!(local_type(function, cast.1), from);
        assert_eq!(local_type(function, cast.0), to);
    }
    let text = dump::unit(&unit);
    assert!(text.contains(" -> double)"));
    assert!(text.contains(" -> float)"));
}

#[test]
fn extern_static_fields_lower_to_extern_globals() {
    const PROGRAM: &str = r#"class Native {
    @Extern("tegal_counter")
    static int counter;

    @Extern("tegal_ratio")
    static double ratio;

    @Extern("tegal_bump")
    static int bump(ptr<int> slot);
}

class Main {
    public static void main(String[] args) {
        unsafe {
            int before = Native.counter;
            Native.counter = before + 1;
            ptr<int> slot = &mut Native.counter;
            int bumped = Native.bump(slot);
            double scaled = Native.ratio;
            System.out.println(bumped);
            System.out.println(scaled);
        }
    }
}
"#;
    let unit = mir_ok(PROGRAM);
    assert_eq!(unit.externals.len(), 1);
    assert_eq!(unit.externals[0].symbol, "tegal_bump");
    assert_eq!(unit.externals[0].name, "Native.bump");

    let counter = unit
        .globals
        .iter()
        .find(|global| global.name == "Native.counter")
        .expect("missing global for Native.counter");
    assert_eq!(counter.symbol, "tegal_counter");
    assert_eq!(counter.extern_symbol.as_deref(), Some("tegal_counter"));
    assert_eq!(counter.ty, MirType::Int);
    assert!(matches!(counter.initializer, MirConst::Integer(0)));

    let ratio = unit
        .globals
        .iter()
        .find(|global| global.name == "Native.ratio")
        .expect("missing global for Native.ratio");
    assert_eq!(ratio.symbol, "tegal_ratio");
    assert_eq!(ratio.extern_symbol.as_deref(), Some("tegal_ratio"));
    assert_eq!(ratio.ty, MirType::Double);

    let main = function(&unit, "Main.main");
    let mut loaded = false;
    let mut stored = false;
    let mut addressed = false;
    for block in &main.blocks {
        for instruction in &block.instructions {
            match instruction {
                MirInstruction::LoadGlobal { global, .. } if *global == counter.id => {
                    loaded = true;
                }
                MirInstruction::StoreGlobal { global, .. } if *global == counter.id => {
                    stored = true;
                }
                MirInstruction::GlobalAddress { global, .. } if *global == counter.id => {
                    addressed = true;
                }
                _ => {}
            }
        }
    }
    assert!(loaded, "reading an extern global must emit LoadGlobal");
    assert!(stored, "writing an extern global must emit StoreGlobal");
    assert!(
        addressed,
        "taking the address of an extern global must emit GlobalAddress"
    );

    let text = dump::unit(&unit);
    assert!(
        text.contains("global #0 tegal_counter Native.counter: int extern"),
        "unexpected MIR dump: {text}"
    );
    assert!(
        text.contains("global #1 tegal_ratio Native.ratio: double extern"),
        "unexpected MIR dump: {text}"
    );
    assert!(
        text.contains("= globaladdr global#"),
        "unexpected MIR dump: {text}"
    );
}
