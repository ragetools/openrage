//! Who may reach a member: `internal` where other code reaches it, `public` where it fills a slot.

use super::*;

#[test]
fn a_member_is_internal_where_other_code_reaches_it_and_public_where_it_fills_a_slot() {
    let names = Names::default();
    // A program the project closes, of whose functions and types nothing outside it reaches any.
    let mut closed = project();
    closed.outside.closed = vec![PROGRAM];
    closed.outside.unnamed = vec![
        (TypeKey(0x0123_4567_89AB_CDEF), PROGRAM),
        (TypeKey(0xBB), PROGRAM),
    ];
    closed.outside.unnamed.sort_unstable();
    let text = file(&program(), &names, &closed, Options::default()).text;
    for line in [
        // Reached from nowhere but its own class: no word.
        "    static void func_0000C0(Cell p0)",
        "    Cell func_000080 => (int)f_8;",
        // A slot's filler is public, whoever calls it.
        "    public override Cell Method_3(Cell p1) // func_000060",
        // The closure's method calls the program's function, which its class therefore reaches.
        "    internal static void func_000000(Cell p0)",
        // A nested class is reached from outside the class it is nested in.
        "    internal class type_00000000000000BB // a closure",
    ] {
        assert!(
            text.lines().any(|l| l == line),
            "no line `{line}` in:\n{text}"
        );
    }
    assert!(text.contains("\n    int f_8;\n"), "{text}");
    // Off, no member says who reaches it.
    let off = Options::default().without(Pass::Modifiers);
    let text = file(&program(), &names, &closed, off).text;
    assert!(
        !text.contains("internal ") && !text.contains("public "),
        "{text}"
    );
}

#[test]
fn cs0122_store_bytes_load_bytes_construct_and_inherited_fields_are_internal() {
    let outer_key = TypeKey(0x4845_535A_02F8_5996);
    let inner_key = TypeKey(0x4845_535A_02F8_5997);
    let base_key = TypeKey(0x4845_535A_02F8_5998);
    let derived_key = TypeKey(0x4845_535A_02F8_5999);
    let vm_ty = |key: TypeKey| VmType {
        name: key.to_string(),
        byte_size: 0x60,
        id: 5,
        flags: 0,
    };

    // Free function constructs `outer_key` with `StoreBytes` (16-byte handle field `f_2C`),
    // constructs a nested `inner_key` with `StoreBytes` (`f_10`) inside the same `Group::Construct`,
    // reads `outer_key.f_3C` via `ExprSugar::Field` + `LoadBytes`, takes `&outer_key.f_4C` via
    // `ExprSugar::Field` + `ByteOffset`, and writes `outer_key.f_50` via an unwrapped `StoreBytes`
    // on a typed local.
    let construct_parts = vec![
        Stmt::Assign {
            target: Var::Local(0),
            value: Expr::NewObject(vm_ty(outer_key)),
        },
        Stmt::StoreBytes {
            addr: Expr::Var(Var::Local(0)),
            offset: 0x2C,
            bytes: 16,
            value: Expr::ZeroSlots(2),
        },
        Stmt::Assign {
            target: Var::Local(1),
            value: Expr::NewObject(vm_ty(inner_key)),
        },
        Stmt::StoreBytes {
            addr: Expr::Var(Var::Local(1)),
            offset: 0x10,
            bytes: 16,
            value: Expr::ZeroSlots(2),
        },
        Stmt::Store {
            kind: StoreKind::Ref,
            addr: Expr::Var(Var::Local(0)),
            offset: 0x8,
            value: Expr::Var(Var::Local(1)),
        },
    ];
    let load_bytes = Expr::sugar(
        ExprSugar::Field { owner: outer_key },
        Expr::LoadBytes {
            addr: Box::new(Expr::Var(Var::Local(0))),
            offset: 0x3C,
            bytes: 16,
        },
    );
    let byte_off = Expr::sugar(
        ExprSugar::Field { owner: outer_key },
        Expr::ByteOffset {
            addr: Box::new(Expr::Var(Var::Local(0))),
            offset: Box::new(Expr::Const(Const::i32(0x4C))),
        },
    );
    let mut free_fn = function(
        0x10,
        0,
        Returns::Void,
        vec![
            tree::Stmt::Sugar(Box::new(tree::Sugar::Group {
                kind: tree::Group::Construct,
                parts: construct_parts,
            })),
            tree::Stmt::Simple(Stmt::Assign {
                target: Var::Local(2),
                value: load_bytes,
            }),
            tree::Stmt::Simple(Stmt::Assign {
                target: Var::Local(3),
                value: byte_off,
            }),
            tree::Stmt::Simple(Stmt::StoreBytes {
                addr: Expr::Var(Var::Local(0)),
                offset: 0x50,
                bytes: 16,
                value: Expr::ZeroSlots(2),
            }),
        ],
    );
    let mut obj_var = VarInfo::new(Width::Cell);
    obj_var.kind = Kind::Object(outer_key.to_string());
    free_fn.head.vars.insert(Var::Local(0), obj_var);

    // Derived class reads inherited `f_8` declared on `base_key`, while `base_key.f_10` stays private.
    let derived_read = Expr::sugar(
        ExprSugar::Field { owner: derived_key },
        Expr::Load {
            ty: Scalar::I32,
            addr: Box::new(p(0)),
            offset: 0x8,
        },
    );
    let derived_fn = function(
        0x40,
        1,
        Returns::Cell,
        vec![tree::Stmt::Return(Some(derived_read))],
    );

    let mut outer = class(outer_key.0, ClassKind::Class);
    outer.fields = vec![
        field(0x8, 8, Kind::Object(inner_key.to_string()), false),
        field(0x2C, 16, Kind::Handle, false),
        field(0x3C, 16, Kind::Handle, false),
        field(0x4C, 4, Kind::I32, false),
        field(0x50, 16, Kind::Handle, false),
        field(0x60, 4, Kind::I32, false),
    ];
    let mut inner = class(inner_key.0, ClassKind::Class);
    inner.fields = vec![
        field(0x10, 16, Kind::Handle, false),
        field(0x20, 4, Kind::I32, false),
    ];
    let mut base = class(base_key.0, ClassKind::Class);
    base.fields = vec![
        field(0x8, 4, Kind::I32, false),
        field(0x10, 4, Kind::I32, false),
    ];
    let mut derived = class(derived_key.0, ClassKind::Class);
    derived.base = Some(base_key);
    derived.methods = vec![member(Role::Method, false, derived_fn)];

    let unit = Unit {
        program: PROGRAM,
        imports: Vec::new(),
        classes: vec![outer, inner, base, derived],
        functions: vec![Method::free(free_fn)],
        front: None,
    };
    let mut closed = Project::default();
    closed.outside.closed = vec![PROGRAM];
    closed.outside.unnamed = vec![
        (outer_key, PROGRAM),
        (inner_key, PROGRAM),
        (base_key, PROGRAM),
        (derived_key, PROGRAM),
    ];
    closed.outside.unnamed.sort_unstable();
    closed.types.insert(
        derived_key,
        TypeFacts {
            base: Some(base_key),
            ..TypeFacts::default()
        },
    );

    let text = file(&unit, &Names::default(), &closed, Options::default()).text;
    for expected in [
        "    internal type_4845535A02F85997 f_8;",
        "    internal Handle f_2C;",
        "    internal Handle f_3C;",
        "    internal int f_4C;",
        "    internal Handle f_50;",
        "    internal Handle f_10;",
        "    internal int f_8;",
    ] {
        assert!(
            text.lines().any(|l| l == expected),
            "missing `{expected}` in:\n{text}"
        );
    }
    // Unreached fields stay private.
    assert!(text.contains("\n    int f_60;\n"), "{text}");
    assert!(text.contains("\n    int f_20;\n"), "{text}");
    assert!(text.contains("\n    int f_10;\n"), "{text}");
}
