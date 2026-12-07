//! The operators written on structs and delegates.

use super::*;

#[test]
fn four_byte_non_enum_structs_emit_conversion_operators_and_reparse() {
    use crate::reparse::{agrees_file, agrees_members, unfiled};

    let hash_key = TypeKey(0xAA10);
    let wide_key = TypeKey(0xAA20);
    let enum_key = TypeKey(0xAA30);

    let mut hash_struct = class(hash_key.0, ClassKind::Struct);
    hash_struct.fields = vec![field(0, 4, Kind::U32, false)];
    let getter = function(
        0x40,
        1,
        Returns::Cell,
        vec![tree::Stmt::Return(Some(Expr::sugar(
            ExprSugar::Field { owner: hash_key },
            load(Scalar::U32, 0),
        )))],
    );
    hash_struct.methods = vec![member(Role::Getter, false, getter.clone())];

    let mut wide_struct = class(wide_key.0, ClassKind::Struct);
    wide_struct.fields = vec![field(0, 12, Kind::Unknown, false)];

    let mut enum_with_field = class(enum_key.0, ClassKind::Enum);
    enum_with_field.fields = vec![field(0, 4, Kind::I32, false)];

    let free_fn = function(0x10, 1, Returns::Void, vec![tree::Stmt::Return(None)]);
    let unit = Unit {
        program: PROGRAM,
        imports: Vec::new(),
        classes: vec![hash_struct, wide_struct, enum_with_field],
        functions: vec![Method::free(free_fn.clone())],
        front: None,
    };

    let mut project = Project::default();
    project.types.insert(
        hash_key,
        TypeFacts {
            byte_size: 4,
            flags: 0x04,
            ..TypeFacts::default()
        },
    );
    project.types.insert(
        wide_key,
        TypeFacts {
            byte_size: 12,
            flags: 0x04,
            ..TypeFacts::default()
        },
    );
    project.types.insert(
        enum_key,
        TypeFacts {
            byte_size: 4,
            flags: 0x08,
            constants: vec![0, 1],
            ..TypeFacts::default()
        },
    );

    let mut names = Names::default();
    names.types.insert(hash_key.0, "HashString".to_owned());
    names.types.insert(wide_key.0, "WideStruct".to_owned());
    names.types.insert(enum_key.0, "FourByteEnum".to_owned());
    names
        .functions
        .insert(FunctionKey::new(PROGRAM, 0x40), "get_Value".to_owned());

    let options = Options::default();
    let text = file(&unit, &names, &project, options).text;
    for expected in [
        "    public static bool operator ==(HashString a, HashString b) => default;",
        "    public static bool operator !=(HashString a, HashString b) => default;",
        "    public static implicit operator HashString(int v) => default;",
        "    public static implicit operator HashString(uint v) => default;",
        "    public static implicit operator HashString(Cell v) => default;",
        "    public static implicit operator Cell(HashString v) => default;",
        "    public static explicit operator int(HashString v) => default;",
        "    public static explicit operator uint(HashString v) => default;",
        "    public static bool operator ==(WideStruct a, WideStruct b) => default;",
        "    public static bool operator !=(WideStruct a, WideStruct b) => default;",
        "    public static implicit operator WideStruct(Cells2 v) => default;",
        "    public static implicit operator Cells2(WideStruct v) => default;",
    ] {
        assert!(
            text.lines().any(|l| l == expected),
            "missing `{expected}` in:\n{text}"
        );
    }
    assert!(!text.contains("operator WideStruct(int"), "{text}");
    // A value of more cells than one is indexed by cell, as `CellsN` is; one of a cell is not.
    let indexer = "    public Cell this[Cell i]\n    {\n        get => throw null;\n        \
                   set => throw null;\n    }\n";
    assert_eq!(text.matches(indexer).count(), 1, "{text}");
    let wide = &text[text.find("struct WideStruct").expect("WideStruct")..];
    let end = wide.find("\n}\n").map_or(wide.len(), |at| at + 1);
    assert!(wide[..end].contains(indexer), "{text}");
    assert!(!text.contains("operator WideStruct(Cell "), "{text}");
    assert!(!text.contains("operator FourByteEnum("), "{text}");
    assert!(!text.contains("operator ==(FourByteEnum"), "{text}");

    // Baseline (non-sharp) mode omits synthetic operators.
    let old = file(&unit, &names, &project, Options::baseline()).text;
    assert!(!old.contains("operator HashString("), "{old}");

    // Reparse round-trip cleanly ignores synthetic operators on structs.
    let parsed = unfiled(&text).expect("unfiled must parse file with 4-byte struct operators");
    assert_eq!(parsed.program, "program_1234ABCD");
    let file_read =
        agrees_file(&text, &names, &[&free_fn], options, &project).expect("agrees_file must read");
    assert!(file_read.iter().all(Result::is_ok), "{file_read:?}\n{text}");
    let members_read = agrees_members(&text, &[(&getter, None)], &names, options, &project);
    assert!(
        members_read.iter().all(Result::is_ok),
        "{members_read:?}\n{text}"
    );
}

#[test]
fn delegate_classes_emit_combine_and_remove_operators_and_reparse() {
    use crate::reparse::{agrees_file, unfiled};

    let del_key = TypeKey(0xBB10);
    let mut del = class(del_key.0, ClassKind::Delegate);
    del.methods = vec![member(
        Role::Method,
        false,
        function(0x40, 2, Returns::Void, vec![tree::Stmt::Return(None)]),
    )];
    let free_fn = function(0x10, 1, Returns::Void, vec![tree::Stmt::Return(None)]);
    let unit = Unit {
        program: PROGRAM,
        imports: Vec::new(),
        classes: vec![del],
        functions: vec![Method::free(free_fn.clone())],
        front: None,
    };

    let mut names = Names::default();
    names.types.insert(del_key.0, "OnMissionEvent".to_owned());
    let project = Project::default();
    let options = Options::default();
    let text = file(&unit, &names, &project, options).text;

    for expected in [
        "    public static OnMissionEvent operator +(OnMissionEvent a, object b) => default;",
        "    public static OnMissionEvent operator -(OnMissionEvent a, object b) => default;",
    ] {
        assert!(
            text.lines().any(|l| l == expected),
            "missing `{expected}` in:\n{text}"
        );
    }

    let old = file(&unit, &names, &project, Options::baseline()).text;
    assert!(!old.contains("operator +("), "{old}");

    let parsed = unfiled(&text).expect("unfiled must parse file with delegate operators");
    assert_eq!(parsed.program, "program_1234ABCD");
    let file_read =
        agrees_file(&text, &names, &[&free_fn], options, &project).expect("agrees_file must read");
    assert!(file_read.iter().all(Result::is_ok), "{file_read:?}\n{text}");
}

#[test]
fn multibyte_structs_emit_equality_and_cells_conversions_and_reparse() {
    use crate::print::prelude::{prelude, Used};
    use crate::reparse::{agrees_file, unfiled};

    let s8_key = TypeKey(0xDA08);
    let s16_key = TypeKey(0xDA10);
    let s240_key = TypeKey(0xDAF0);

    let mut s8 = class(s8_key.0, ClassKind::Struct);
    s8.fields = vec![field(0, 8, Kind::U64, false)];

    let mut s16 = class(s16_key.0, ClassKind::Struct);
    s16.fields = vec![field(0, 16, Kind::Unknown, false)];

    let mut s240 = class(s240_key.0, ClassKind::Struct);
    s240.fields = vec![field(0, 8, Kind::Unknown, false)];

    let free_fn = function(0x10, 1, Returns::Void, vec![tree::Stmt::Return(None)]);
    let unit = Unit {
        program: PROGRAM,
        imports: Vec::new(),
        classes: vec![s8, s16, s240],
        functions: vec![Method::free(free_fn.clone())],
        front: None,
    };

    let mut project = Project::default();
    for (key, byte_size) in [(s8_key, 8), (s16_key, 16), (s240_key, 240)] {
        project.types.insert(
            key,
            TypeFacts {
                byte_size,
                flags: 0x04,
                ..TypeFacts::default()
            },
        );
    }

    let mut names = Names::default();
    names.types.insert(s8_key.0, "Struct8".to_owned());
    names.types.insert(s16_key.0, "Struct16".to_owned());
    names.types.insert(s240_key.0, "Struct240".to_owned());

    let options = Options::default();
    let text = file(&unit, &names, &project, options).text;

    for expected in [
        // 8-byte struct (`cells == 1`): equality + Cell conversions.
        "    public static bool operator ==(Struct8 a, Struct8 b) => default;",
        "    public static bool operator !=(Struct8 a, Struct8 b) => default;",
        "    public static implicit operator Struct8(Cell v) => default;",
        "    public static implicit operator Cell(Struct8 v) => default;",
        // 16-byte struct (`cells == 2`): equality + Cells2 conversions.
        "    public static bool operator ==(Struct16 a, Struct16 b) => default;",
        "    public static bool operator !=(Struct16 a, Struct16 b) => default;",
        "    public static implicit operator Struct16(Cells2 v) => default;",
        "    public static implicit operator Cells2(Struct16 v) => default;",
        // A struct of one handle's 16 bytes is made of a handle in one conversion.
        "    public static implicit operator Struct16(Handle v) => default;",
        "    public static implicit operator Struct16(Ped v) => default;",
        "    public static implicit operator Struct16(Vehicle v) => default;",
        // 240-byte struct (`cells == 30`): equality + Cells30 conversions.
        "    public static bool operator ==(Struct240 a, Struct240 b) => default;",
        "    public static bool operator !=(Struct240 a, Struct240 b) => default;",
        "    public static implicit operator Struct240(Cells30 v) => default;",
        "    public static implicit operator Cells30(Struct240 v) => default;",
    ] {
        assert!(
            text.lines().any(|l| l == expected),
            "missing `{expected}` in:\n{text}"
        );
    }
    assert!(!text.contains("operator Struct8(int"), "{text}");
    assert!(!text.contains("operator Struct16(Cell "), "{text}");
    assert!(!text.contains("operator Struct240(Ped "), "{text}");

    // Prelude scanner picks up `Cells2` and `Cells30` automatically from emitted source.
    let mut used = Used::default();
    used.read(&text);
    let generated_prelude = prelude(&names, &used);
    assert!(
        generated_prelude.contains("public struct Cells2\n"),
        "{generated_prelude}"
    );
    assert!(
        generated_prelude.contains("public struct Cells30\n"),
        "{generated_prelude}"
    );

    // Reparse round-trip cleanly ignores all synthetic `=> default;` operators.
    let parsed = unfiled(&text).expect("unfiled must parse file with multi-byte struct operators");
    assert_eq!(parsed.program, "program_1234ABCD");
    let file_read =
        agrees_file(&text, &names, &[&free_fn], options, &project).expect("agrees_file must read");
    assert!(file_read.iter().all(Result::is_ok), "{file_read:?}\n{text}");
}
