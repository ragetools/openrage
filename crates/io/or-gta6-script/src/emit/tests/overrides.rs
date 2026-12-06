//! `override` kept where C# accepts it and taken off where it does not.

use super::*;

#[test]
fn cs0115_override_verification_strips_invalid_and_preserves_valid_and_external() {
    let sys_obj = TypeKey(0x8000_0001);
    let struct_base = TypeKey(0xCC01);
    let grand_base = TypeKey(0xCC10);
    let mid_cls = TypeKey(0xCC20);
    let leaf_cls = TypeKey(0xCC30);
    let obj_sub = TypeKey(0xCC40);
    let struct_sub = TypeKey(0xCC50);
    let ext_base = TypeKey(0xDD01);
    let ext_mid = TypeKey(0xCC60);
    let ext_leaf = TypeKey(0xCC70);

    let typed_fn = |at: u32, ret_kind: Option<Kind>, p1_kind: Option<Kind>| {
        let returns = match &ret_kind {
            Some(_) => Returns::Cell,
            None => Returns::Void,
        };
        let params = if p1_kind.is_some() { 2 } else { 1 };
        let body = match &ret_kind {
            Some(_) => vec![tree::Stmt::Return(Some(p(0)))],
            None => vec![tree::Stmt::Return(None)],
        };
        let mut f = function(at, params, returns, body);
        if let Some(kind) = p1_kind {
            let mut info = VarInfo::new(Width::Cell);
            info.kind = kind;
            f.head.vars.insert(Var::Param(1), info);
        }
        f
    };

    let slotted = |slot: u32, overrides: bool, f: tree::Function| Method {
        slot: Some(slot),
        overrides,
        ..member(Role::Method, false, f)
    };

    let mut project = Project::default();
    project.types.insert(
        struct_base,
        TypeFacts {
            byte_size: 8,
            flags: 0x04,
            ..TypeFacts::default()
        },
    );
    let mut set_ret = |at: u32, kind: Kind| {
        project.signatures.insert(
            FunctionKey::new(PROGRAM, at),
            crate::project::Signature {
                params: Vec::new(),
                returns: 1,
                result: kind,
            },
        );
    };

    // GrandBase (higher offset than Leaf on purpose to test emission-order independence):
    //   virtual Cell Method_5(int p1)
    //   virtual Cell Method_6()
    //   void Plain() (non-virtual!)
    let gb_m5 = slotted(
        5,
        false,
        typed_fn(0x500, Some(Kind::Unknown), Some(Kind::I32)),
    );
    let gb_m6 = slotted(6, false, typed_fn(0x510, Some(Kind::Unknown), None));
    let gb_plain = member(Role::Method, false, typed_fn(0x520, None, None));
    let mut grand = class(grand_base.0, ClassKind::Class);
    grand.methods = vec![gb_m5, gb_m6, gb_plain];

    // Mid : GrandBase
    //   override Cell Method_5(int p1) -> VALID (matches GrandBase virtual)
    //   override Cell Method_5(Cell p1) -> INVALID (param type mismatch: Cell != int)
    //   override int Method_6() -> INVALID (return type mismatch: int != Cell)
    //   override Cell Method_99() -> INVALID (not on GrandBase or object)
    let mid_m5_ok = slotted(
        5,
        true,
        typed_fn(0x200, Some(Kind::Unknown), Some(Kind::I32)),
    );
    let mid_m5_bad = slotted(
        15,
        true,
        typed_fn(0x210, Some(Kind::Unknown), Some(Kind::Unknown)),
    );
    let mid_m6_bad = slotted(6, true, typed_fn(0x220, Some(Kind::I32), None));
    set_ret(0x220, Kind::I32);
    let mid_m99_bad = slotted(99, true, typed_fn(0x230, Some(Kind::Unknown), None));
    let mut mid = class(mid_cls.0, ClassKind::Class);
    mid.base = Some(grand_base);
    mid.methods = vec![mid_m5_ok, mid_m5_bad, mid_m6_bad, mid_m99_bad];

    // Leaf : Mid (lowest offset -> emitted BEFORE Mid and GrandBase!)
    //   override Cell Method_5(int p1) -> VALID (chains through Mid to GrandBase virtual)
    //   override Cell Method_99() -> INVALID (Mid's override was invalid too)
    //   override void Plain() -> INVALID (GrandBase.Plain is non-virtual)
    let leaf_m5_ok = slotted(
        5,
        true,
        typed_fn(0x100, Some(Kind::Unknown), Some(Kind::I32)),
    );
    let leaf_m99_bad = slotted(99, true, typed_fn(0x110, Some(Kind::Unknown), None));
    let leaf_plain_bad = slotted(20, true, typed_fn(0x120, None, None));
    let mut leaf = class(leaf_cls.0, ClassKind::Class);
    leaf.base = Some(mid_cls);
    leaf.methods = vec![leaf_m5_ok, leaf_m99_bad, leaf_plain_bad];

    // ObjSub : System.Object
    //   override string ToString() -> VALID
    //   override bool Equals(object p1) -> VALID
    //   override int GetHashCode() -> VALID
    //   override Cell Method_13(Cell p1) -> INVALID
    //   override bool Equals(Cell p1) -> INVALID (param type mismatch)
    let obj_tostring = slotted(1, true, typed_fn(0x300, Some(Kind::String), None));
    set_ret(0x300, Kind::String);
    let obj_equals_ok = slotted(
        2,
        true,
        typed_fn(
            0x310,
            Some(Kind::Bool),
            Some(Kind::Object("System.Object".to_owned())),
        ),
    );
    set_ret(0x310, Kind::Bool);
    let obj_hash = slotted(3, true, typed_fn(0x320, Some(Kind::I32), None));
    set_ret(0x320, Kind::I32);
    let obj_m13_bad = slotted(
        13,
        true,
        typed_fn(0x330, Some(Kind::Unknown), Some(Kind::Unknown)),
    );
    let obj_equals_bad = slotted(
        14,
        true,
        typed_fn(0x340, Some(Kind::Bool), Some(Kind::Unknown)),
    );
    set_ret(0x340, Kind::Bool);
    let mut obj_sub_cls = class(obj_sub.0, ClassKind::Class);
    obj_sub_cls.base = Some(sys_obj);
    obj_sub_cls.methods = vec![
        obj_tostring,
        obj_equals_ok,
        obj_hash,
        obj_m13_bad,
        obj_equals_bad,
    ];

    // StructSub : StructBase (resolved value type -> strip override)
    let struct_sub_m3 = slotted(3, true, typed_fn(0x380, Some(Kind::Unknown), None));
    let mut struct_sub_cls = class(struct_sub.0, ClassKind::Class);
    struct_sub_cls.base = Some(struct_base);
    struct_sub_cls.methods = vec![struct_sub_m3];

    // ExtMid : ExternalBase & ExtLeaf : ExtMid (external base -> preserve override on both!)
    let ext_mid_m13 = slotted(
        13,
        true,
        typed_fn(0x400, Some(Kind::Unknown), Some(Kind::Unknown)),
    );
    let mut ext_mid_cls = class(ext_mid.0, ClassKind::Class);
    ext_mid_cls.base = Some(ext_base);
    ext_mid_cls.methods = vec![ext_mid_m13];

    let ext_leaf_m13 = slotted(
        13,
        true,
        typed_fn(0x410, Some(Kind::Unknown), Some(Kind::Unknown)),
    );
    let mut ext_leaf_cls = class(ext_leaf.0, ClassKind::Class);
    ext_leaf_cls.base = Some(ext_mid);
    ext_leaf_cls.methods = vec![ext_leaf_m13];

    let mut names = Names::default();
    names.types.insert(sys_obj.0, "System.Object".to_owned());
    names.types.insert(struct_base.0, "StructBase".to_owned());
    names.types.insert(grand_base.0, "GrandBase".to_owned());
    names.types.insert(mid_cls.0, "Mid".to_owned());
    names.types.insert(leaf_cls.0, "Leaf".to_owned());
    names.types.insert(obj_sub.0, "ObjSub".to_owned());
    names.types.insert(struct_sub.0, "StructSub".to_owned());
    names.types.insert(ext_base.0, "ExternalBase".to_owned());
    names.types.insert(ext_mid.0, "ExtMid".to_owned());
    names.types.insert(ext_leaf.0, "ExtLeaf".to_owned());
    names
        .functions
        .insert(FunctionKey::new(PROGRAM, 0x520), "Plain".to_owned());
    names.methods.insert((mid_cls, 15), "Method_5".to_owned());
    names.methods.insert((leaf_cls, 20), "Plain".to_owned());
    names.methods.insert((obj_sub, 1), "ToString".to_owned());
    names.methods.insert((obj_sub, 2), "Equals".to_owned());
    names.methods.insert((obj_sub, 3), "GetHashCode".to_owned());
    names.methods.insert((obj_sub, 14), "Equals".to_owned());

    let unit = Unit {
        program: PROGRAM,
        imports: Vec::new(),
        classes: vec![
            leaf,
            mid,
            grand,
            obj_sub_cls,
            struct_sub_cls,
            ext_mid_cls,
            ext_leaf_cls,
        ],
        functions: Vec::new(),
        front: None,
    };

    let text = file(&unit, &names, &project, Options::default()).text;
    for expected in [
        // Valid same-file chain overrides preserved (even though Leaf preceded GrandBase).
        "    public override Cell Method_5(int p1) // func_000100",
        "    public override Cell Method_5(int p1) // func_000200",
        // Mismatched / missing / non-virtual same-file overrides stripped.
        "    public Cell Method_5(Cell p1) // func_000210",
        "    public int Method_6() // func_000220",
        "    public Cell Method_99() // func_000230",
        "    public Cell Method_99() // func_000110",
        "    public void Plain() // func_000120",
        // System.Object overrides: valid ones kept, non-object / wrong-sig stripped.
        "    public override string ToString() // func_000300",
        "    public override bool Equals(object p1) // func_000310",
        "    public override int GetHashCode() // func_000320",
        "    public Cell Method_13(Cell p1) // func_000330",
        "    public bool Equals(Cell p1) // func_000340",
        // Struct base: override stripped.
        "    public Cell Method_3() // func_000380",
        // External cross-file base chain: overrides preserved.
        "    public override Cell Method_13(Cell p1) // func_000400",
        "    public override Cell Method_13(Cell p1) // func_000410",
    ] {
        assert!(
            text.lines().any(|l| l == expected),
            "missing `{expected}` in:\n{text}"
        );
    }
}
