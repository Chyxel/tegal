//! Integration tests for MIR lowering, dumps, and rejection diagnostics.

use tegal_diagnostics::Diagnostic;
use tegal_mir::{
    MirBinaryOp, MirBlockId, MirCallee, MirConst, MirFunction, MirFunctionId, MirInstruction,
    MirLocalId, MirTerminator, MirType, MirUnit, dump, lower,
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
