//! The globals and statics a program's code names, declared as static fields of the kinds the project holds of them.

use super::*;

/// What the comment over the globals and statics a file declares says of them.
const GLOBALS: &str = "the globals and statics of this program that its code names, each of \
                       the kind the program states of it or every access of it in the project \
                       agrees on, and Cell where neither says one";

/// The globals and statics of the program its own code names, under a blank line and a comment, each declared `depth` levels in as a static field of the kind the project holds of it; nothing where none is named or `kinds` is off.
pub(super) fn globals(
    unit: &Unit,
    cx: &Context<'_>,
    depth: usize,
    word: &str,
    is_static: bool,
) -> String {
    if !(cx.options.on(Pass::Kinds) && print::true_csharp(&cx.options)) {
        return String::new();
    }
    let own = |var: &Var| match *var {
        Var::Global {
            program,
            offset,
            statics,
        } if program == unit.program => Some((statics, offset)),
        _ => None,
    };
    let mut named: BTreeSet<(bool, u32)> = BTreeSet::new();
    // ⚠ What a callee does through an address no access of the project shows: a global whose
    // address the code hands on is declared only by what the program states of it.
    let mut addressed: BTreeSet<(bool, u32)> = BTreeSet::new();
    for body in bodies(unit) {
        tree::each_simple(body, &mut |s| {
            named.extend(s.targets().iter().filter_map(own))
        });
        tree::each_expr(body, &mut |top| {
            top.walk(&mut |e| match e {
                Expr::Var(var) => named.extend(own(var)),
                Expr::AddrOf { var, .. } => {
                    named.extend(own(var));
                    addressed.extend(own(var));
                }
                _ => {}
            });
        });
    }
    // ⚠ Another program names a global of this one by the same name: one only others name is
    // declared here too, or their code names no member.
    if let Some(info) = cx.project.programs.get(&unit.program) {
        if is_static
            && cx
                .project
                .outside
                .shared_cells
                .binary_search(&unit.program)
                .is_ok()
        {
            named.extend(info.global_cells.iter().map(|cell| (false, cell.offset)));
        }
    }
    if named.is_empty() {
        return String::new();
    }
    // One line a type, in the order its first variable stands.
    let mut lines: Vec<(String, Vec<String>)> = Vec::new();
    for (statics, offset) in named {
        let seen = !addressed.contains(&(statics, offset));
        let ty = global_type(unit.program, offset, statics, seen, cx);
        let space = if statics { "Static" } else { "Global" };
        let name = format!("{space}_{offset:X}");
        match lines.iter_mut().find(|(held, _)| *held == ty) {
            Some((_, names)) => names.push(name),
            None => lines.push((ty, vec![name])),
        }
    }
    let mut out = String::from("\n");
    out.push_str(&print::comment(GLOBALS, depth));
    let static_word = if is_static { "static " } else { "" };
    for (ty, names) in lines {
        indent(&mut out, depth);
        out.push_str(&print::laid(
            &format!("{word}{static_word}{ty} {};", names.join(", ")),
            depth,
        ));
        out.push('\n');
    }
    out
}

/// The type a global or a static of `program` is declared with: the kind the program states of it, else, where `seen`, the one every access agrees on where that kind is as wide as the accesses, else `Cell`.
fn global_type(program: u32, offset: u32, statics: bool, seen: bool, cx: &Context<'_>) -> String {
    let info = cx.project.programs.get(&program);
    let stated = info.and_then(|info| match statics {
        true => info.statics.get(&offset),
        false => info.globals.get(&offset),
    });
    if let Some(kind) = stated {
        return print::kind_text(kind, cx.names, true);
    }
    let cell = cx.project.cell(program, offset, statics).filter(|_| seen);
    let Some(cell) = cell else {
        return "Cell".to_owned();
    };
    match held(cell) {
        Some(kind) => print::kind_text(kind, cx.names, true),
        None if cell.kind == Kind::Unknown && cell.bytes > 8 && cell.bytes.is_multiple_of(8) => {
            format!("Cells{}", cell.bytes / 8)
        }
        None => "Cell".to_owned(),
    }
}

/// The kind a global is declared of where every access of it the project sees agrees: what the accesses' cell holds, where its width fits that kind.
pub(crate) fn held(cell: &FieldFacts) -> Option<&Kind> {
    let kind = &cell.kind;
    let fits = match cell.bytes {
        1 => matches!(kind, Kind::Bool | Kind::I8 | Kind::U8),
        2 => matches!(kind, Kind::I16 | Kind::U16),
        4 => matches!(kind, Kind::I32 | Kind::U32 | Kind::F32 | Kind::Hash),
        8 => matches!(
            kind,
            Kind::Unknown
                | Kind::I64
                | Kind::U64
                | Kind::F64
                | Kind::Pointer
                | Kind::Object(_)
                | Kind::String
                | Kind::Array(_)
        ),
        _ => false,
    };
    fits.then_some(kind)
}
