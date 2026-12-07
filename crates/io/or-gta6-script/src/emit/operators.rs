//! The operators C# asks of a struct and a delegate, which no function of the program defines.

use super::*;

/// Whether a struct holds one field of its own, of the 16 bytes of an engine handle, at its start.
fn wraps_a_handle(class: &Class) -> bool {
    let mut own = class.fields.iter().filter(|field| !field.is_static);
    matches!((own.next(), own.next()), (Some(field), None) if field.offset == 0 && field.bytes == 16)
}

/// Emits C# equality (`==`/`!=`) and conversion (`int`/`uint`/`Cell`/`CellsN`) operators on
/// `ClassKind::Struct` value types (`CS0019`/`CS0029`/`CS0030`) and delegate combine/remove
/// operators on `ClassKind::Delegate` classes (`CS0019`).
pub(super) fn emit_synthetic_operators(
    out: &mut String,
    class: &Class,
    name: &str,
    depth: usize,
    cx: &Context<'_>,
    body_start: usize,
    written: &mut bool,
) {
    let mut ops: Vec<String> = Vec::new();
    let mut indexed = false;
    match class.kind {
        ClassKind::Struct => {
            if matches!(
                name,
                "Vector3"
                    | "Handle"
                    | "Ped"
                    | "Vehicle"
                    | "Object"
                    | "Pickup"
                    | "PersChar"
                    | "PropSet"
                    | "Entity"
                    | "Cell"
            ) {
                return;
            }
            let existing = &out[body_start..];
            if !existing.contains("operator ==") && !existing.contains("operator !=") {
                ops.push(format!(
                    "public static bool operator ==({name} a, {name} b) => default;"
                ));
                ops.push(format!(
                    "public static bool operator !=({name} a, {name} b) => default;"
                ));
            }
            let byte_size = cx
                .project
                .types
                .get(&class.key)
                .map_or(0, |facts| facts.byte_size);
            let mut add_conv = |kind: &str, to: &str, from: &str| {
                let needle = format!("operator {to}({from} ");
                let needle_bare = format!("operator {to}({from})");
                if !existing.contains(&needle) && !existing.contains(&needle_bare) {
                    ops.push(format!(
                        "public static {kind} operator {to}({from} v) => default;"
                    ));
                }
            };
            if byte_size == 4 && !matches!(name, "Cell" | "int" | "uint") {
                for (kind, to, from) in [
                    ("implicit", name, "int"),
                    ("implicit", name, "uint"),
                    ("implicit", name, "Cell"),
                    ("implicit", "Cell", name),
                    ("explicit", "int", name),
                    ("explicit", "uint", name),
                ] {
                    add_conv(kind, to, from);
                }
            } else if byte_size > 4 {
                let cells = byte_size.div_ceil(8);
                if cells == 1 {
                    if name != "Cell" {
                        add_conv("implicit", name, "Cell");
                        add_conv("implicit", "Cell", name);
                    }
                } else if (2..=64).contains(&cells) {
                    let cells_ty = format!("Cells{cells}");
                    if name != cells_ty {
                        add_conv("implicit", name, &cells_ty);
                        add_conv("implicit", &cells_ty, name);
                        // A cell of the value is reached by index, `x[1]`, as one of `CellsN` is:
                        // C# turns no value into another to index it.
                        // ⚠ Not beside an indexer of the struct's own: an index both take by a
                        // conversion of its own would make `x[1]` ambiguous (`CS0121`).
                        if !existing.contains(" this[") {
                            indexed = true;
                        }
                    }
                    // ⚠ A struct of one handle's cells is made of a handle, which C# converts to it
                    // in one step only: a handle to `Cells2` and on is two conversions of its own.
                    if wraps_a_handle(class) {
                        for handle in std::iter::once("Handle").chain(WIDE_HANDLES.iter().copied())
                        {
                            add_conv("implicit", name, handle);
                        }
                    }
                }
            }
        }
        ClassKind::Delegate => {
            let existing = &out[body_start..];
            for op in ['+', '-'] {
                let needle = format!("operator {op}(");
                if !existing.contains(&needle) {
                    ops.push(format!(
                        "public static {name} operator {op}({name} a, object b) => default;"
                    ));
                }
            }
        }
        _ => {}
    }
    if ops.is_empty() && !indexed {
        return;
    }
    if std::mem::replace(written, true) {
        out.push('\n');
    }
    for line in ops {
        indent(out, depth);
        out.push_str(&print::laid(&line, depth));
        out.push('\n');
    }
    // ⚠ An indexer's accessors stand on lines of their own: a member of one line ends with `;`
    // wherever the file's text is read by its lines.
    if indexed {
        for (deeper, line) in [
            (0, "public Cell this[Cell i]"),
            (0, "{"),
            (1, "get => throw null;"),
            (1, "set => throw null;"),
            (0, "}"),
        ] {
            indent(out, depth + deeper);
            out.push_str(line);
            out.push('\n');
        }
    }
}
