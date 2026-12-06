//! Members written that are no functions of the program: stubs, the bare constructor and the types with no member.

use super::*;

#[test]
fn a_class_whose_constructors_all_take_arguments_is_given_one_without_and_reads_back() {
    use crate::reparse::{agrees_file, unfiled};
    let (names, project) = (Names::default(), Project::default());
    let made = |at: u32, params: u32| {
        let body = vec![store(StoreKind::I32, 0x8, p(params - 1))];
        member(
            Role::Constructor,
            false,
            function(at, params, Returns::Void, body),
        )
    };
    let method = |at: u32| {
        member(
            Role::Method,
            false,
            function(at, 1, Returns::Void, Vec::new()),
        )
    };
    // Constructors of arguments alone, then a method: the one without stands between them.
    let mut argued = class(0x7A, ClassKind::Class);
    argued.methods = vec![method(0x40), made(0x30, 2), made(0x20, 3)];
    // Constructors alone: it closes the class.
    let mut closed = class(0x7B, ClassKind::Closure);
    closed.methods = vec![made(0x50, 2)];
    // One that declares its own, a struct, and a class with none are given none.
    let mut own = class(0x7C, ClassKind::Class);
    own.methods = vec![made(0x60, 2), made(0x68, 1)];
    let mut value = class(0x7D, ClassKind::Struct);
    value.methods = vec![made(0x70, 2)];
    let mut plain = class(0x7E, ClassKind::Class);
    plain.methods = vec![method(0x80)];
    let free = function(0x08, 0, Returns::Void, Vec::new());
    let unit = Unit {
        program: PROGRAM,
        imports: Vec::new(),
        classes: vec![argued, closed, own, value, plain],
        functions: vec![Method::free(free.clone())],
        front: None,
    };
    let options = Options::default();
    let text = file(&unit, &names, &project, options).text;
    let bare = |key: u32| {
        format!(
            "    internal type_00000000000000{key:02X}() // no function of the program\n    {{\n    }}\n"
        )
    };
    let at = |what: &str| text.find(what).unwrap_or(usize::MAX);
    let order = [
        "type_000000000000007A(Cell p1) // func_000030".to_owned(),
        bare(0x7A),
        "void func_000040()".to_owned(),
    ];
    assert!(
        order.windows(2).all(|pair| at(&pair[0]) < at(&pair[1])),
        "{text}"
    );
    assert_eq!(text.matches(&bare(0x7A)).count(), 1, "{text}");
    assert!(text.contains(&format!("\n{}}}\n", bare(0x7B))), "{text}");
    for key in [0x7C, 0x7D, 0x7E] {
        let head = format!("type_00000000000000{key:02X}() // no function");
        assert!(!text.contains(&head), "{text}");
    }
    // It is no function of the program: the file reads back as before, and it stands in what follows the program's class.
    let read = agrees_file(&text, &names, &[&free], options, &project).expect("the file reads");
    assert!(read.iter().all(Result::is_ok), "{read:?}\n{text}");
    let parts = unfiled(&text).expect("the file reads");
    assert!(parts.rest.contains(&bare(0x7A)), "{text}");
    assert!(!parts.members.contains("no function of the program"));

    // With `modifiers` off no member says who reaches it, and none is written for the compiler.
    let old = file(&unit, &names, &project, unworded()).text;
    assert!(!old.contains("no function of the program"), "{old}");
}

#[test]
fn a_type_of_the_program_with_no_member_is_declared_once_as_its_kind_and_the_file_reads_back() {
    use crate::reparse::agrees_file;
    let mut project = project();
    let home = |flags: u32, byte_size: u32| TypeFacts {
        home: PROGRAM,
        flags,
        byte_size,
        ..TypeFacts::default()
    };
    let mut asked = home(ABSTRACT, 0);
    asked.returns = BTreeMap::from([(0, 0), (1, 1), (2, 2), (3, 1)]);
    project.types.insert(TypeKey(0x50), asked);
    project.types.insert(TypeKey(0x51), home(0x04, 4));
    project.types.insert(TypeKey(0x52), home(0x08, 4));
    let mut made = home(0, 16);
    made.base = Some(TypeKey(0xAA));
    made.interfaces = vec![TypeKey(0x50)];
    project.types.insert(TypeKey(0x53), made);
    // None of: a type of another program, one the prelude declares, one a class of the unit
    // stands for, an instance C# writes by its generic type.
    project.types.insert(TypeKey(0x54), TypeFacts::default());
    project.types.insert(TypeKey(0x55), home(0x04, 16));
    if let Some(facts) = project.types.get_mut(&TypeKey(2)) {
        facts.home = PROGRAM;
    }
    let mut instance = home(0, 16);
    instance.generic = Some((TypeKey(0x57), vec![TypeKey(0x51)]));
    project.types.insert(TypeKey(0x56), instance);
    // An instance of a generic type no list names goes by its own name, and is declared by it.
    let mut unnamed = home(ABSTRACT, 0);
    unnamed.generic = Some((TypeKey(0x59), vec![TypeKey(0x51)]));
    unnamed.returns = BTreeMap::from([(0, 1)]);
    project.types.insert(TypeKey(0x58), unnamed);
    // A frame the compiler made, with no member, is dissolved into its method and named by nothing.
    project
        .types
        .insert(TypeKey(0x5A), home(GENERATED | 0x08, 16));
    let mut names = Names::default();
    names.types.insert(0x55, "Ped".to_owned());
    names.types.insert(0x57, "Lists.Held_1".to_owned());
    names.methods.insert((TypeKey(0x50), 1), "Start".to_owned());
    names
        .methods
        .insert((TypeKey(0x50), 3), "get_Id".to_owned());

    let unit = program();
    let options = Options::default();
    let text = file(&unit, &names, &project, options).text;
    let interface = "\npartial interface type_0000000000000050\n{\n    \
                     // no functions of the program: the slots the interface states, each with the cells it returns\n    \
                     void Method_0(params object[] args) => throw null;\n    \
                     Cell Start(params object[] args) => throw null;\n    \
                     Cells2 Method_2(params object[] args) => throw null;\n}\n";
    assert!(text.contains(interface), "{text}");
    assert!(
        text.contains("\nstruct type_0000000000000051\n{\n"),
        "{text}"
    );
    assert!(
        text.contains("implicit operator type_0000000000000051(int v)"),
        "{text}"
    );
    assert!(text.contains("\nenum type_0000000000000052"), "{text}");
    assert!(!text.contains("type_000000000000005A"), "{text}");
    let class =
        "\nclass type_0000000000000053 : type_00000000000000AA, type_0000000000000050\n{\n}\n";
    assert!(text.contains(class), "{text}");
    // An instance asks for no stub of each of its slots: what its calls name, the prelude says.
    let unnamed = "\npartial interface type_0000000000000058\n{\n}\n";
    assert!(text.contains(unnamed), "{text}");
    for absent in ["type_0000000000000054", " Ped", "0000000000000056", "Held"] {
        assert!(!text.contains(absent), "{absent} in {text}");
    }
    assert_eq!(text.matches("enum type_0000000000000002").count(), 1);
    // The classes the unit holds come first, in the order they had.
    let own = text
        .find("enum type_0000000000000002")
        .unwrap_or(usize::MAX);
    assert!(own < text.find(interface).unwrap_or(0), "{text}");

    let functions: Vec<&tree::Function> = unit.functions.iter().map(|m| &m.function).collect();
    let read = agrees_file(&text, &names, &functions, options, &project).expect("the file reads");
    assert!(read.iter().all(Result::is_ok), "{read:?}\n{text}");

    // The form of old declares what its classes hold alone.
    let old = file(
        &unit,
        &names,
        &project,
        Options::default().without(Pass::Classes),
    )
    .text;
    assert!(!old.contains("type_0000000000000050"), "{old}");
}

#[test]
fn a_slot_a_class_calls_on_itself_that_no_class_fills_is_a_stub_of_the_cells_it_returns() {
    let mut project = Project::default();
    let mut facts = TypeFacts {
        home: PROGRAM,
        base: Some(TypeKey(0x61)),
        ..TypeFacts::default()
    };
    facts.slots.insert(4, FunctionKey::new(PROGRAM, 0x40));
    facts.returns.insert(9, 0);
    project.types.insert(TypeKey(0x60), facts);
    let mut base = TypeFacts::default();
    base.slots.insert(12, FunctionKey::new(PROGRAM, 0x80));
    project.types.insert(TypeKey(0x61), base);
    let names = Names::default();
    let cx = Context::new(&names, &project, Options::default());
    let mut filler = member(
        Role::Method,
        false,
        function(0x40, 2, Returns::Cell, Vec::new()),
    );
    filler.slot = Some(4);
    let mut calling = class(0x60, ClassKind::Class);
    calling.methods = vec![filler];
    // ⚠ Not a slot the class or a base fills, nor a call on another object or on the base.
    let body = "    public virtual Cell Method_4(Cell p1)\n    {\n        \
                if (Method_8(p1, 2) != 0)\n        {\n            this.Method_9();\n            \
                p1.Method_10();\n            Method_12();\n            return Method_4(p1);\n        \
                }\n        return base.Method_11();\n    }\n";
    let stubs = unfilled_slot_stubs(&calling, body, &cx);
    let expected = [
        "public virtual Cell Method_8(params object[] args) => throw null;",
        "public virtual void Method_9(params object[] args) => throw null;",
    ];
    assert_eq!(stubs, expected);
    let mut out = String::from("class type_0000000000000060\n{\n");
    emit_stubs(&mut out, &stubs, UNFILLED_SLOTS, 1, &mut false);
    assert!(
        out.contains("\n    // no functions of the program: "),
        "{out}"
    );
    assert!(
        out.ends_with("\n    public virtual void Method_9(params object[] args) => throw null;\n"),
        "{out}"
    );
}

#[test]
fn a_class_that_is_the_code_of_a_runtime_instance_converts_to_the_type_its_uses_name() {
    let shown = "System.Collections.Generic.Dictionary<int, type_00000000000000AB>";
    assert_eq!(
        instance_conversion("Dictionary_Int32_type_00000000000000AB", shown).as_deref(),
        Some(
            "public static implicit operator System.Collections.Generic.Dictionary<int, \
             type_00000000000000AB>(Dictionary_Int32_type_00000000000000AB v) => throw null;"
        )
    );
    // ⚠ Not a type nested in an instance, an instance of a type no list names in `System`, a
    // pointer's, nor a class declared by the name its uses are written by.
    let nested = "System.Collections.Generic.Dictionary<int, int>.Enumerator";
    assert_eq!(instance_conversion("Enumerator", nested), None);
    assert_eq!(instance_conversion("type_A_Int32", "type_A<int>"), None);
    assert_eq!(instance_conversion("List_Void", "System.List<void*>"), None);
    assert_eq!(instance_conversion("type_AB", "type_AB"), None);

    // Written after the class's own members, under a comment, with the type's short name.
    let mut project = Project::default();
    let instance = TypeFacts {
        generic: Some((TypeKey(0x8000_004A), vec![TypeKey(0x8000_0008)])),
        ..TypeFacts::default()
    };
    project.types.insert(TypeKey(0x70), instance);
    let mut names = Names::default();
    names
        .types
        .insert(0x8000_004A, "System.Collections.Generic.List_1".to_owned());
    names.types.insert(0x8000_0008, "System.Int32".to_owned());
    let mut held = class(0x70, ClassKind::Class);
    held.fields = vec![field(0x8, 4, Kind::I32, false)];
    let unit = Unit {
        program: PROGRAM,
        imports: Vec::new(),
        classes: vec![held],
        functions: Vec::new(),
        front: None,
    };
    let text = file(&unit, &names, &project, Options::default()).text;
    let expected = "\n    // no function of the program: the class is the code of the type its uses name\n    \
                    public static implicit operator List<int>(List_Int32 v) => throw null;\n}\n";
    assert!(text.ends_with(expected), "{text}");
}
