//! The globals and statics a program declares.

use super::*;

#[test]
fn the_globals_and_statics_a_program_names_are_declared_with_their_kinds_before_its_functions() {
    use crate::project::{FieldFacts, ProgramInfo};
    let global = |program: u32, offset: u32, statics: bool| Var::Global {
        program,
        offset,
        statics,
    };
    let body = vec![
        tree::Stmt::Simple(Stmt::Assign {
            target: global(PROGRAM, 0x18, false),
            value: Expr::Const(Const::i32(1)),
        }),
        eval(Expr::Call {
            callee: Callee::Import {
                module: "shared".to_owned(),
                name: "func_00A1B2".to_owned(),
                program: 0x0A0B_0C0D,
                at: 0xA1B2,
            },
            args: vec![
                Expr::Var(global(PROGRAM, 0x10, false)),
                Expr::Var(global(0x0A0B_0C0D, 0x20, false)),
                Expr::AddrOf {
                    var: global(PROGRAM, 0x8, true),
                    cell: 0,
                },
                Expr::AddrOf {
                    var: global(PROGRAM, 0x30, false),
                    cell: 0,
                },
            ],
            returns: Some(0),
        }),
    ];
    let unit = Unit {
        program: PROGRAM,
        imports: Vec::new(),
        classes: Vec::new(),
        functions: vec![Method::free(function(0, 0, Returns::Void, body))],
        front: None,
    };
    let mut project = Project::default();
    let cell = |offset: u32, kind: Kind| FieldFacts {
        offset,
        bytes: 4,
        kind,
    };
    let info = ProgramInfo {
        program: PROGRAM,
        global_cells: vec![cell(0x10, Kind::I32), cell(0x30, Kind::F32)],
        statics: BTreeMap::from([(0x8, Kind::Object("type_00000000000000AB".to_owned()))]),
        ..ProgramInfo::default()
    };
    project.programs.insert(PROGRAM, info);
    let names = Names::default();
    let text = file(&unit, &names, &project, unworded()).text;
    // ⚠ A global whose address the code hands on is of no kind its accesses agree on.
    let declared = "\n    static int Global_10;\n    static Cell Global_18, Global_30;\n    \
                    static type_00000000000000AB Static_8;\n\n    static void func_000000()\n";
    assert!(text.contains(declared), "{text}");
    // What another program holds is that program's to declare.
    assert!(!text.contains(" Global_20;"), "{text}");
    // ⚠ The comment over them goes on under itself where it passes the width.
    assert!(
        text.contains(
            "\nstatic partial class program_1234ABCD\n{\n    // the globals and statics of this program "
        ),
        "{text}"
    );
    assert!(
        text.lines().all(|line| line.chars().count() <= 120),
        "{text}"
    );

    // With `kinds` off, or nothing of the program named, nothing is declared.
    let off = unworded().without(Pass::Kinds);
    let text = file(&unit, &names, &project, off).text;
    assert!(!text.contains("Global_10;"), "{text}");
    let text = file(&program(), &names, &project, unworded()).text;
    assert!(!text.contains("// the globals and statics"), "{text}");
}

#[test]
fn a_global_only_another_program_names_is_declared_by_the_program_that_holds_it() {
    use crate::project::{FieldFacts, ProgramInfo};
    let body = vec![tree::Stmt::Simple(Stmt::Assign {
        target: Var::Global {
            program: PROGRAM,
            offset: 0x18,
            statics: false,
        },
        value: Expr::Const(Const::i32(1)),
    })];
    let unit = Unit {
        program: PROGRAM,
        imports: Vec::new(),
        classes: Vec::new(),
        functions: vec![Method::free(function(0, 0, Returns::Void, body))],
        front: None,
    };
    let mut project = Project::default();
    let cell = |offset: u32| FieldFacts {
        offset,
        bytes: 4,
        kind: Kind::I32,
    };
    let info = ProgramInfo {
        program: PROGRAM,
        global_cells: vec![cell(0x18), cell(0x40)],
        ..ProgramInfo::default()
    };
    project.programs.insert(PROGRAM, info);
    let names = Names::default();
    let text = file(&unit, &names, &project, Options::default()).text;
    assert!(text.contains(" static int Global_18;\n"), "{text}");
    assert!(!text.contains("Global_40"), "{text}");
    project.outside.shared_cells = vec![PROGRAM];
    let text = file(&unit, &names, &project, Options::default()).text;
    assert!(
        text.contains("    internal static int Global_18, Global_40;\n"),
        "{text}"
    );
}
