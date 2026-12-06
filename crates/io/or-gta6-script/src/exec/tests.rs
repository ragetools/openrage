use super::*;

/// A listing of one function of two parameters and eight locals, written by hand, with natives to call.
const FRAME: &str = r#"[VmProgram(0x00000001U)]
public static class Program_00000001
{
    [VmFunction(0x000010)]
    public static VmValue func_000010(VmValue arg0, VmValue arg1) // 0x000010
    {
        VmValue[] parameters = new VmValue[] { arg0, arg1 };
        VmValue[] locals = new VmValue[8];
        VmValue v_000010_0 = default; VmValue v_000018_1 = default; VmValue v_000020_2 = default;
        VmValues v_000028_3 = null!; VmValues v_000030_4 = null!;
        VmValue stack_000040_0 = default; VmValue stack_000040_1 = default; VmValue stack_000050_0 = default;
        BODY
        throw new global::System.InvalidOperationException("Unexpected bytecode fallthrough.");
    }

    public static class Builtins
    {
        public static class System
        {
            public static class Delegate
            {
                public static void Ctor(VmValue p0, VmValue p1, VmValue p2) => Vm.Builtin(2, 0, 0, p0, p1, p2);
            }
            public static class Guid
            {
                public static VmValue op_Equality(VmValue p0, VmValue p1, VmValue p2, VmValue p3) => Vm.Builtin(3, 1, 1, p0, p1, p2, p3)[0];
            }
        }
    }
    public static class Native
    {
        public static class DEMO
        {
            public static VmValue GET(VmValue p0) => Vm.Native(0x0000000000000001UL, 0x00000001U, 1, p0)[0];
            public static VmValues PAIR() => Vm.Native(0x0000000000000002UL, 0x00000002U, 2);
            public static void USE(VmValue p0) => Vm.Native(0x0000000000000003UL, 0x00000003U, 0, p0);
            public static void USE2(VmValue p0, VmValue p1) => Vm.Native(0x0000000000000004UL, 0x00000004U, 0, p0, p1);
        }
    }
    public static class Operations
    {
        public static VmValue clamp_f32(VmValue p0, VmValue p1, VmValue p2) => Vm.Intrinsic("clamp_f32", 1, p0, p1, p2)[0];
        public static void array_set_u32(VmValue p0, VmValue p1, VmValue p2) => Vm.Intrinsic("array_set_u32", 0, p0, p1, p2);
        public static VmValue array_get_u32(VmValue p0, VmValue p1) => Vm.Intrinsic("array_get_u32", 1, p0, p1)[0];
        public static VmValue array_element_address(VmValue p0, VmValue p1) => Vm.Intrinsic("array_element_address", 1, p0, p1)[0];
        public static VmValue array_length(VmValue p0) => Vm.Intrinsic("array_length", 1, p0)[0];
        public static VmValue NewArray_type_00000000000000E2(VmValue p0) => Vm.NewArray(new VmType("type_00000000000000E2", 4, 0x00000045U, 0x00000000U), p0);
    }
}
"#;

fn holds(body: &str) {
    if let Err(why) = checked(&FRAME.replace("BODY", body)) {
        panic!("{why}\nin:\n{body}");
    }
}

pub(super) fn function(body: &str) -> cfg::Function {
    let text = FRAME.replace("BODY", body);
    let listing = Listing::open(&text).expect("the listing opens");
    let f = listing.functions().next().expect("a function");
    cfg::lower(f.expect("the function reads")).expect("the function lowers")
}

fn differ(was: &str, is: &str) -> bool {
    let (was, is) = (function(was), function(is));
    (0..SEEDS).any(|seed| same(&run(&was, seed), &run(&is, seed)).is_err())
}

#[test]
fn the_oracle_tells_two_orders_of_calls_apart() {
    assert!(differ(
        "v_000010_0 = Native.DEMO.GET(p0); Native.DEMO.USE(p1); return v_000010_0;",
        "Native.DEMO.USE(p1); v_000010_0 = Native.DEMO.GET(p0); return v_000010_0;",
    ));
    assert!(!differ(
        "v_000010_0 = Native.DEMO.GET(p0); return v_000010_0;",
        "return Native.DEMO.GET(p0);",
    ));
}

#[test]
fn the_oracle_sees_a_load_moved_past_a_call_and_past_a_store() {
    assert!(differ(
        "v_000010_0 = load_u64(p0, 0x10); Native.DEMO.USE(p1); return v_000010_0;",
        "Native.DEMO.USE(p1); v_000010_0 = load_u64(p0, 0x10); return v_000010_0;",
    ));
    assert!(differ(
        "v_000010_0 = load_u64(p0, 0x10); store_u64(p0, 0x10, 5UL); return v_000010_0;",
        "store_u64(p0, 0x10, 5UL); v_000010_0 = load_u64(p0, 0x10); return v_000010_0;",
    ));
}

#[test]
fn the_oracle_lets_a_callee_read_and_write_a_local_whose_address_it_was_given() {
    // The callee reads the cell: assigning it after the call is another program.
    assert!(differ(
        "local_3 = 7; Native.DEMO.USE(Vm.Address(locals, 3)); return 0;",
        "Native.DEMO.USE(Vm.Address(locals, 3)); local_3 = 7; return 0;",
    ));
    // The callee writes the cell, and the one after it: a read before the call is not a read after it.
    assert!(differ(
        "local_4 = 7; Native.DEMO.USE(Vm.Address(locals, 3)); return local_4;",
        "local_4 = 7; v_000010_0 = local_4; Native.DEMO.USE(Vm.Address(locals, 3)); return v_000010_0;",
    ));
    // The cell before it is out of the callee's reach.
    assert!(!differ(
        "local_2 = 7; Native.DEMO.USE(Vm.Address(locals, 3)); return local_2;",
        "local_2 = 7; v_000010_0 = local_2; Native.DEMO.USE(Vm.Address(locals, 3)); return v_000010_0;",
    ));
}

#[test]
fn the_oracle_tells_a_narrow_store_from_a_whole_one() {
    assert!(differ(
        "local_1 = p0; store_i32(Vm.Address(locals, 1), 0x0, 5); return local_1;",
        "local_1 = p0; local_1 = 5; return local_1;",
    ));
}

#[test]
fn the_passes_keep_what_these_functions_do() {
    // Temporaries, a join, a loop with a step, a switch, a value of two cells and an out buffer.
    for body in [
        "v_000010_0 = Native.DEMO.GET(p0); v_000018_1 = load_i32(p1, 0x10); Native.DEMO.USE2(v_000018_1, v_000010_0); return v_000010_0;",
        "if (((as_u32(p0) == 0))) { stack_000040_0 = Native.DEMO.GET(p1); } else { stack_000040_0 = 7; } local_2 = stack_000040_0; Native.DEMO.USE(local_2); return local_2;",
        "local_1 = 0; while (Truth(true)) { if (((as_i32(local_1) >= as_i32(p0)))) { break; } else { } Native.DEMO.USE(local_1); local_1++; } return local_1;",
        "switch (as_i32(((as_i32(p0) - 3)))) { case 0: Native.DEMO.USE(1); break; case 1: Native.DEMO.USE(2); break; case 2: return 5; default: break; } return p1;",
        "v_000028_3 = Native.DEMO.PAIR(); local_4 = v_000028_3[0]; local_5 = v_000028_3[1]; Native.DEMO.USE2(local_4, local_5); return local_5;",
        "v_000028_3 = zero_slots(2); Native.DEMO.USE(Vm.Address(v_000028_3, 0)); local_1 = v_000028_3[1]; Native.DEMO.USE(local_1); return v_000028_3[0];",
        "v_000028_3 = zero_slots(1); store_i32(Vm.Address(v_000028_3, 0), 0x0, p0); Native.DEMO.USE(v_000028_3[0]); return 0;",
        "local_3 = load_u64(p0, 0x8); store_i32(local_3, 0x10, ((as_i32(load_i32(local_3, 0x10)) + as_i32(1)))); Native.DEMO.USE(Vm.Address(locals, 3)); return local_3;",
    ] {
        holds(body);
    }
}

#[test]
fn a_value_of_a_billion_cells_is_not_made() {
    // The count is the listing's word: the oracle records that it did not run, and sizes nothing.
    let f = function("v_000028_3 = zero_slots(4000000000); return 0;");
    assert!(run(&f, 0).unsupported.is_some());
    let small = function("v_000028_3 = zero_slots(2); return 0;");
    assert!(run(&small, 0).unsupported.is_none());
}

#[test]
fn two_forms_that_differ_do_not_agree() {
    let was = function("v_000010_0 = Native.DEMO.GET(p0); Native.DEMO.USE(p1); return v_000010_0;");
    let is = function("Native.DEMO.USE(p1); v_000010_0 = Native.DEMO.GET(p0); return v_000010_0;");
    let none = Project::empty();
    let all = Agreed {
        skipped: false,
        whole: true,
    };
    assert_eq!(agree(&was, &was.clone(), Limits::DEFAULT, none), Ok(all));
    assert!(agree(&was, &is, Limits::DEFAULT, none).is_err());
}

#[test]
fn a_field_of_an_object_read_as_a_local_differs_where_the_field_outlives_the_call_or_the_step() {
    // A state machine's field the next step reads: the store to it is no local's assignment.
    assert!(differ(
        "store_u64(p0, 0x18, 5UL); return 0;",
        "local_3 = 5; return 0;",
    ));
    // A callee handed the object may write the field: a read after the call is no read before it.
    assert!(differ(
        "local_3 = load_u64(p0, 0x18); Native.DEMO.USE(p0); v_000010_0 = load_u64(p0, 0x18); return v_000010_0;",
        "local_3 = load_u64(p0, 0x18); Native.DEMO.USE(p0); return local_3;",
    ));
    // Within one step and with no call between, the field stored is the field read.
    assert!(!differ(
        "store_u64(p0, 0x18, 5UL); v_000010_0 = load_u64(p0, 0x18); return v_000010_0;",
        "store_u64(p0, 0x18, 5UL); return 5;",
    ));
}

#[test]
fn a_slot_split_by_live_range_differs_only_where_its_address_was_handed_out() {
    // Two values one slot holds in turn are two variables where nothing but the code reaches it.
    assert!(!differ(
        "local_1 = p0; Native.DEMO.USE(local_1); local_1 = 7; Native.DEMO.USE(p1); return local_1;",
        "local_1 = p0; Native.DEMO.USE(local_1); local_0 = 7; Native.DEMO.USE(p1); return local_0;",
    ));
    // A callee given the slot's address may reach it at a later call: the later value is the slot's.
    assert!(differ(
        "Native.DEMO.USE(Vm.Address(locals, 1)); local_1 = 7; Native.DEMO.USE(p1); return local_1;",
        "Native.DEMO.USE(Vm.Address(locals, 1)); local_0 = 7; Native.DEMO.USE(p1); return local_0;",
    ));
}

#[test]
fn an_array_the_function_made_is_its_own_until_it_goes_and_is_then_seen_with_its_elements() {
    let new = "v_000010_0 = Operations.NewArray_type_00000000000000E2(2);";
    let set =
        |index: u32, value: u32| format!("Operations.array_set_u32(v_000010_0, {index}, {value});");
    let (five, seven) = (set(0, 5), set(1, 7));
    let load = "v_000018_1 = load_u64(p1, 0x10);";
    // A write of an element changes no memory a load reads.
    assert!(!differ(
        &format!("{new} {five} {load} Native.DEMO.USE2(v_000010_0, v_000018_1); return 0;"),
        &format!("{load} {new} {five} Native.DEMO.USE2(v_000010_0, v_000018_1); return 0;"),
    ));
    // Two elements written in the other order are one array where it goes.
    assert!(!differ(
        &format!("{new} {five} {seven} Native.DEMO.USE(v_000010_0); return 0;"),
        &format!("{new} {seven} {five} Native.DEMO.USE(v_000010_0); return 0;"),
    ));
    // Another value written is another array.
    assert!(differ(
        &format!("{new} {five} Native.DEMO.USE(v_000010_0); return 0;"),
        &format!("{new} {} Native.DEMO.USE(v_000010_0); return 0;", set(0, 7)),
    ));
    // An element read before it is written reads what the array was made with.
    let get = "v_000018_1 = Operations.array_get_u32(v_000010_0, 0);";
    assert!(differ(
        &format!("{new} {five} {get} return v_000018_1;"),
        &format!("{new} {get} {five} return v_000018_1;"),
    ));
    // And so does a load through the element's address.
    let at = "local_1 = Operations.array_element_address(v_000010_0, 0);";
    let through = "v_000018_1 = load_i32(local_1, 0x0);";
    assert!(differ(
        &format!("{new} {at} {five} {through} return v_000018_1;"),
        &format!("{new} {at} {through} {five} return v_000018_1;"),
    ));
    // Once a callee may hold the array, a write of it is a call.
    assert!(differ(
        &format!("{new} Native.DEMO.USE(v_000010_0); {five} {load} return v_000018_1;"),
        &format!("{new} Native.DEMO.USE(v_000010_0); {load} {five} return v_000018_1;"),
    ));
    // Its length is the one it was made with, whatever runs between.
    let length = "v_000018_1 = Operations.array_length(v_000010_0);";
    assert!(!differ(
        &format!("{new} Native.DEMO.USE(p0); {length} return v_000018_1;"),
        &format!("{new} {length} Native.DEMO.USE(p0); return v_000018_1;"),
    ));
    holds(&format!(
        "{new} {} {} Native.DEMO.USE(v_000010_0); return 0;",
        "Operations.array_set_u32(v_000010_0, 0, p0);",
        "Operations.array_set_u32(v_000010_0, 1, p1);"
    ));
}

#[test]
fn an_array_a_callee_gave_keeps_its_length_past_a_call_and_a_loop_may_test_it_again() {
    let got = "v_000010_0 = Native.DEMO.GET(p0);";
    let length = "v_000018_1 = Operations.array_length(v_000010_0);";
    assert!(!differ(
        &format!("{got} {length} Native.DEMO.USE(p1); return v_000018_1;"),
        &format!("{got} Native.DEMO.USE(p1); {length} return v_000018_1;"),
    ));
    // Another array is another length.
    assert!(differ(
        &format!("{got} {length} v_000010_0 = Native.DEMO.GET(p1); return v_000018_1;"),
        &format!("{got} v_000010_0 = Native.DEMO.GET(p1); {length} return v_000018_1;"),
    ));
}

#[test]
fn a_search_that_leaves_at_its_top_past_the_length_and_calls_before_its_break_does_what_it_did() {
    let body = concat!(
        "v_000010_0 = Native.DEMO.GET(p0); v_000018_1 = 0; while (Truth(true)) { ",
        "if ((as_i32(v_000018_1) >= as_i32(Operations.array_length(v_000010_0)))) { return 0; } ",
        "if ((as_u32(Native.DEMO.GET(Operations.array_get_u32(v_000010_0, v_000018_1))) != 0)) { break; } ",
        "v_000018_1 = (as_i32(v_000018_1) + 1); } Native.DEMO.USE(v_000010_0); return 1;"
    );
    // The `gotos` pass writes the loop of the opposite test, and the length is tested again after it.
    holds(body);
}
