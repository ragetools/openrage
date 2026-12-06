//! What the program's tables and the project name: globals, calls, other programs' types and constructors.

use super::*;

#[test]
fn a_global_is_of_the_program_its_import_names() {
    let global = |program: u32, offset: u32, statics: bool| Var::Global {
        program,
        offset,
        statics,
    };
    assert_eq!(
        steps("load_global_u64", &[0, 0x10]),
        [var(global(PROGRAM, 0x10, false)), Op::Cast(Scalar::U64)]
    );
    assert_eq!(
        steps("load_static_i32", &[1, 0, 0x20, 0, 0]),
        [var(global(OTHER, 0x2000, true)), Op::Cast(Scalar::I32)]
    );
    assert_eq!(
        steps("store_global_u8", &[1, 4]),
        [Op::Cast(Scalar::U8), Op::Set(global(OTHER, 4, false))]
    );
    // The program imports one other: a second is past its table.
    assert!(refused("load_global_u64", &[2, 0x10]));
    let address = |var: Var| Op::Push {
        e: Expr::AddrOf { var, cell: 0 },
        cells: 1,
    };
    assert_eq!(
        steps("static_address", &[0, 8, 0, 0, 0]),
        [address(global(PROGRAM, 8, true))]
    );
    let loaded = Op::LoadBytes {
        offset: 0,
        bytes: 24,
    };
    assert_eq!(
        steps("load_global_bytes", &[0, 8, 24]),
        [address(global(PROGRAM, 8, false)), loaded]
    );
    // The address goes under the cells the instruction pops, where a store looks for it.
    let stored = Op::StoreBytes {
        offset: 0,
        bytes: 16,
        cells: 2,
    };
    assert_eq!(
        steps("store_global_bytes", &[0, 8, 16]),
        [
            address(global(PROGRAM, 8, false)),
            Op::Sink { depth: 3 },
            stored
        ]
    );
    let small = Op::StoreBytes {
        offset: 0,
        bytes: 5,
        cells: 1,
    };
    assert_eq!(
        steps("store_global_bytes", &[0, 8, 5]),
        [address(global(PROGRAM, 8, false)), Op::Swap, small]
    );
    let guid = Op::Push {
        e: Expr::GuidEmpty,
        cells: 2,
    };
    assert_eq!(steps("builtin_global", &[3]), [guid]);
    let cell = Expr::Cell {
        base: Box::new(Expr::BuiltinGlobal(4)),
        index: 0,
    };
    assert_eq!(
        steps("builtin_global", &[4]),
        [Op::Push { e: cell, cells: 1 }]
    );
    // No program was seen to read builtin global 2: its cells are not known.
    assert!(refused("builtin_global", &[2]));
}

#[test]
fn a_call_states_its_cells_where_a_table_holds_them_and_says_so_where_none_does() {
    let local = |at: u32| Callee::Local {
        at,
        name: format!("func_{at:06X}"),
    };
    let known = Op::Call {
        callee: local(0x40),
        args: 3,
        returns: 2,
    };
    assert_eq!(
        steps("call", &[0, 0x40, 0, 0, 0]),
        std::slice::from_ref(&known)
    );
    assert_eq!(steps("call_short", &[0, 0x40, 0]), [known]);
    // The program's function table holds no function at 0x41.
    let unknown = Op::Unsized {
        callee: local(0x41),
        args: None,
        returns: None,
    };
    assert_eq!(steps("call_short", &[0, 0x41, 0]), [unknown]);

    let import = Callee::Import {
        module: "program_00000011".to_owned(),
        name: "func_000020".to_owned(),
        program: OTHER,
        at: 0x20,
    };
    let alone = Op::Unsized {
        callee: import.clone(),
        args: None,
        returns: None,
    };
    assert_eq!(steps("call_short", &[1, 0x20, 0]), [alone]);
    let indexed = Op::Call {
        callee: import,
        args: 3,
        returns: 1,
    };
    let with = steps_in(&project(), "call_short", &[1, 0x20, 0]);
    assert_eq!(with, Ok(vec![indexed]));

    let native = Callee::Native {
        namespace: None,
        name: "rva_01020304".to_owned(),
        hash: 0,
        rva: 0x0102_0304,
    };
    let native = Op::Call {
        callee: native,
        args: 5,
        returns: 1,
    };
    assert_eq!(steps("call_native", &[4, 3, 2, 1, 5, 1]), [native]);
    assert_eq!(
        steps("call_delegate", &[3, 0, 1, 0]),
        [operation("invoke_delegate", 3, 1)]
    );
    let builtin = |method: u32| Callee::Builtin {
        path: format!("type_80000000.Method_{method}"),
        ty: 0,
        method,
    };
    let sized = Op::Call {
        callee: builtin(5),
        args: 2,
        returns: 1,
    };
    assert_eq!(steps("call_builtin", &[5, 0]), [sized]);
    let open = Op::Unsized {
        callee: builtin(1),
        args: None,
        returns: None,
    };
    assert_eq!(steps("call_builtin", &[1, 0]), [open]);
}

#[test]
fn a_type_of_another_program_is_named_by_the_project_or_refused() {
    let cast = |name: &str| Callee::Intrinsic {
        name: format!("try_cast<{name}>"),
        ty: None,
        wrapper: Some(format!("try_cast_{name}_")),
    };
    let own = Op::Call {
        callee: cast(OWN_TYPE),
        args: 1,
        returns: 1,
    };
    assert_eq!(steps("cast", &[0, 0, 0, 0, 0]), [own]);
    // Type 1 is the imported program's first: this program holds neither its name nor its size.
    assert!(refused("cast", &[1, 0, 0, 0, 0]));
    assert!(refused("box", &[1, 0, 0, 0]));
    let named = Op::Call {
        callee: cast("type_1122334455667788"),
        args: 1,
        returns: 1,
    };
    let with = steps_in(&project(), "cast", &[1, 0, 0, 0, 0]);
    assert_eq!(with, Ok(vec![named]));
    let unboxed = steps_in(&project(), "unbox", &[1, 0, 0, 0]);
    let twelve = Op::LoadBytes {
        offset: 8,
        bytes: 12,
    };
    assert_eq!(unboxed, Ok(vec![twelve]));
    // A type id past every import's range is no type of the program.
    assert!(steps_in(&project(), "cast", &[2, 0, 0, 0, 0]).is_err());
    let builtin = Op::Call {
        callee: cast("type_8000000B"),
        args: 1,
        returns: 1,
    };
    assert_eq!(steps("cast_builtin", &[11, 0]), [builtin]);
}

#[test]
fn a_new_object_goes_under_the_arguments_its_constructor_was_given() {
    let object = Op::Push {
        e: Expr::NewObject(own_type()),
        cells: 1,
    };
    let copy = Op::Copy { depth: 0, cells: 1 };
    assert_eq!(
        steps("new_object", &[0, 0, 0, 0, 1]),
        [object.clone(), copy.clone()]
    );
    let under = Op::Sink { depth: 4 };
    assert_eq!(
        steps("new_object", &[0, 0, 0, 0, 3]),
        [object.clone(), copy.clone(), under.clone(), under]
    );
    assert!(refused("new_object", &[0, 0, 0, 0, 0]));
    assert_eq!(steps("new_object_plain", &[0, 0, 0, 0]), [object]);
    let weak = VmType {
        name: "weak_reference".to_owned(),
        byte_size: 0,
        id: 0,
        flags: 0,
    };
    let weak = Op::Push {
        e: Expr::NewObject(weak),
        cells: 1,
    };
    assert_eq!(steps("new_weak_reference", &[]), [weak]);

    // Builtin type 20, method 0: a constructor of five cells, the object among them.
    let array = VmType {
        name: "type_80000014".to_owned(),
        byte_size: 40,
        id: 0x8000_0014,
        flags: 0x000D_2000,
    };
    let constructor = |ty: u32, method: u32, args: u32| Op::Call {
        callee: Callee::Builtin {
            path: format!("type_{:08X}.Method_{method}", 0x8000_0000 | ty),
            ty,
            method,
        },
        args,
        returns: 0,
    };
    let made = [
        Op::Push {
            e: Expr::NewObject(array.clone()),
            cells: 1,
        },
        copy,
        Op::Sink { depth: 6 },
        Op::Sink { depth: 6 },
        constructor(20, 0, 5),
    ];
    assert_eq!(steps("new_builtin", &[0, 20]), made);
    // A method the table does not hold, and one that returns a cell and so constructs nothing.
    assert!(refused("new_builtin", &[9, 20]));
    assert!(refused("new_builtin", &[3, 0]));

    // Builtin type 21 is sixteen bytes; its method 1 takes the value's address and two cells.
    let value = [
        Op::Push {
            e: Expr::ZeroSlots(2),
            cells: 2,
        },
        Op::AddrOfTop { cells: 2 },
        Op::Raise { depth: 5 },
        Op::Raise { depth: 5 },
        constructor(21, 1, 3),
    ];
    assert_eq!(steps("new_builtin_value", &[1, 21]), value);
    let alloc = [
        Op::Push {
            e: Expr::ZeroSlots(2),
            cells: 2,
        },
        Op::AddrOfTop { cells: 2 },
        Op::Raise { depth: 4 },
    ];
    assert_eq!(steps("alloc_value", &[2, 2]), alloc);
    assert_eq!(steps("alloc_value", &[2, 1]), alloc[..2]);
    assert!(refused("alloc_value", &[2, 0]));
    let elements = Op::NewArray {
        ty: array,
        wrapper: "NewArray_type_80000014".to_owned(),
    };
    assert_eq!(steps("new_array_builtin", &[20]), [elements]);
    let own = Op::NewArray {
        ty: own_type(),
        wrapper: format!("NewArray_{OWN_TYPE}"),
    };
    assert_eq!(steps("new_array", &[0, 0, 0, 0]), [own]);
}

#[test]
fn the_address_of_cells_on_the_stack_is_handed_a_copy_of_them() {
    let address = |cells: u32| {
        [
            Op::Copy { depth: 0, cells },
            Op::Call {
                callee: Callee::Intrinsic {
                    name: STACK_VALUE.to_owned(),
                    ty: None,
                    wrapper: None,
                },
                args: cells,
                returns: 1,
            },
        ]
    };
    assert_eq!(steps("stack_address", &[1]), address(1));
    assert_eq!(steps("stack_address", &[2]), address(2));
    assert!(refused("stack_address", &[0]));
}
