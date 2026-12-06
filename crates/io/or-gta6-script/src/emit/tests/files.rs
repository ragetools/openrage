//! A program written as one file: its parts in order, its name, its header and reading it back.

use super::*;

#[test]
fn a_program_is_one_file_of_its_functions_and_then_its_classes() {
    let (names, project) = (Names::default(), project());
    let written = file(&program(), &names, &project, Options::default());
    assert_eq!(written.name, "program_1234ABCD.cs");
    let Some((header, body)) = written.text.split_once("\n\n") else {
        panic!("no blank line after the header:\n{}", written.text);
    };
    let top = "\
// OpenRage: GTA VI script, program 0x1234ABCD
// level: source; profile: source (also every likely reading); passes off: none
// lists: none
// 9 function(s), 1 with no body, 0 goto(s) left
// imports (1): 0x0A0B0C0D
// words: ";
    assert!(header.starts_with(top), "{header}");
    // Five facts and the legend, each a comment that goes on under itself where it passes the width.
    let facts = header.lines().filter(|line| !line.starts_with("//   "));
    assert_eq!(facts.count(), 6, "{header}");
    assert!(header.lines().all(|line| line.chars().count() <= 120));
    assert_eq!(body, BODY);

    // ⚠ C# takes a function at the top of a file only before the first type.
    let first_class = body.find("\nclass ").unwrap_or(0);
    let last_function = body.find("// func_000020").unwrap_or(usize::MAX);
    assert!(last_function < first_class, "{body}");
    // No tab, no space at the end of a line, and one line end at the end of the file.
    assert!(!written.text.contains('\t') && !written.text.contains('\r'));
    assert!(written.text.lines().all(|line| !line.ends_with(' ')));
    assert!(written.text.ends_with("}\n") && !written.text.ends_with("\n\n"));
}

#[test]
fn file_class_off_writes_the_functions_at_the_top_of_the_file_and_no_using() {
    let (names, project) = (Names::default(), project());
    let off = Options::default().without(Pass::FileClass);
    let text = file(&program(), &names, &project, off).text;
    assert!(
        !text.contains("static partial class") && !text.contains("\nusing "),
        "{text}"
    );
    assert!(text.contains("\nvoid func_000000(Cell p0)\n{\n"), "{text}");
}

#[test]
fn implied_this_off_writes_every_this_and_changes_nothing_else() {
    let (names, project) = (Names::default(), project());
    let on = file(&program(), &names, &project, Options::default()).text;
    let off = Options::default().without(Pass::ImpliedThis);
    let off = file(&program(), &names, &project, off).text;
    assert!(off.contains("        this.f_8 = p1;\n"), "{off}");
    assert!(
        off.contains("        return (int)this.f_8 + (int)p1;\n"),
        "{off}"
    );
    // Off, the text is the one with every `this.` written where the rule took one out.
    let header = |text: &str| print::header_len(text);
    let (on, off) = (&on[header(&on)..], &off[header(&off)..]);
    assert_eq!(on, off.replace("this.f_", "f_"), "{on}");
}

#[test]
fn the_bytes_are_the_same_whatever_order_the_unit_holds_its_parts_in() {
    let (names, project) = (Names::default(), project());
    let unit = program();
    let first = file(&unit, &names, &project, Options::default());
    assert_eq!(first, file(&unit, &names, &project, Options::default()));

    // Functions, classes, members and fields turned round: the offsets and the keys order the file.
    let mut turned = program();
    turned.functions.reverse();
    turned.classes.reverse();
    for class in &mut turned.classes {
        class.methods.reverse();
        class.fields.reverse();
    }
    assert_eq!(first, file(&turned, &names, &project, Options::default()));
}

#[test]
fn a_file_is_named_by_the_programs_hash_whatever_the_lists_name() {
    let mut names = Names::default();
    names
        .programs
        .insert(u64::from(PROGRAM), "minigame".to_owned());
    names.programs.insert(0x0A0B_0C0D, "shared_code".to_owned());
    names.types.insert(0xAA, "CBase".to_owned());
    let owner = TypeKey(0x0123_4567_89AB_CDEF);
    names.fields.insert((owner, 0x8), "count".to_owned());
    names.methods.insert((owner, 3), "Update".to_owned());
    let project = project();
    let written = file(&program(), &names, &project, unworded());
    assert_eq!(written.name, "program_1234ABCD.cs");
    let text = &written.text;
    let top = "\
// OpenRage: GTA VI script, program 0x1234ABCD (minigame)
// level: source; profile: source (also every likely reading); passes off: modifiers
// lists: none
// 9 function(s), 1 with no body, 0 goto(s) left
// imports (1): shared_code
";
    assert!(text.starts_with(top), "{text}");
    for line in [
        "        shared_code.func_00A1B2(p0, 15.0f);",
        "class type_0123456789ABCDEF : CBase",
        // A name the user gave leaves the slot unsaid: a comment keeps it.
        "    int count; // f_8",
        "    override Cell Update(Cell p1) // func_000060",
    ] {
        assert!(
            text.lines().any(|l| l == line),
            "no line `{line}` in:\n{text}"
        );
    }
}

#[test]
fn the_natives_a_unit_calls_are_counted_in_its_header() {
    let native = |name: &str, hash: u64| {
        let callee = Callee::Native {
            namespace: None,
            name: name.to_owned(),
            hash,
            rva: 0,
        };
        eval(Expr::Call {
            callee,
            args: Vec::new(),
            returns: Some(0),
        })
    };
    let body = vec![
        native("DO_THING", 0xA1),
        native("_0x00000000000000BB", 0xBB),
        native("DO_THING", 0xA1),
    ];
    let mut inner = class(0xBB, ClassKind::Class);
    let nested = function(0x40, 0, Returns::Void, vec![native("OTHER", 0xA2)]);
    inner.methods = vec![member(Role::Method, true, nested)];
    let mut outer = class(0xAA, ClassKind::Class);
    outer.nested = vec![inner];
    let unit = Unit {
        program: PROGRAM,
        imports: Vec::new(),
        classes: vec![outer],
        functions: vec![Method::free(function(0, 0, Returns::Void, body))],
        front: None,
    };
    let (names, project) = (Names::default(), Project::default());
    let text = file(&unit, &names, &project, Options::default()).text;
    let said = "\n// lists: none; natives: 3 called: 2 named by the program itself, 1 by hash\n";
    assert!(text.contains(said), "{text}");
    // A unit with no import and no native says nothing of either.
    let empty = Unit::flat(PROGRAM, Vec::new(), Vec::new());
    let text = file(&empty, &names, &project, Options::default()).text;
    assert!(
        !text.contains("imports") && !text.contains("natives"),
        "{text}"
    );
    let facts = text
        .lines()
        .take_while(|line| !line.starts_with("// words:"));
    assert_eq!(facts.count(), 4, "{text}");

    // ⚠ A compiled program states no hash of a native no list reaches: such a one is counted
    // by the address of its handler, and never as named by the program.
    let by_address = |rva: u32| {
        let callee = Callee::Native {
            namespace: None,
            name: format!("rva_{rva:08X}"),
            hash: 0,
            rva,
        };
        eval(Expr::Call {
            callee,
            args: Vec::new(),
            returns: Some(0),
        })
    };
    let body = vec![
        by_address(0x1000),
        native("_0x00000000000000BB", 0xBB),
        by_address(0x2000),
        by_address(0x1000),
    ];
    let mut compiled = Unit::flat(PROGRAM, Vec::new(), Vec::new());
    compiled.functions = vec![Method::free(function(0, 0, Returns::Void, body))];
    compiled.front = Some(print::PROGRAM);
    let text = file(&compiled, &names, &project, Options::default()).text;
    let said =
        "\n// lists: none; natives: 3 called: 1 by hash, 2 by the address of their handler\n";
    assert!(text.contains(said), "{text}");
}

#[test]
fn a_program_of_a_dotted_name_is_a_class_in_the_class_of_the_name_before_it() {
    let mut names = Names::default();
    names
        .programs
        .insert(u64::from(PROGRAM), "modes.story".to_owned());
    let text = file(&program(), &names, &project(), unworded()).text;
    // ⚠ The program `modes` declares the class `modes` too: both are partial, and C# merges them.
    let open = "\nstatic partial class modes\n{\n    public static partial class story\n    {\n";
    assert!(text.contains(open), "{text}");
    assert!(!text.contains("namespace "), "{text}");
    assert!(text.contains("\n        static void func_"), "{text}");
    assert!(text.contains("\n    }\n}\n"), "{text}");
    names
        .programs
        .insert(u64::from(PROGRAM), "modes".to_owned());
    let text = file(&program(), &names, &project(), unworded()).text;
    assert!(text.contains("\nstatic partial class modes\n{\n"), "{text}");
}

#[test]
fn a_file_reads_back_as_the_functions_of_its_program() {
    use crate::reparse::agrees_file;
    let (names, project) = (Names::default(), project());
    let unit = program();
    let text = file(&unit, &names, &project, Options::default()).text;
    let functions: Vec<&tree::Function> = unit.functions.iter().map(|m| &m.function).collect();
    let options = Options::default();
    let read = agrees_file(&text, &names, &functions, options, &project).expect("the file reads");
    assert!(read.iter().all(Result::is_ok), "{read:?}\n{text}");

    // A runtime type a list names is read back by the short name the file writes it by.
    let random = Callee::Builtin {
        path: "System.Random.Next".to_owned(),
        ty: 4,
        method: 1,
    };
    let call = Expr::Call {
        callee: random,
        args: vec![p(0)],
        returns: Some(0),
    };
    let f = function(0x10, 1, Returns::Void, vec![eval(call)]);
    let one = Unit {
        functions: vec![Method::free(f.clone())],
        classes: Vec::new(),
        ..program()
    };
    let mut names = Names::default();
    names.types.insert(0x8000_0004, "System.Random".to_owned());
    names
        .programs
        .insert(u64::from(PROGRAM), "modes.story".to_owned());
    let text = file(&one, &names, &project, options).text;
    assert!(text.contains("\nusing System;\n"), "{text}");
    assert!(text.contains("            Random.Next(p0);\n"), "{text}");
    let read = agrees_file(&text, &names, &[&f], options, &project).expect("the file reads");
    assert!(read.iter().all(Result::is_ok), "{read:?}\n{text}");
    // What the file writes otherwise does not read back as the function.
    let other = text.replace("Random.Next(p0)", "Random.Other(p0)");
    let read = agrees_file(&other, &names, &[&f], options, &project).expect("the file reads");
    assert!(read[0].is_err(), "{other}");
    let unused = text.replace("\nusing System;\n", "\n");
    let read = agrees_file(&unused, &names, &[&f], options, &project).expect("the file reads");
    assert!(read[0].is_err(), "{unused}");
}

#[test]
fn a_file_written_with_a_natives_list_reads_back_with_the_list() {
    use crate::reparse::agrees_file;
    use or_io::gta5::script::natives::{NativeDb, NativeName};
    let ready = NativeName {
        namespace: Some("ZQ".to_owned()),
        name: "ZQ_IS_READY".to_owned(),
        params: Vec::new(),
        returns: Some("BOOL".to_owned()),
    };
    let names = Names {
        natives: Some(NativeDb::from_names("a test's", [(0xA1, ready)])),
        ..Names::default()
    };
    let native = Callee::Native {
        namespace: None,
        name: "_0x00000000000000A1".to_owned(),
        hash: 0xA1,
        rva: 0,
    };
    let call = Expr::Call {
        callee: native,
        args: Vec::new(),
        returns: Some(1),
    };
    let tested = Expr::Binary {
        op: BinOp::Ne,
        at: Kind::U32,
        l: Box::new(Expr::Cast {
            to: Scalar::U32,
            e: Box::new(call),
        }),
        r: Box::new(Expr::Const(Const::i32(0))),
    };
    let f = function(
        0x10,
        1,
        Returns::Void,
        vec![store(StoreKind::I32, 0, tested)],
    );
    let one = Unit {
        functions: vec![Method::free(f.clone())],
        classes: Vec::new(),
        ..program()
    };
    let (project, options) = (project(), Options::default());
    let text = file(&one, &names, &project, options).text;
    // The list states a truth, so the file tests it bare.
    assert!(text.contains("*(Cell*)p0 = ZQ.ZQ_IS_READY();\n"), "{text}");
    let read = agrees_file(&text, &names, &[&f], options, &project).expect("the file reads");
    assert!(read.iter().all(Result::is_ok), "{read:?}\n{text}");
}
