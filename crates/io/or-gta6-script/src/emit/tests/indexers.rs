//! Indexers whose accessors come to one signature, told apart and read back.

use super::*;

#[test]
fn indexer_disambiguates_duplicate_get_item_and_unpaired_set_item_and_reparses() {
    use crate::project::{Member, Param, Signature};
    use crate::reparse::{agrees_file, agrees_members, unfiled};

    let cls_key = TypeKey(0xEE10);
    let ilist_only_key = TypeKey(0xEE20);
    let ilist_iface = TypeKey(0xEE90);

    let int_var = VarInfo {
        kind: Kind::I32,
        ..VarInfo::new(Width::Cell)
    };
    let obj_var = VarInfo {
        kind: Kind::Object("System.Object".to_owned()),
        ..VarInfo::new(Width::Cell)
    };

    let mut project = Project::default();
    let mut names = Names::default();
    names.types.insert(cls_key.0, "IndexedList".to_owned());
    names.types.insert(ilist_only_key.0, "RawIList".to_owned());
    names
        .types
        .insert(ilist_iface.0, "System.Collections.IList".to_owned());

    let register = |project: &mut Project,
                    names: &mut Names,
                    owner: TypeKey,
                    at: u32,
                    slot: u32,
                    name: &str,
                    params: Vec<Kind>,
                    returns: u32,
                    result: Kind| {
        let key = FunctionKey::new(PROGRAM, at);
        project.members.insert(
            key,
            Member {
                owner,
                role: Role::Method,
                is_static: false,
                slot: Some(slot),
            },
        );
        names.methods.insert((owner, slot), name.to_owned());
        project.signatures.insert(
            key,
            Signature {
                params: params
                    .into_iter()
                    .map(|kind| Param { kind, cells: 1 })
                    .collect(),
                returns,
                result,
            },
        );
    };

    // Primary indexer pair: `this[int p1]` (get at 0x200 slot 10, set at 0x220 slot 11).
    // Duplicate `get_Item(int)` at 0x300 slot 20 (triggers CS0082 unless renamed).
    // Unpaired `set_Item(int, object)` at 0x100 slot 21 (before indexer by offset!) and
    // another unpaired `set_Item(int, object)` at 0x320 slot 22 (after indexer, CS0470).
    let obj_kind = Kind::Object("System.Object".to_owned());
    register(
        &mut project,
        &mut names,
        cls_key,
        0x200,
        10,
        "get_Item",
        vec![Kind::Unknown, Kind::I32],
        1,
        Kind::Unknown,
    );
    register(
        &mut project,
        &mut names,
        cls_key,
        0x220,
        11,
        "set_Item",
        vec![Kind::Unknown, Kind::I32, Kind::Unknown],
        0,
        Kind::Unknown,
    );
    register(
        &mut project,
        &mut names,
        cls_key,
        0x300,
        20,
        "get_Item",
        vec![Kind::Unknown, Kind::I32],
        1,
        Kind::Unknown,
    );
    register(
        &mut project,
        &mut names,
        cls_key,
        0x100,
        21,
        "set_Item",
        vec![Kind::Unknown, Kind::I32, obj_kind.clone()],
        0,
        Kind::Unknown,
    );
    register(
        &mut project,
        &mut names,
        cls_key,
        0x320,
        22,
        "set_Item",
        vec![Kind::Unknown, Kind::I32, obj_kind.clone()],
        0,
        Kind::Unknown,
    );
    // Class implementing `System.Collections.IList` with no `this[...]` but an unpaired `set_Item`.
    register(
        &mut project,
        &mut names,
        ilist_only_key,
        0x400,
        30,
        "set_Item",
        vec![Kind::Unknown, Kind::I32, obj_kind.clone()],
        0,
        Kind::Unknown,
    );

    let mut get_primary_fn = function(
        0x200,
        2,
        Returns::Cell,
        vec![tree::Stmt::Return(Some(load(Scalar::U64, 0x8)))],
    );
    get_primary_fn
        .head
        .vars
        .insert(Var::Param(1), int_var.clone());

    let mut set_primary_fn = function(
        0x220,
        3,
        Returns::Void,
        vec![store(StoreKind::U64, 0x8, p(2))],
    );
    set_primary_fn
        .head
        .vars
        .insert(Var::Param(1), int_var.clone());

    let mut get_dup_fn = function(
        0x300,
        2,
        Returns::Cell,
        vec![tree::Stmt::Return(Some(load(Scalar::U64, 0x8)))],
    );
    get_dup_fn.head.vars.insert(Var::Param(1), int_var.clone());

    let mut set_before_fn = function(0x100, 3, Returns::Void, vec![tree::Stmt::Return(None)]);
    set_before_fn
        .head
        .vars
        .insert(Var::Param(1), int_var.clone());
    set_before_fn
        .head
        .vars
        .insert(Var::Param(2), obj_var.clone());

    let mut set_after_fn = function(0x320, 3, Returns::Void, vec![tree::Stmt::Return(None)]);
    set_after_fn
        .head
        .vars
        .insert(Var::Param(1), int_var.clone());
    set_after_fn
        .head
        .vars
        .insert(Var::Param(2), obj_var.clone());

    let mut ilist_set_fn = function(0x400, 3, Returns::Void, vec![tree::Stmt::Return(None)]);
    ilist_set_fn.head.vars.insert(Var::Param(1), int_var);
    ilist_set_fn.head.vars.insert(Var::Param(2), obj_var);

    let mut cls = class(cls_key.0, ClassKind::Class);
    cls.fields = vec![field(0x8, 8, Kind::Unknown, false)];
    cls.interfaces = vec![ilist_iface];
    cls.methods = vec![
        Method {
            slot: Some(10),
            ..member(Role::Getter, false, get_primary_fn.clone())
        },
        Method {
            slot: Some(11),
            ..member(Role::Setter, false, set_primary_fn.clone())
        },
        Method {
            slot: Some(20),
            ..member(Role::Method, false, get_dup_fn)
        },
        Method {
            slot: Some(21),
            ..member(Role::Method, false, set_before_fn)
        },
        Method {
            slot: Some(22),
            ..member(Role::Method, false, set_after_fn)
        },
    ];

    let mut ilist_only = class(ilist_only_key.0, ClassKind::Class);
    ilist_only.interfaces = vec![ilist_iface];
    ilist_only.methods = vec![Method {
        slot: Some(30),
        ..member(Role::Method, false, ilist_set_fn)
    }];

    let free_fn = function(0x10, 1, Returns::Void, vec![tree::Stmt::Return(None)]);
    let unit = Unit {
        program: PROGRAM,
        imports: Vec::new(),
        classes: vec![cls, ilist_only],
        functions: vec![Method::free(free_fn.clone())],
        front: None,
    };

    let options = Options::default();
    let text = file(&unit, &names, &project, options).text;

    for expected in [
        "    public virtual Cell this[int p1] // func_000200",
        "        set // func_000220",
        "    public virtual Cell get_Item_20(int p1) // func_000300",
        "    public virtual void set_Item_21(int p1, object p2) // func_000100",
        "    public virtual void set_Item_22(int p1, object p2) // func_000320",
        "    public virtual void set_Item_30(int p1, object p2) // func_000400",
    ] {
        assert!(
            text.lines().any(|l| l == expected),
            "missing `{expected}` in:\n{text}"
        );
    }
    assert!(
        !text.contains(" get_Item(") && !text.contains(" set_Item("),
        "bare get_Item/set_Item must not remain alongside indexer or IList:\n{text}"
    );

    // Reparse round-trip cleanly parses the file and verifies both indexer accessors.
    let parsed = unfiled(&text).expect("unfiled must parse file with disambiguated indexers");
    assert_eq!(parsed.program, "program_1234ABCD");
    let file_read =
        agrees_file(&text, &names, &[&free_fn], options, &project).expect("agrees_file must read");
    assert!(file_read.iter().all(Result::is_ok), "{file_read:?}\n{text}");
    let members_read = agrees_members(
        &text,
        &[
            (&get_primary_fn, None),
            (&set_primary_fn, Some(Var::Param(2))),
        ],
        &names,
        options,
        &project,
    );
    assert!(
        members_read.iter().all(Result::is_ok),
        "{members_read:?}\n{text}"
    );
}
