use super::*;
use or_io::gta5::script::natives::{NativeDb, NativeName, NativeParam};

fn param(ty: &str, name: &str) -> NativeParam {
    NativeParam {
        ty: ty.to_owned(),
        name: name.to_owned(),
    }
}

fn native(
    namespace: Option<&str>,
    name: &str,
    params: Vec<NativeParam>,
    returns: Option<&str>,
) -> NativeName {
    NativeName {
        namespace: namespace.map(str::to_owned),
        name: name.to_owned(),
        params,
        returns: returns.map(str::to_owned),
    }
}

#[test]
fn the_prelude_declares_the_words_the_helpers_and_each_native_as_its_list_states_it() {
    let stated = native(
        Some("DEMO"),
        "IS_THING_DONE",
        vec![param("Ped", "ped"), param("int", "flags")],
        Some("BOOL"),
    );
    let pointed = native(
        Some("DEMO"),
        "GET_TWO",
        vec![param("int*", "a"), param("float*", "b")],
        Some("void"),
    );
    let hashed = native(
        Some("DEMO"),
        "MAKE",
        vec![param("Hash", "model")],
        Some("Vehicle"),
    );
    let bare = native(None, "LOOSE_ONE", Vec::new(), None);
    // A list's names that are no C# names: led by a digit, or holding a sign.
    let numbered = native(
        Some("DEMO"),
        "IN_AREA",
        vec![param("int", "1"), param("int", "a-b"), param("int", "c")],
        Some("void"),
    );
    let names = Names {
        natives: Some(NativeDb::from_names(
            "a test's",
            [
                (0xA1, stated),
                (0xA2, pointed),
                (0xA3, hashed),
                (0xA4, bare),
                (0xA5, numbered),
            ],
        )),
        ..Names::default()
    };
    let mut used = Used::default();
    used.read("Cells3 x = default; Bytes4 y; bytes_equal_12(&a, &b); replication_barrier_461(1, 2, f(3, 4)); _0x00000000000000BB(1);");
    let mut more = Used::default();
    more.read("Cells2 z; cast_mode_2<T>(v); replication_barrier_461(1);");
    used.add(&more);
    let text = prelude(&names, &used);
    for line in [
        "global using static ScriptHelpers;",
        "public unsafe struct Cell",
        "public struct Cells3",
        "public struct Cells2",
        "public struct Bytes4",
        "    public static implicit operator Entity(Ped v) => default;",
        "    public static bool bytes_equal_12(void* a, void* b) => default;",
        // A value of several cells is boxed from each of them.
        "    public static Cell box<T>(params object[] cells) => default;",
        "    public static T cast_mode_2<T>(object value) => default;",
        // The most arguments a call hands it, its own: the inner call's are not.
        "    public static void replication_barrier_461(int a0, int a1, int a2) { }",
        "public static unsafe class DEMO",
        "    public static bool IS_THING_DONE(Ped ped, int flags) => default;",
        // A stated pointer is declared both ways: `ref x` and `&x`.
        "    public static void GET_TWO(ref int a, ref float b) { }",
        "    public static void GET_TWO(int* a, ref float b) { }",
        "    public static void GET_TWO(ref int a, float* b) { }",
        "    public static void GET_TWO(int* a, float* b) { }",
        // A hash is the number it is: the helper `Hash("x")` holds the name.
        "    public static Vehicle MAKE(uint model) => default;",
        "    public static void IN_AREA(int p0, int p1, int c) { }",
        "public static unsafe class Natives",
        "    public static Cell LOOSE_ONE(params object[] args) => default;",
        "    public static Cell _0x00000000000000BB(params object[] args) => default;",
    ] {
        assert!(
            text.lines().any(|l| l == line),
            "no line `{line}` in:\n{text}"
        );
    }
    // Nothing a source does not name: no `Cells7`.
    assert!(!text.contains("Cells7"), "{text}");
}

#[test]
fn a_type_a_source_declares_is_left_to_it_but_the_vector_a_native_takes() {
    let names = Names::default();
    let mut used = Used::default();
    used.read("unsafe struct Vector3 : IEquatable\n{\n    float X;\n}\nstruct Handle\n{\n}\n");
    let text = prelude(&names, &used);
    assert!(text.contains("public struct Vector3"), "{text}");
    assert!(!text.contains("public struct Handle"), "{text}");
    assert!(prelude(&names, &Used::default()).contains("public struct Handle"));
}

#[test]
fn mixed_operators_enumerators_pointers_and_tuples_bind_cleanly() {
    let many_refs = native(
        Some("DEMO"),
        "GET_FOUR",
        vec![
            param("int*", "a"),
            param("int*", "b"),
            param("float*", "c"),
            param("float*", "d"),
        ],
        Some("void"),
    );
    let two_refs = native(
        Some("DEMO"),
        "GET_TWO",
        vec![param("int*", "a"), param("float*", "b")],
        Some("void"),
    );
    let plain = native(
        Some("DEMO"),
        "IS_THING_DONE",
        vec![param("Ped", "ped"), param("int", "flags")],
        Some("BOOL"),
    );
    let names = Names {
        natives: Some(NativeDb::from_names(
            "a test's",
            [(0xB1, many_refs), (0xB2, two_refs), (0xB3, plain)],
        )),
        ..Names::default()
    };
    let mut used = Used::default();
    used.read(
        "Cells1 c1; Cells3 c3; Cells8 c8; Cells9 c9; Bytes4 b4; cast_mode_5<T>(v); replication_barrier_99(1);",
    );
    let text = prelude(&names, &used);
    for line in [
        // Mixed operators on Cell and BytesN, shifts, and pointer equality without object ambiguity.
        "    public static Cell operator +(Cell a, int b) => default;",
        "    public static Cell operator +(float a, Cell b) => default;",
        "    public static Cell operator &(Cell a, int b) => default;",
        "    public static bool operator ==(Cell a, bool b) => default;",
        "    public static Cell operator <<(Cell a, uint b) => default;",
        "    public static Cell operator <<(Cell a, Cell b) => default;",
        "    public static bool operator ==(Cell a, void* b) => default;",
        "    public static bool operator !=(void* a, Cell b) => default;",
        "    public static Cell operator +(Bytes4 a, Cell b) => default;",
        "    public static bool operator ==(Cell a, Bytes4 b) => default;",
        "    public static bool operator ==(Ped a, Entity b) => default;",
        "    public static bool operator !=(Entity a, Ped b) => default;",
        // Enumerators for foreach on Cell and object.
        "public struct AnyEnumerator",
        "    public object Current => default;",
        "    public bool MoveNext() => default;",
        "    public AnyEnumerator GetEnumerator() => default;",
        "    public static AnyEnumerator GetEnumerator(this object self) => default;",
        // Pointer helpers: addr<T> returns Cell so it boxes to object AND converts to void*; stack/byte_offset return Cell*.
        "    public static Cell addr<T>(ref T v) => default;",
        // ⚠ A pointer is no type argument: the address of a `void*` takes its own overload.
        "    public static Cell addr(ref void* v) => default;",
        "    public static Cell* stack_alloc_zeroed(int count, int align) => default;",
        "    public static Cell* stack_address(int offset) => default;",
        "    public static Cell* stack_value_address(params Cell[] cells) => default;",
        "    public static Cell* byte_offset(Cell at, Cell by) => default;",
        "    public static Cell* byte_offset(object at, Cell by) => default;",
        // Helpers: Cell return for Hash, Cell numeric params, Cell/object overloads, and missing helpers.
        "    public static Cell Hash(string text) => default;",
        "    public static float i32_to_f32(Cell v) => default;",
        "    public static float sqrtf(Cell v) => default;",
        "    public static ulong as_u64(Cell v) => default;",
        "    public static double double_bits(Cell v) => default;",
        "    public static long f64_to_i64(Cell v) => default;",
        "    public static double u32_to_f64(Cell v) => default;",
        "    public static long f32_to_i64(Cell v) => default;",
        "    public static float u64_to_f32(Cell v) => default;",
        "    public static double i64_to_f64(Cell v) => default;",
        "    public static double u64_to_f64(Cell v) => default;",
        "    public static Cell BuiltinFunction(int ty, int method) => default;",
        "    public static Cell VirtualFunction(object receiver, object type, int slot) => default;",
        "    public static Cell VirtualFunction(object receiver, int slot) => default;",
        "    public static void store_bytes(Cell at, int offset, int count, Cell value) { }",
        "    public static void store_f32_slots(object at, int offset, Cell value) { }",
        "    public static Cell extract_bytes(Cell value, int offset, int count) => default;",
        "    public static void initialize_from_constant(Cell array, int constant) { }",
        "    public static object weak_reference(Cell target) => default;",
        "    public static Cell box<T>(Cell cell) => default;",
        "    public static T cast_mode_5<T>(Cell value) => default;",
        "    public static void replication_barrier_99(params object[] args) { }",
        // Vector3 operators and tuple conversions.
        "    public static implicit operator Vector3(Cell v) => default;",
        "    public static implicit operator Vector3((Cell, Cell, Cell) v) => default;",
        "    public static implicit operator Vector3((float, float, float) v) => default;",
        "    public static Vector3 operator +(Vector3 a, Vector3 b) => default;",
        "    public static Vector3 operator *(Vector3 a, float b) => default;",
        "    public static Vector3 operator *(Vector3 a, Cell b) => default;",
        "    public static Vector3 operator -(Vector3 a) => default;",
        "    public static implicit operator Handle((Cell, Cell) v) => default;",
        "    public static implicit operator Ped((Cell, Cell) v) => default;",
        "    public static implicit operator Cells2((Cell, Cell) v) => default;",
        "    public static implicit operator Cells3((Cell, Cell, Cell) v) => default;",
        "    public static implicit operator Cells8((Cell, Cell, Cell, Cell, Cell, Cell, Cell, Cell) v) => default;",
        // Native pointer overloads, which take an unproved pointee as a `Cell`, and the params object[] fallback.
        "    public static bool IS_THING_DONE(params object[] args) => default;",
        "    public static void GET_TWO(Cell a, ref float b) { }",
        "    public static void GET_TWO(ref int a, Cell b) { }",
        "    public static void GET_TWO(Cell a, Cell b) { }",
        "    public static void GET_TWO(params object[] args) { }",
        "    public static void GET_FOUR(Cell a, Cell b, Cell c, Cell d) { }",
        "    public static void GET_FOUR(params object[] args) { }",
    ] {
        assert!(
            text.lines().any(|l| l == line),
            "no line `{line}` in:\n{text}"
        );
    }
    // No bitwise operators on floats or bool (which triggers CS0217 on &&/||), no Cell == object ambiguity, and no tuple on Cells1/Cells9.
    assert!(!text.contains("operator &(Cell a, float b)"), "{text}");
    assert!(!text.contains("operator |(Cell a, double b)"), "{text}");
    assert!(!text.contains("operator &(Cell a, bool b)"), "{text}");
    assert!(!text.contains("operator |(bool a, Cell b)"), "{text}");
    assert!(!text.contains("operator ^(Cell a, bool b)"), "{text}");
    assert!(!text.contains("operator ==(Cell a, object b)"), "{text}");
    assert!(!text.contains("operator Cells1((Cell)"), "{text}");
    assert!(!text.contains("operator Cells9(("), "{text}");
}

fn struct_body<'a>(prelude_text: &'a str, name: &str) -> &'a str {
    let header = format!("public struct {name}\n{{\n");
    let start = prelude_text
        .find(&header)
        .unwrap_or_else(|| panic!("no `{header}` in prelude"));
    let rest = &prelude_text[start + header.len()..];
    let end = rest.find("\n}\n").unwrap_or(rest.len());
    &rest[..end]
}

fn split_top_level_params(params: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    for (idx, b) in params.bytes().enumerate() {
        match b {
            b'(' => depth += 1,
            b')' => depth = depth.saturating_sub(1),
            b',' if depth == 0 => {
                out.push(params[start..idx].trim());
                start = idx + 1;
            }
            _ => {}
        }
    }
    out.push(params[start..].trim());
    out
}

#[test]
fn wide_struct_equality_operators_never_make_default_comparison_ambiguous() {
    let text = prelude(&Names::default(), &Used::default());
    // Every struct's equality operators must keep itself on the right-hand side (`(Other, T)`),
    // never `(T, Other)`, so `x == default` always selects `(T, T)` unambiguously in C#.
    for ty in [
        "Ped", "Vehicle", "Object", "Entity", "Handle", "Cells2", "Vector3",
    ] {
        let body = struct_body(&text, ty);
        for line in body.lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed
                .strip_prefix("public static bool operator ==(")
                .or_else(|| trimmed.strip_prefix("public static bool operator !=("))
            {
                let params = rest.split(") =>").next().unwrap_or_default();
                let parts = split_top_level_params(params);
                assert_eq!(parts.len(), 2, "unexpected operator line in {ty}: {line}");
                let rhs_ty = parts[1].split_whitespace().next().unwrap_or_default();
                assert_eq!(
                    rhs_ty, ty,
                    "`{ty}` must not declare `{trimmed}` with another type on the RHS (breaks `{ty} == default`)"
                );
            }
        }
    }
    // Cross-type comparisons still have exact matches on the RHS type, including `Cell` and `(Cell, Cell)`.
    assert!(struct_body(&text, "Entity").contains("operator ==(Ped a, Entity b)"));
    assert!(struct_body(&text, "Ped").contains("operator ==(Entity a, Ped b)"));
    assert!(struct_body(&text, "Handle").contains("operator ==(Ped a, Handle b)"));
    assert!(struct_body(&text, "Ped").contains("operator ==(Handle a, Ped b)"));
    assert!(struct_body(&text, "Cells2").contains("operator ==(Ped a, Cells2 b)"));
    assert!(struct_body(&text, "Ped").contains("operator ==(Cells2 a, Ped b)"));
    assert!(struct_body(&text, "Cells2").contains("operator ==(Vector3 a, Cells2 b)"));
    assert!(struct_body(&text, "Vector3").contains("operator ==(Cells2 a, Vector3 b)"));
    for ty in ["Ped", "Vehicle", "Entity", "Handle", "Cells2"] {
        let body = struct_body(&text, ty);
        assert!(
            body.contains(&format!("operator ==((Cell, Cell) a, {ty} b)")),
            "missing tuple == on {ty}:\n{body}"
        );
        assert!(
            body.contains(&format!("operator !=((Cell, Cell) a, {ty} b)")),
            "missing tuple != on {ty}:\n{body}"
        );
        assert!(
            body.contains(&format!("operator ==(Cell a, {ty} b)")),
            "missing Cell == on {ty}:\n{body}"
        );
        assert!(
            body.contains(&format!("operator !=(Cell a, {ty} b)")),
            "missing Cell != on {ty}:\n{body}"
        );
    }
    assert!(struct_body(&text, "Vector3").contains("operator ==(Cell a, Vector3 b)"));
    assert!(struct_body(&text, "Vector3").contains("operator !=(Cell a, Vector3 b)"));
}

#[test]
fn script_helpers_avoid_void_pointer_vs_object_ambiguity_for_cell() {
    let mut used = Used::default();
    used.read("cast_mode_3<int>(x);");
    let text = prelude(&Names::default(), &used);
    // No helper that accepts `object` should also have a `void*` overload at the same slot.
    for forbidden in [
        "zero_bytes(void*",
        "store_bytes(void*",
        "store_bytes(object at, int offset, int count, void*",
        "load_bytes(void*",
        "extract_bytes(void*",
        "store_f32_slots(void*",
        "store_f32_slots(object at, int offset, void*",
        "initialize_from_constant(void*",
        "byte_offset(void*",
        "byte_offset_cell(void*",
        "weak_reference(void*",
        "make_delegate(void*",
        "box<T>(void*",
        "box_at<T>(void*",
        "VirtualFunction(void*",
        "cast_mode_3<T>(void*",
    ] {
        assert!(
            !text.contains(forbidden),
            "unexpected `{forbidden}` in:\n{text}"
        );
    }
    assert!(text.contains("public static Cell addr<T>(ref T v) => default;"));
}

#[test]
fn handle_ref_natives_and_hashed_native_calls_emit_typed_and_call_site_overloads() {
    let delete_ped = native(
        Some("PED"),
        "DELETE_PED",
        vec![param("Ped*", "ped")],
        Some("void"),
    );
    let hashed_known = native(
        Some("MISC"),
        "KNOWN_HASHED",
        vec![param("int*", "outVal")],
        Some("BOOL"),
    );
    let names = Names {
        natives: Some(NativeDb::from_names(
            "a test's",
            [
                (0x1111_2222_3333_4444, delete_ped),
                (0x0F47_A25C_1177_B3F4, hashed_known),
            ],
        )),
        ..Names::default()
    };
    let mut used = Used::default();
    used.read(
        "_0x0F47A25C1177B3F4(ref local_0); \
         _0xABCDEF0123456789(local_1, &local_2); \
         _0xABCDEF0123456789(addr(ref Global_0), local_3); \
         _0x9999888877776666(ref local_4, (Cells2*)p);",
    );
    let text = prelude(&names, &used);
    for line in [
        // Specific handle subtype `ref Ped` (not downgraded to `ref Handle`) plus handle-family and generic `ref`.
        "    public static void DELETE_PED(ref Ped ped) { }",
        "    public static void DELETE_PED(Ped* ped) { }",
        "    public static void DELETE_PED(Cell ped) { }",
        "    public static void DELETE_PED(ref Handle ped) { }",
        "    public static void DELETE_PED(ref Entity ped) { }",
        "    public static void DELETE_PED(ref Cells2 ped) { }",
        "    public static void DELETE_PED<TRef0>(ref TRef0 ped) { }",
        // Hashed native whose hash exists in `natives-typed.json` gets full typed + ref overloads.
        "    public static bool _0x0F47A25C1177B3F4(ref int outVal) => default;",
        "    public static bool _0x0F47A25C1177B3F4(int* outVal) => default;",
        "    public static bool _0x0F47A25C1177B3F4(Cell outVal) => default;",
        "    public static bool _0x0F47A25C1177B3F4<TRef0>(ref TRef0 outVal) => default;",
        // Hashed native with NO DB signature gets call-site pointer overloads AND their bitwise-OR join `(Cell, Cell)`.
        "    public static Cell _0xABCDEF0123456789(object a0, Cell a1) => default;",
        "    public static Cell _0xABCDEF0123456789(Cell a0, object a1) => default;",
        "    public static Cell _0xABCDEF0123456789(Cell a0, Cell a1) => default;",
        "    public static Cell _0xABCDEF0123456789(params object[] args) => default;",
        // Hashed native with `ref` + pointer cast gets generic `ref` + `Cell` overload.
        "    public static Cell _0x9999888877776666<TRef0>(ref TRef0 a0, Cell a1) => default;",
    ] {
        assert!(
            text.lines().any(|l| l == line),
            "no line `{line}` in:\n{text}"
        );
    }
    // ⚠ `DELETE_PED(addr(ref x))` hands a `Cell`, which converts to `void*` and to `object` alike:
    // a `void*` form beside the `params object[]` fallback makes the call ambiguous (`CS0121`).
    assert!(!text.contains("DELETE_PED(void* ped)"), "{text}");
}

#[test]
fn named_native_calls_emit_matching_pointer_and_ref_overloads_without_db_collisions() {
    let untyped_item = native(
        Some("ITEMDATABASE"),
        "ITEMDATABASE_FILLOUT_ITEM_INFO",
        Vec::new(),
        Some("BOOL"),
    );
    let untyped_transform = native(Some("SCRIPT"), "_TAG_GET_TRANSFORM", Vec::new(), None);
    let void_ptr_native = native(
        Some("PED"),
        "GET_PED_NEARBY_VEHICLES",
        vec![param("Ped", "ped"), param("Any*", "sizeAndVehs")],
        Some("int"),
    );
    let arity_drift = native(
        Some("TASK"),
        "TASK_LOOK_AT_ENTITY",
        vec![
            param("Ped", "ped"),
            param("Entity", "lookAtTarget"),
            param("int", "duration"),
        ],
        Some("void"),
    );
    let four_refs = native(
        Some("DEMO"),
        "GET_FOUR",
        vec![
            param("int*", "a"),
            param("int*", "b"),
            param("float*", "c"),
            param("float*", "d"),
        ],
        Some("void"),
    );
    let non_ptr_typed = native(
        Some("DEMO"),
        "NON_PTR",
        vec![param("int", "flags"), param("float", "amount")],
        Some("void"),
    );
    let cell_covered = native(
        Some("GRAPHICS"),
        "REMOVE_VEG_MODIFIER_SPHERE",
        vec![param("Any", "vegModifierHandle"), param("int", "p1")],
        Some("void"),
    );
    let names = Names {
        natives: Some(NativeDb::from_names(
            "a test's",
            [
                (0x1, untyped_item),
                (0x2, untyped_transform),
                (0x3, void_ptr_native),
                (0x4, arity_drift),
                (0x5, four_refs),
                (0x6, non_ptr_typed),
                (0x7, cell_covered),
            ],
        )),
        ..Names::default()
    };
    let mut used = Used::default();
    used.read(
        "ITEMDATABASE.ITEMDATABASE_FILLOUT_ITEM_INFO(local_41, &local_42, 0);\n\
         ITEMDATABASE.ITEMDATABASE_FILLOUT_ITEM_INFO(local_56, ref local_57, 0);\n\
         SCRIPT._TAG_GET_TRANSFORM(0x04170027,\n\
             HUD.HAS_ADDITIONAL_TEXT_LOADED(1), &local_46, &local_48);\n\
         SCRIPT._TAG_GET_TRANSFORM(0x2D569F04, 1, &local_4, ref local_6);\n\
         PED.GET_PED_NEARBY_VEHICLES(ped, ref local_10);\n\
         TASK.TASK_LOOK_AT_ENTITY(ped, &local_0, local_43, 41);\n\
         GRAPHICS.REMOVE_VEG_MODIFIER_SPHERE(&local_1.f_14, 1);\n",
    );
    let mut more = Used::default();
    more.read(
        "DEMO.GET_FOUR(&a, ref b, &c, ref d);\n\
         DEMO.NON_PTR(1, &local_5);\n",
    );
    used.add(&more);
    let text = prelude(&names, &used);
    for line in [
        // Untyped DB natives (`params: None`) get matching ptr/ref overloads + `params object[]`.
        "    public static bool ITEMDATABASE_FILLOUT_ITEM_INFO(object a0, Cell a1, object a2) => default;",
        "    public static bool ITEMDATABASE_FILLOUT_ITEM_INFO<TRef0>(object a0, ref TRef0 a1, object a2) => default;",
        "    public static bool ITEMDATABASE_FILLOUT_ITEM_INFO(params object[] args) => default;",
        "    public static Cell _TAG_GET_TRANSFORM(object a0, object a1, Cell a2, Cell a3) => default;",
        "    public static Cell _TAG_GET_TRANSFORM<TRef0>(object a0, object a1, Cell a2, ref TRef0 a3) => default;",
        // Mismatched `ref` at a `void*` DB param emits a disjoint generic `ref` overload.
        "    public static int GET_PED_NEARBY_VEHICLES(Ped ped, void* sizeAndVehs) => default;",
        "    public static int GET_PED_NEARBY_VEHICLES<TRef0>(object a0, ref TRef0 a1) => default;",
        // Different arity from DB `params` emits a disjoint arity overload.
        "    public static void TASK_LOOK_AT_ENTITY(Ped ped, Entity lookAtTarget, int duration) { }",
        "    public static void TASK_LOOK_AT_ENTITY(object a0, Cell a1, object a2, object a3) { }",
        // DB native with `>3` `ref` params gets the observed mixed ptr/ref generic overload.
        "    public static void GET_FOUR<TRef0, TRef1>(Cell a0, ref TRef0 a1, Cell a2, ref TRef1 a3) { }",
        // Same-arity pointer at a non-pointer DB param preserves DB types at non-ptr slots to avoid CS0121.
        "    public static void NON_PTR(int flags, float amount) { }",
        "    public static void NON_PTR(int flags, Cell amount) { }",
    ] {
        assert!(
            text.lines().any(|l| l == line),
            "no line `{line}` in:\n{text}"
        );
    }
    // Already-covered `Cell` DB param does not emit a redundant `(Cell, object)` overload.
    assert!(
        !text.contains("REMOVE_VEG_MODIFIER_SPHERE(Cell a0, object a1)"),
        "{text}"
    );
    // Same-arity extra pointer does not downgrade non-pointer DB params to `object`.
    assert!(!text.contains("NON_PTR(object a0, Cell a1)"), "{text}");
}

#[test]
fn cell_is_an_enumerator_and_any_enumerator_yields_object() {
    let text = prelude(&Names::default(), &Used::default());
    let any_enum = struct_body(&text, "AnyEnumerator");
    assert!(
        any_enum.contains("public object Current => default;"),
        "{any_enum}"
    );
    assert!(
        any_enum.contains("public bool MoveNext() => default;"),
        "{any_enum}"
    );

    let cell_header = "public unsafe struct Cell\n{\n";
    let start = text.find(cell_header).expect("Cell struct");
    let rest = &text[start + cell_header.len()..];
    let cell_body = &rest[..rest.find("\n}\n").unwrap_or(rest.len())];
    assert!(
        cell_body.contains("public AnyEnumerator GetEnumerator() => default;"),
        "{cell_body}"
    );
    assert!(
        cell_body.contains("public bool MoveNext() => default;"),
        "{cell_body}"
    );
    assert!(
        cell_body.contains("public object Current => default;"),
        "{cell_body}"
    );
}

#[test]
fn a_cell_is_indexed_and_its_indexer_accessors_are_called_by_name() {
    let text = prelude(&Names::default(), &Used::default());
    let cell_header = "public unsafe struct Cell\n{\n";
    let start = text.find(cell_header).expect("Cell struct");
    let rest = &text[start + cell_header.len()..];
    let cell_body = &rest[..rest.find("\n}\n").unwrap_or(rest.len())];
    // `x.get_Item(i)` binds only where the indexer's own accessors go by another name.
    let renamed = "[System.Runtime.CompilerServices.IndexerName(\"At\")]\n    \
                   public Cell this[Cell i] { get => default; set { } }";
    assert!(cell_body.contains(renamed), "{cell_body}");
    for member in [
        "public Cell get_Item(Cell i) => default;",
        "public void set_Item(Cell i, Cell v) { }",
        "public void set_Item(Cell i, object v) { }",
    ] {
        assert!(cell_body.contains(member), "{member}\n{cell_body}");
    }
}

#[test]
fn vector3_omits_source_declared_xyz_fields_and_supports_indexing() {
    // Without any source-declared `struct Vector3`, prelude declares all three fields and assigns them.
    let plain = prelude(&Names::default(), &Used::default());
    let plain_vec = struct_body(&plain, "Vector3");
    assert!(plain_vec.contains("public float X, Y, Z;"), "{plain_vec}");
    assert!(
        plain_vec.contains("public Vector3(float x, float y, float z) { X = x; Y = y; Z = z; }"),
        "{plain_vec}"
    );
    assert!(
        plain_vec.contains("public Cell this[Cell i] { get => default; set { } }"),
        "{plain_vec}"
    );

    // When a source declares `struct Vector3` with X, Y, Z (even via `Used::add`), prelude omits them.
    let mut used = Used::default();
    let mut other = Used::default();
    other.read(
        "unsafe struct Vector3 : IEquatable\n\
         {\n\
             internal float X; // offset 0\n\
             internal float Y;\n\
             internal float Z;\n\
             internal float Length(float X) => X;\n\
         }\n",
    );
    used.add(&other);
    let merged = prelude(&Names::default(), &used);
    let merged_vec = struct_body(&merged, "Vector3");
    assert!(!merged_vec.contains("public float "), "{merged_vec}");
    assert!(
        merged_vec.contains("public Vector3(float x, float y, float z) { this = default; }"),
        "{merged_vec}"
    );
    assert!(
        merged_vec.contains("public Cell this[Cell i] { get => default; set { } }"),
        "{merged_vec}"
    );

    // Partial declaration (only `X` declared in source) keeps only `Y, Z` in prelude.
    let mut partial = Used::default();
    partial.read(
        "unsafe struct Vector3\n\
         {\n\
             float X;\n\
             struct Inner\n\
             {\n\
                 float Y;\n\
             }\n\
             void Set(float Z) { }\n\
         }\n",
    );
    let partial_text = prelude(&Names::default(), &partial);
    let partial_vec = struct_body(&partial_text, "Vector3");
    assert!(partial_vec.contains("public float Y, Z;"), "{partial_vec}");
    assert!(!partial_vec.contains("public float X"), "{partial_vec}");
}

#[test]
fn system_rage_compare_exchange_and_split_packed_vector_overloads_are_declared() {
    let text = prelude(&Names::default(), &Used::default());
    for line in [
        "namespace System",
        "    public static unsafe class Rage",
        "        public static Cell CompareExchange(Cell location, Cell value, Cell comparand) => default;",
        "        public static Cell CompareExchange(Cell location, object value, object comparand) => default;",
        "        public static Cell CompareExchange(object location, object value, object comparand) => default;",
        "        public static Cell CompareExchange<T>(ref T location, Cell value, Cell comparand) => default;",
        "        public static Cell CompareExchange<T>(ref T location, object value, object comparand) => default;",
        "        public static Cell CompareExchange(params object[] args) => default;",
        // ⚠ The runtime's own wait of an `await`, which C# has no member of.
        "        public static Cell AwaitInternal(params object[] args) => default;",
        "    public static Vector3 packed_vector_subtract(Vector3 a, Vector3 b) => default;",
        "    public static Vector3 packed_vector_subtract(object a, object b, object c) => default;",
        "    public static Vector3 packed_vector_subtract(object a, object b, object c, object d) => default;",
        "    public static Vector3 packed_vector_add(object a, object b, object c) => default;",
        "    public static Vector3 packed_vector_add(object a, object b, object c, object d) => default;",
        "    public static Vector3 packed_vector_scale(object by, object v0, object v1) => default;",
        "    public static Vector3 packed_vector_normalize3(object v0, object v1) => default;",
        "    public static Vector3 packed_vector_normalize4(object v0, object v1) => default;",
        "    public static Vector3 packed_vector_lerp(object a, object b, object c, object d) => default;",
        "    public static Vector3 packed_vector_lerp(object a, object b, object c, object d, object e) => default;",
        "    public static Vector3 packed_vector_lerp(object a, object b, object c, object d, object e, object f) => default;",
        "    public static float packed_vector_dot3(object a, object b, object c) => default;",
        "    public static float packed_vector_dot4(object a, object b, object c, object d) => default;",
    ] {
        assert!(
            text.lines().any(|l| l == line),
            "no line `{line}` in:\n{text}"
        );
    }
    assert!(
        !text.contains("CompareExchange(void*"),
        "CompareExchange must not mix void* and object overloads:\n{text}"
    );
}

#[test]
fn handle_cells2_entity_handle_conversions_and_script_delegate_are_declared() {
    let text = prelude(&Names::default(), &Used::default());

    // Handle <-> Cells2 implicit conversions and symmetric equality operators (on RHS type).
    let handle_body = struct_body(&text, "Handle");
    assert!(
        handle_body.contains("public static implicit operator Handle(Cells2 v) => default;"),
        "{handle_body}"
    );
    assert!(
        handle_body.contains("public static implicit operator Cells2(Handle v) => default;"),
        "{handle_body}"
    );
    assert!(
        handle_body.contains("public static bool operator ==(Cells2 a, Handle b) => default;"),
        "{handle_body}"
    );
    assert!(
        struct_body(&text, "Cells2")
            .contains("public static bool operator ==(Handle a, Cells2 b) => default;"),
        "{text}"
    );

    // Entity -> specific WIDE_HANDLES implicit conversions (and never Entity -> Entity).
    for handle in ["Ped", "Vehicle", "Object", "Pickup", "PersChar", "PropSet"] {
        let body = struct_body(&text, handle);
        let expected_from =
            format!("public static implicit operator {handle}(Entity v) => default;");
        let expected_to = format!("public static implicit operator Entity({handle} v) => default;");
        assert!(
            body.contains(&expected_from),
            "missing `{expected_from}` in {handle}:\n{body}"
        );
        assert!(
            body.contains(&expected_to),
            "missing `{expected_to}` in {handle}:\n{body}"
        );
    }
    let entity_body = struct_body(&text, "Entity");
    assert!(
        !entity_body.contains("implicit operator Entity(Entity v)"),
        "Entity must not convert to itself:\n{entity_body}"
    );

    // When a source declares `Entity`, handle structs omit Entity conversions.
    let mut own_entity = Used::default();
    own_entity.read("struct Entity { }\n");
    let own_entity_text = prelude(&Names::default(), &own_entity);
    assert!(
        !struct_body(&own_entity_text, "Ped").contains("implicit operator Ped(Entity v)"),
        "{own_entity_text}"
    );

    // ScriptDelegate is unconditionally declared as an invocable delegate returning Cell.
    assert!(
        text.lines()
            .any(|l| l == "public delegate Cell ScriptDelegate(params object[] args);"),
        "missing ScriptDelegate declaration in:\n{text}"
    );
}

#[test]
fn cell_tuple_equality_dictionary_entry_make_delegate_and_byte_offset_cell_are_declared() {
    let mut used = Used::default();
    used.read("Cells2 c2; Cells3 c3;");
    let text = prelude(&Names::default(), &used);
    let default_text = prelude(&Names::default(), &Used::default());

    // 1. Cell tuple == / != operators in both operand orders.
    let cell_header = "public unsafe struct Cell\n{\n";
    let start = text.find(cell_header).expect("Cell struct");
    let rest = &text[start + cell_header.len()..];
    let cell_body = &rest[..rest.find("\n}\n").unwrap_or(rest.len())];
    for line in [
        "    public static bool operator ==((Cell, Cell) a, Cell b) => default;",
        "    public static bool operator !=((Cell, Cell) a, Cell b) => default;",
        "    public static bool operator ==(Cell a, (Cell, Cell) b) => default;",
        "    public static bool operator !=(Cell a, (Cell, Cell) b) => default;",
    ] {
        assert!(
            cell_body.lines().any(|l| l == line),
            "no line `{line}` in Cell:\n{cell_body}"
        );
    }

    // 2. Cells2 <-> System.Collections.DictionaryEntry conversions (both explicit and fallback Cells2, never Cells3).
    for cells2_body in [
        struct_body(&text, "Cells2"),
        struct_body(&default_text, "Cells2"),
    ] {
        for line in [
            "    public static implicit operator Cells2(System.Collections.DictionaryEntry v) => default;",
            "    public static implicit operator System.Collections.DictionaryEntry(Cells2 v) => default;",
        ] {
            assert!(
                cells2_body.lines().any(|l| l == line),
                "no line `{line}` in Cells2:\n{cells2_body}"
            );
        }
    }
    assert!(
        !struct_body(&text, "Cells3").contains("DictionaryEntry"),
        "Cells3 must not declare DictionaryEntry conversions"
    );

    // 3. make_delegate safe 2x2 (object|Cell, object|Cell) overloads and 4. byte_offset_cell safe overloads.
    for line in [
        "    public static ScriptDelegate make_delegate(object target, object fn) => default;",
        "    public static ScriptDelegate make_delegate(object target, Cell fn) => default;",
        "    public static ScriptDelegate make_delegate(Cell target, object fn) => default;",
        "    public static ScriptDelegate make_delegate(Cell target, Cell fn) => default;",
        "    public static Cell byte_offset_cell(Cell a, int o) => default;",
        "    public static Cell byte_offset_cell(object a, int o) => default;",
    ] {
        assert!(
            text.lines().any(|l| l == line),
            "no line `{line}` in:\n{text}"
        );
    }
    assert!(
        !text.contains("Cell* byte_offset_cell"),
        "byte_offset_cell must return Cell, not Cell*"
    );
}

#[test]
fn a_cell_turns_into_a_type_an_array_or_a_delegate_and_cells_are_made_of_numbers_guids_and_bytes4()
{
    let mut used = Used::default();
    used.read("Cells2 c2; Cells3 c3; Bytes4 b4;");
    let text = prelude(&Names::default(), &used);
    let cell_header = "public unsafe struct Cell\n{\n";
    let start = text.find(cell_header).expect("Cell struct");
    let rest = &text[start + cell_header.len()..];
    let cell = &rest[..rest.find("\n}\n").unwrap_or(rest.len())];
    let has = |body: &str, line: &str| body.lines().any(|l| l.trim() == line);

    // A cell is turned into the classes a call asks for, which compares it with a `typeof` by `Type`'s own `==`.
    for to in ["System.Type", "System.Array", "System.Delegate"] {
        let line = format!("public static implicit operator {to}(Cell v) => default;");
        assert!(has(cell, &line), "no `{line}` in Cell:\n{cell}");
    }
    // ⚠ No class is turned into a cell, and no `==` of a cell takes a class: `x = null` reaches a
    // cell by `void*` alone.
    let from_class = cell
        .lines()
        .any(|l| l.contains("operator Cell(System.") || l.contains("System.Type b)"));
    assert!(!from_class, "{cell}");

    for ty in ["Cells2", "Cells3"] {
        let body = struct_body(&text, ty);
        for from in ["int", "uint", "float", "Bytes4"] {
            let line = format!("public static implicit operator {ty}({from} v) => default;");
            assert!(has(body, &line), "no `{line}` in {ty}:\n{body}");
        }
        let line = format!("public static implicit operator Bytes4({ty} v) => default;");
        assert!(has(body, &line), "no `{line}` in {ty}:\n{body}");
    }
    let two = struct_body(&text, "Cells2");
    for line in [
        "public static implicit operator Cells2(System.Guid v) => default;",
        "public static implicit operator System.Guid(Cells2 v) => default;",
        "public static implicit operator (System.Enum, System.Enum)(Cells2 v) => default;",
    ] {
        assert!(has(two, line), "no `{line}` in Cells2:\n{two}");
    }
    assert!(!struct_body(&text, "Cells3").contains("System.Guid"));

    // A delegate value is written `del(...)`: a lambda or a method group of any shape is one.
    assert!(
        text.contains("    public static ScriptDelegate del(System.Delegate d) => default;\n"),
        "{text}"
    );

    // A prelude with no `Bytes4` names none.
    let bare = prelude(&Names::default(), &Used::default());
    assert!(!bare.contains("public struct Bytes4\n"), "{bare}");
    assert!(!struct_body(&bare, "Cells2").contains("Bytes4"));
}

#[test]
fn a_cell_is_compared_with_null_default_and_a_narrow_integer_by_one_operator_each() {
    let text = prelude(&Names::default(), &Used::default());
    let at = text
        .find("public unsafe struct Cell\n{\n")
        .expect("the cell");
    let cell = &text[at..at + text[at..].find("\n}\n").expect("its end")];
    for op in ["==", "!="] {
        assert!(cell.contains(&format!("operator {op}(Cell a, CellNull b)")));
        assert!(cell.contains(&format!("operator {op}(CellNull a, Cell b)")));
    }
    // ⚠ The class is turned into every type a cell is compared with and made of none: C# then
    // takes its operator for `null` and `default` over the others.
    let at = text
        .find("public sealed unsafe class CellNull")
        .expect("the class");
    let class = &text[at..at + text[at..].find("\n}\n").expect("its end")];
    for to in [
        "Cell",
        "void*",
        "(Cell, Cell)",
        "int",
        "ulong",
        "bool",
        "double",
        "byte",
    ] {
        let line = format!("public static implicit operator {to}(CellNull v) => default;");
        assert!(class.contains(&line), "{to}: {class}");
    }
    assert!(!class.contains("operator CellNull("), "{class}");
    for narrow in ["byte", "sbyte", "short", "ushort", "char"] {
        for op in ["==", "!=", "<", ">="] {
            assert!(cell.contains(&format!("operator {op}(Cell a, {narrow} b)")));
            assert!(cell.contains(&format!("operator {op}({narrow} a, Cell b)")));
        }
        assert!(!cell.contains(&format!("operator +(Cell a, {narrow} b)")));
    }
}

#[test]
fn the_runtime_types_the_sources_name_and_c_sharp_has_none_of_are_declared_once() {
    let mut names = Names::default();
    names.types.insert(
        0x8000_004A,
        "System.Collections.Generic.Dictionary_2".to_owned(),
    );
    let mut used = Used::default();
    used.read(
        "class type_00AA : object, type_80000056, type_80000055\n{\n    void f()\n    {\n        \
         Dictionary_2.FindEntry(f_8, &local_0, 3);\n        \
         int n = (int)Dictionary_2.FindEntry(f_8, p1, 3);\n        Dictionary_2.Clear(f_8);\n        \
         Global_8.Start(1);\n        Task t = null;\n    }\n}\n",
    );
    let mut more = Used::default();
    more.read("interface type_80000055\n{\n}\nclass type_800000561 : type_8000368F113CF4C6 { }\n");
    used.add(&more);
    let text = prelude(&names, &used);
    assert!(
        text.contains("\nglobal using System.Threading.Tasks;\n"),
        "{text}"
    );
    // An interface a source declares is left to it; a type named by a hash is no runtime index.
    assert!(
        text.contains("public interface type_80000056\n{\n}\n"),
        "{text}"
    );
    assert!(!text.contains("interface type_80000055"), "{text}");
    assert!(!text.contains("interface type_8000368F"), "{text}");
    assert!(!text.contains("type_800000561"), "{text}");
    let class = "namespace System.Collections.Generic\n{\n    public static unsafe class Dictionary_2\n    {\n";
    let at = text.find(class).expect("the class of the runtime type");
    let body = &text[at..at + text[at..].find("\n    }\n}\n").expect("its end")];
    assert!(
        body.contains(
            "        public static Cell FindEntry(object a0, Cell a1, object a2) => default;"
        ),
        "{body}"
    );
    assert!(
        body.contains("        public static Cell FindEntry(params object[] args) => default;"),
        "{body}"
    );
    assert!(
        body.contains("        public static Cell Clear(params object[] args) => default;"),
        "{body}"
    );
    // A name no list gives a type is no type of the runtime.
    assert!(!text.contains("class Global_8"), "{text}");
    assert!(!prelude(&Names::default(), &used).contains("class Dictionary_2"));
    assert!(declares("Ped") && declares("Cells12") && declares("CellNull"));
    assert!(!declares("AnimScene") && !declares("EVENT_ENTITY_DAMAGED") && !declares("Cells"));
}

#[test]
fn a_slot_called_as_a_member_of_a_partial_interface_is_a_static_stub_of_its_part() {
    let mut used = Used::default();
    used.read(
        "partial interface type_00000000000000AA\n{\n}\n\nunsafe partial interface AnimScene\n{\n    \
         Cell Method_22(params object[] args) => throw null;\n}\n\n\
         interface type_00000000000000BB\n{\n}\n",
    );
    let mut calls = Used::default();
    calls.read(
        "static class a\n{\n    void f()\n    {\n        \
         if (type_00000000000000AA.Method_4(p0.f_8, 1) != 0 && AnimScene.Method_22(p0) != 0)\n        {\n            \
         AnimScene.Method_8(local_2, del(func_000010));\n            type_00000000000000BB.Method_1(p0);\n            \
         animScene.Method_9();\n            x.AnimScene.Method_10(p0);\n            Global_8.Method_3(1);\n        \
         }\n    }\n}\n",
    );
    used.add(&calls);
    let text = prelude(&Names::default(), &used);
    let part = |ty: &str| {
        let head = format!("\npartial interface {ty}\n{{\n");
        let at = text.find(&head).map(|at| at + head.len());
        at.map(|at| &text[at..at + text[at..].find("}\n").unwrap_or(0)])
    };
    let stubs = |slot: &str| {
        format!(
            "    public static Cell {slot}(Cell self, params object[] args) => default;\n    \
             public static Cell {slot}(object self, params object[] args) => default;\n"
        )
    };
    // ⚠ One called on an object where the source declares none, or C# would take the static one.
    let on_object =
        |slot: &str| format!("    public Cell {slot}(params object[] args) => default;\n");
    let held = format!("{}{}", on_object("Method_4"), stubs("Method_4"));
    assert_eq!(part("type_00000000000000AA"), Some(held.as_str()));
    let scene = format!(
        "{}{}{}",
        stubs("Method_22"),
        on_object("Method_8"),
        stubs("Method_8")
    );
    assert_eq!(part("AnimScene"), Some(scene.as_str()));
    // Not an interface declared whole, a call on an object, one of a nested name, nor a global's.
    for absent in [
        "type_00000000000000BB\n",
        "Method_9",
        "Method_10",
        "Global_8",
        "Method_3",
    ] {
        assert!(!text.contains(&format!("interface {absent}")), "{text}");
        assert!(!text.contains(&format!("Cell {absent}(")), "{text}");
    }
}

#[test]
fn a_native_of_no_stated_result_returns_the_array_every_variable_of_its_result_is_declared() {
    let listed = native(Some("ENTITY"), "_GET_TAGGED", Vec::new(), None);
    let counted = native(Some("ENTITY"), "_GET_COUNT", Vec::new(), Some("int"));
    let names = Names {
        natives: Some(NativeDb::from_names(
            "a test's",
            [
                (0x1111_2222_3333_4444, listed),
                (0x5555_6666_7777_8888, counted),
            ],
        )),
        ..Names::default()
    };
    let mut used = Used::default();
    used.read(
        "Cells2[] local_0 = ENTITY._GET_TAGGED(ped, 1,\n    0);\n\
         object local_1 = ENTITY._GET_TAGGED(ped, (int)p0, 0);\n\
         if (ENTITY._GET_TAGGED(ped) != null) {}\n\
         local_2 = ENTITY._GET_TAGGED(ped);\n\
         Cells2[] local_3 = ENTITY._GET_COUNT(ped);\n\
         Cells3[] local_4 = _0x0000000000000001(p0);\n\
         Cells3[] local_5 = _0x0000000000000002(p0);\n\
         Cell local_6 = _0x0000000000000002(p1);\n\
         Cells3[] local_7 = _0x0000000000000003(p0);\n\
         if (_0x0000000000000003(p1) != 0L) {}\n\
         Cells3[] local_8 = _0x0000000000000004(p0);\n\
         Cells2[] local_9 = _0x0000000000000004(p1);\n\
         Cells3[] local_10 = _0x0000000000000005(p0);\n\
         int local_11 = (int)_0x0000000000000005(p1);\n\
         Cells3[] local_12 = _0x0000000000000006(p0);\n\
         return _0x0000000000000006(p1);\n",
    );
    let text = prelude(&names, &used);
    for line in [
        "    public static Cells2[] _GET_TAGGED(params object[] args) => default;",
        "    public static Cells3[] _0x0000000000000001(params object[] args) => default;",
        // The list's type of the result stands.
        "    public static int _GET_COUNT(params object[] args) => default;",
        // ⚠ A variable declared `Cell` takes no array, nor does a number or a second array.
        "    public static Cell _0x0000000000000002(params object[] args) => default;",
        "    public static Cell _0x0000000000000003(params object[] args) => default;",
        "    public static Cell _0x0000000000000004(params object[] args) => default;",
        "    public static Cell _0x0000000000000005(params object[] args) => default;",
        // Nor does a function's result the line does not type.
        "    public static Cell _0x0000000000000006(params object[] args) => default;",
    ] {
        assert!(
            text.lines().any(|l| l == line),
            "no line `{line}` in:\n{text}"
        );
    }
}
