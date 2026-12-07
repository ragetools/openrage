//! Members that come to one signature, qualified by an interface or named apart.

use super::*;

#[test]
fn globals_without_file_class_are_not_static_and_explicit_interface_methods_qualify() {
    let mut unit = Unit::flat(PROGRAM, Vec::new(), Vec::new());
    let g = Var::Global {
        program: PROGRAM,
        offset: 0x10,
        statics: false,
    };
    let body = vec![tree::Stmt::Simple(Stmt::Assign {
        target: g,
        value: Expr::Const(Const::i32(1)),
    })];
    unit.functions = vec![Method::free(function(0x40, 0, Returns::Void, body))];
    let text = file(
        &unit,
        &Names::default(),
        &Project::default(),
        unworded().without(Pass::FileClass),
    )
    .text;
    assert!(text.contains("\nCell Global_10;\n"), "{text}");
    assert!(!text.contains("static Cell Global_10"), "{text}");

    let iface = TypeKey(0xAA00_0000_0000_0001);
    let cls_key = TypeKey(0xAA00_0000_0000_0002);
    let mut project = Project::default();
    project.types.insert(
        iface,
        TypeFacts {
            flags: 0x2_0000,
            ..TypeFacts::default()
        },
    );
    project.types.insert(
        cls_key,
        TypeFacts {
            interfaces: vec![iface],
            ..TypeFacts::default()
        },
    );
    project.interface_slots.insert(cls_key, vec![(2, iface)]);
    let mut names = Names::default();
    names
        .types
        .insert(iface.0, "System.Collections.IEnumerator".to_owned());
    names.methods.insert((cls_key, 1), "Reset".to_owned());
    names.methods.insert((cls_key, 2), "Reset".to_owned());
    let m1 = Method {
        slot: Some(1),
        ..member(
            Role::Method,
            false,
            function(0x80, 1, Returns::Void, vec![]),
        )
    };
    let m2 = Method {
        slot: Some(2),
        ..member(
            Role::Method,
            false,
            function(0x90, 1, Returns::Void, vec![]),
        )
    };
    let mut cls = class(cls_key.0, ClassKind::Class);
    cls.interfaces = vec![iface];
    cls.methods = vec![m1, m2];
    let unit = Unit {
        program: PROGRAM,
        imports: Vec::new(),
        classes: vec![cls],
        functions: Vec::new(),
        front: None,
    };
    let text = file(&unit, &names, &project, unworded()).text;
    assert!(
        text.contains("IEnumerator.Reset()"),
        "expected explicit interface qualification:\n{text}"
    );
}

#[test]
fn duplicate_interface_methods_qualify_explicitly_without_modifiers_and_reparse() {
    let icollection = TypeKey(0xBB00_0000_0000_0001);
    let ienumerator = TypeKey(0xBB00_0000_0000_0002);
    let cls_key = TypeKey(0xBB00_0000_0000_0003);
    let iscript = TypeKey(0xBB00_0000_0000_0004);
    let mut project = Project::default();
    for iface in [icollection, ienumerator, iscript] {
        project.types.insert(
            iface,
            TypeFacts {
                flags: 0x2_0000,
                ..TypeFacts::default()
            },
        );
    }
    project.types.insert(
        cls_key,
        TypeFacts {
            interfaces: vec![icollection, ienumerator, iscript],
            ..TypeFacts::default()
        },
    );
    project.interface_slots.insert(
        cls_key,
        vec![
            (10, icollection),
            (20, ienumerator),
            (25, ienumerator),
            (30, iscript),
        ],
    );
    let mut names = Names::default();
    names
        .types
        .insert(icollection.0, "System.Collections.ICollection".to_owned());
    names
        .types
        .insert(ienumerator.0, "System.Collections.IEnumerator".to_owned());
    names.types.insert(iscript.0, "IScriptFace".to_owned());
    names.methods.insert((cls_key, 1), "CopyTo".to_owned());
    names.methods.insert((cls_key, 10), "CopyTo".to_owned());
    names.methods.insert((cls_key, 2), "get_Current".to_owned());
    names
        .methods
        .insert((cls_key, 20), "get_Current".to_owned());
    names.methods.insert((cls_key, 3), "Add".to_owned());
    names.methods.insert((cls_key, 11), "Add".to_owned());
    names.methods.insert((cls_key, 4), "Reset".to_owned());
    names.methods.insert((cls_key, 25), "Reset".to_owned());
    names.methods.insert((cls_key, 5), "Execute".to_owned());
    names.methods.insert((cls_key, 30), "Execute".to_owned());
    names
        .methods
        .insert((cls_key, 6), "GetEnumerator".to_owned());
    names
        .methods
        .insert((cls_key, 7), "GetEnumerator".to_owned());

    let copy1 = Method {
        slot: Some(1),
        ..member(
            Role::Method,
            false,
            function(0x100, 3, Returns::Void, vec![]),
        )
    };
    let copy2 = Method {
        slot: Some(10),
        ..member(
            Role::Method,
            false,
            function(0x110, 3, Returns::Void, vec![]),
        )
    };
    let cur1 = Method {
        slot: Some(2),
        ..member(
            Role::Method,
            false,
            function(
                0x120,
                1,
                Returns::Cell,
                vec![tree::Stmt::Return(Some(p(0)))],
            ),
        )
    };
    let cur2 = Method {
        slot: Some(20),
        ..member(
            Role::Method,
            false,
            function(
                0x130,
                1,
                Returns::Cell,
                vec![tree::Stmt::Return(Some(p(0)))],
            ),
        )
    };
    let mut add_int_fn = function(0x140, 2, Returns::Void, vec![]);
    let mut int_var = VarInfo::new(Width::Cell);
    int_var.kind = Kind::I32;
    add_int_fn.head.vars.insert(Var::Param(1), int_var);
    let add1 = Method {
        slot: Some(3),
        ..member(Role::Method, false, add_int_fn)
    };
    let add2 = Method {
        slot: Some(11),
        ..member(
            Role::Method,
            false,
            function(0x150, 2, Returns::Void, vec![]),
        )
    };
    let reset1 = Method {
        slot: Some(4),
        ..member(
            Role::Method,
            false,
            function(0x160, 1, Returns::Void, vec![]),
        )
    };
    let reset2 = Method {
        slot: Some(25),
        ..member(
            Role::Method,
            false,
            function(0x170, 1, Returns::Void, vec![]),
        )
    };
    let exec1 = Method {
        slot: Some(5),
        ..member(
            Role::Method,
            false,
            function(0x180, 2, Returns::Void, vec![]),
        )
    };
    let exec2 = Method {
        slot: Some(30),
        ..member(
            Role::Method,
            false,
            function(0x190, 2, Returns::Void, vec![]),
        )
    };
    let enum1 = Method {
        slot: Some(6),
        ..member(
            Role::Method,
            false,
            function(
                0x1A0,
                1,
                Returns::Cell,
                vec![tree::Stmt::Return(Some(p(0)))],
            ),
        )
    };
    let enum2 = Method {
        slot: Some(7),
        ..member(
            Role::Method,
            false,
            function(
                0x1B0,
                1,
                Returns::Cell,
                vec![tree::Stmt::Return(Some(p(0)))],
            ),
        )
    };

    let mut cls = class(cls_key.0, ClassKind::Class);
    cls.interfaces = vec![icollection, ienumerator, iscript];
    cls.methods = vec![
        copy1, copy2, cur1, cur2, add1, add2, reset1, reset2, exec1, exec2, enum1, enum2,
    ];
    let unit = Unit {
        program: PROGRAM,
        imports: Vec::new(),
        classes: vec![cls],
        functions: Vec::new(),
        front: None,
    };
    let text = file(&unit, &names, &project, Options::default()).text;
    // Invalid BCL explicit targets (`ICollection.CopyTo(Cell, Cell)`, `IEnumerator.get_Current()`)
    // are disambiguated by slot instead of triggering `CS0539` or `CS0111`.
    assert!(
        text.contains("\n    public virtual void CopyTo(Cell p1, Cell p2) // func_000100\n"),
        "{text}"
    );
    assert!(
        text.contains("\n    public virtual void CopyTo_10(Cell p1, Cell p2) // func_000110\n"),
        "{text}"
    );
    assert!(
        text.contains("\n    public virtual Cell get_Current() // func_000120\n"),
        "{text}"
    );
    assert!(
        text.contains("\n    public virtual Cell get_Current_20() // func_000130\n"),
        "{text}"
    );
    // Valid BCL (`IEnumerator.Reset()`) and non-generic script interface (`IScriptFace.Execute`)
    // explicit targets qualify explicitly without `public`/`virtual`.
    assert!(
        text.contains("\n    public virtual void Reset() // func_000160\n"),
        "{text}"
    );
    assert!(
        text.contains("\n    void IEnumerator.Reset() // func_000170\n"),
        "{text}"
    );
    assert!(
        text.contains("\n    public virtual void Execute(Cell p1) // func_000180\n"),
        "{text}"
    );
    assert!(
        text.contains("\n    void IScriptFace.Execute(Cell p1) // func_000190\n"),
        "{text}"
    );
    // Unmapped slot 7 never guesses an arbitrary interface from `class.interfaces`.
    assert!(
        text.contains("\n    public virtual Cell GetEnumerator() // func_0001A0\n"),
        "{text}"
    );
    assert!(
        text.contains("\n    public virtual Cell GetEnumerator_7() // func_0001B0\n"),
        "{text}"
    );
    // Distinct parameter types (`Add(int)` vs `Add(Cell)`) are valid C# overloads and stay public.
    assert!(
        text.contains("\n    public virtual void Add(int p1) // func_000140\n"),
        "{text}"
    );
    assert!(
        text.contains("\n    public virtual void Add(Cell p1) // func_000150\n"),
        "{text}"
    );
    // The program's own members: the stubs of the runtime's interfaces are none of them.
    let stub = |line: &&str| line.ends_with("=> throw null;");
    assert!(text.lines().any(|line| stub(&line)), "{text}");
    let text: String = text.lines().filter(|line| !stub(line)).collect();
    assert!(
        !text.contains("ICollection.CopyTo")
            && !text.contains("IEnumerator.get_Current")
            && !text.contains("public void IEnumerator.Reset")
            && !text.contains("virtual void IEnumerator.Reset")
            && !text.contains("public void IScriptFace.Execute")
            && !text.contains("IScriptFace.GetEnumerator"),
        "{text}"
    );
    // Verify `holds_pointer` also marks types calling `addr(ref ...)` as `unsafe`.
    assert!(holds_pointer("        zero_bytes(addr(ref Global_0), 16);"));
    assert!(!holds_pointer("        my_addr(x);"));
}

#[test]
fn two_overloads_a_cell_ties_keep_the_first_name_alone() {
    let cls_key = TypeKey(0xBB00_0000_0000_0013);
    let mut project = Project::default();
    project.types.insert(cls_key, TypeFacts::default());
    let mut names = Names::default();
    names.methods.insert((cls_key, 1), "CopyTo".to_owned());
    names.methods.insert((cls_key, 10), "CopyTo".to_owned());
    // `CopyTo(void* p1, int p2)` and `CopyTo(object p1, int p2)`: a cell reaches both.
    let copy = |at: u32, slot: u32, first: Kind| {
        let mut f = function(at, 3, Returns::Void, vec![]);
        for (n, kind) in [(1, first), (2, Kind::I32)] {
            let mut info = VarInfo::new(Width::Cell);
            info.kind = kind;
            f.head.vars.insert(Var::Param(n), info);
        }
        Method {
            slot: Some(slot),
            ..member(Role::Method, false, f)
        }
    };
    let mut cls = class(cls_key.0, ClassKind::Class);
    cls.methods = vec![
        copy(0x100, 1, Kind::Pointer),
        copy(0x110, 10, Kind::Object("System.Object".to_owned())),
    ];
    let unit = Unit {
        program: PROGRAM,
        imports: Vec::new(),
        classes: vec![cls],
        functions: Vec::new(),
        front: None,
    };
    let text = file(&unit, &names, &project, Options::default()).text;
    assert!(
        text.contains("\n    public virtual void CopyTo(void* p1, int p2) // func_000100\n"),
        "{text}"
    );
    assert!(
        text.contains("\n    public virtual void CopyTo_10(object p1, int p2) // func_000110\n"),
        "{text}"
    );
}
