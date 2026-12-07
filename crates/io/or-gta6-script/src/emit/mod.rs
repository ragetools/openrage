//! Output: a program's unit written as one file, by the level asked.
//!
//! One file a program, named by the program's hash and never by a list, so that two runs with
//! different lists write the same names. The text depends on the unit, the names, the project
//! and the options alone: functions and members stand by offset, classes by the lowest offset of
//! their code, fields by offset, so two runs write the same bytes.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use super::class::{Class, ClassKind, Field, Method, Role, Unit};
use super::ir::{Callee, Expr, Kind, Returns, TypeKey, Var};
use super::names::natives::WIDE_HANDLES;
use super::passes::classes;
use super::print::{self, Lambdas, ListingWriter, Read};
use super::project::{types, FieldFacts};
use super::tree;
use super::{Context, File, Level, Pass, Stats};

mod access;
use access::Access;

mod declarations;
mod declared_globals;
mod member_sigs;
mod operators;
mod overrides;
mod runtime_interfaces;
mod stubs;
mod unsafety;
mod written;
use declarations::{declared_names, field_line, kind_shown, member_access, modified, opened};
use declared_globals::globals;
pub(crate) use declared_globals::held;
use member_sigs::{
    disambiguate_member_sig, emitted_sig, fallback_explicit_interface, matching_open,
    param_type_key, rename_emitted_member, split_top_level, strip_override, ties_a_seen,
    trailing_member_name, MemberSig,
};
use operators::emit_synthetic_operators;
use overrides::{
    normalize_type, parse_override_info, strip_override_from_member, valid_override,
    MemberDispatch, MemberKey, OverrideSig,
};
use runtime_interfaces::{emit_interface_stubs, listed_by_a_base, runtime_interface_stubs};
use stubs::{
    emit_bare_constructor, emit_stubs, instance_conversion, interface_slot_stubs,
    lacks_bare_constructor, memberless, unfilled_slot_stubs, CONSTRUCTOR_RANK, INSTANCE,
    INTERFACE_SLOTS, UNFILLED_SLOTS,
};
use unsafety::{join_laid, pointed_types, unsafe_where_pointed};
use written::written_source;

/// Writes one program: a lifted listing at `Lifted`, else its free functions and then its classes as source.
pub fn unit(unit: &Unit, cx: &Context<'_>, stats: &Stats) -> Vec<File> {
    let text = match cx.options.level {
        Level::Lifted => lifted(unit),
        Level::Structured | Level::Source => source(unit, cx, stats),
    };
    let name = format!("program_{:08X}.cs", unit.program);
    vec![File { name, text }]
}

/// Every function of the unit in the order of their offsets, in a listing's own syntax.
fn lifted(unit: &Unit) -> String {
    let mut all: Vec<&tree::Function> = unit.functions.iter().map(|m| &m.function).collect();
    let mut open: Vec<&Class> = unit.classes.iter().collect();
    while let Some(class) = open.pop() {
        all.extend(class.methods.iter().map(|m| &m.function));
        open.extend(&class.nested);
    }
    all.sort_by_key(|f| f.head.at);
    let mut writer = ListingWriter::new(unit.program, &unit.imports);
    for f in all {
        writer.function(f);
    }
    writer.finish()
}

/// The header, the functions no type owns, then the classes, with one blank line between two of them.
// ⚠ In true C# the globals and the functions no type owns are the static members of a class
// named as other programs name the program, and the runtime's types go by their short names.
fn source(unit: &Unit, cx: &Context<'_>, stats: &Stats) -> String {
    let (text, wrapped, memberless) = written_source(unit, cx, stats);
    if !print::true_csharp(&cx.options) {
        return text;
    }
    let (header, body) = text.split_at(print::header_len(&text));
    let (body, mut usings) = match cx.options.on(Pass::FileClass) {
        true => {
            let mut declared: BTreeSet<String> = declared_names(unit, cx).into_values().collect();
            declared.extend(memberless);
            // ⚠ Inside the class `a.Random` of a program, `Random` is that class, as it is in `a`.
            declared.extend(program_path(unit.program, cx).split('.').map(str::to_owned));
            print::shortened(body, cx.names, &declared)
        }
        false => (body.to_owned(), Vec::new()),
    };
    let body = match cx.options.on(Pass::HeadLay) {
        true => print::heads_relaid(&body),
        false => body,
    };
    let body = match cx.options.on(Pass::Modifiers) {
        true => unsafe_where_pointed(&body, &pointed_types(unit, cx, &declared_names(unit, cx))),
        false => body,
    };
    // The classes call the program's own functions by their names alone.
    if wrapped && !unit.classes.is_empty() {
        usings.push(format!("static {}", program_path(unit.program, cx)));
    }
    if usings.is_empty() {
        return format!("{header}{body}");
    }
    let lines: String = usings
        .iter()
        .map(|using| format!("using {using};\n"))
        .collect();
    format!("{header}\n{lines}{body}")
}

/// The name other programs call the functions of `program` by: the user's for it, else its hash.
fn program_path(program: u32, cx: &Context<'_>) -> String {
    match cx.names.program(u64::from(program)) {
        Some(name) => name.to_owned(),
        None => format!("program_{program:08X}"),
    }
}

/// Summary of one emitted non-hidden class in the current unit, for `override` verification.
struct EmittedClassInfo {
    kind: ClassKind,
    base: Option<TypeKey>,
    /// Exact `virtual` instance signatures emitted by this class.
    virtual_sigs: BTreeSet<OverrideSig>,
    /// Non-virtual, non-override instance member keys that hide inherited virtuals of the same signature.
    hiding_sigs: BTreeSet<MemberKey>,
}

struct ParsedOverrideInfo {
    is_static: bool,
    already_qualified: bool,
    dispatch: MemberDispatch,
    sig: OverrideSig,
}

/// Every body of a unit: its functions' and those of every class, nested ones too.
fn bodies(unit: &Unit) -> Vec<&[tree::Stmt]> {
    let mut bodies: Vec<&[tree::Stmt]> = Vec::new();
    bodies.extend(unit.functions.iter().map(|m| m.function.body.as_slice()));
    let mut open: Vec<&Class> = unit.classes.iter().collect();
    while let Some(class) = open.pop() {
        bodies.extend(class.methods.iter().map(|m| m.function.body.as_slice()));
        open.extend(&class.nested);
    }
    bodies
}

/// The lambdas of a unit whose bodies are written where they are bound and left out of their closure class, by offset.
pub(crate) fn in_place<'u>(unit: &'u Unit, cx: &Context<'_>) -> Lambdas<'u> {
    print::in_place_of(unit, cx)
}

/// Classes in the order they are written: by the lowest offset of their code, then by key; one with no code after those that have some.
fn ordered(classes: &[Class]) -> Vec<&Class> {
    let mut all: Vec<(Option<u32>, &Class)> = classes.iter().map(|c| (lowest(c), c)).collect();
    all.sort_by_key(|(at, class)| (at.is_none(), *at, class.key));
    all.into_iter().map(|(_, class)| class).collect()
}

/// The lowest offset a method of `class`, or of a class nested in it, starts at.
fn lowest(class: &Class) -> Option<u32> {
    let mut found: Option<u32> = None;
    let mut open = vec![class];
    while let Some(class) = open.pop() {
        let own = class.methods.iter().map(|m| m.function.head.at).min();
        found = match (found, own) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        open.extend(&class.nested);
    }
    found
}

/// The natives the functions of a unit call: by hash, each with whether the program itself names it, and by the address of its handler each one no hash is stated of.
fn natives(unit: &Unit) -> (BTreeMap<u64, bool>, BTreeSet<u32>) {
    let mut bodies: Vec<&[tree::Stmt]> = Vec::new();
    bodies.extend(unit.functions.iter().map(|m| m.function.body.as_slice()));
    let mut open: Vec<&Class> = unit.classes.iter().collect();
    while let Some(class) = open.pop() {
        bodies.extend(class.methods.iter().map(|m| m.function.body.as_slice()));
        open.extend(&class.nested);
    }
    let mut natives = BTreeMap::new();
    let mut addresses = BTreeSet::new();
    for body in bodies {
        tree::each_expr(body, &mut |top| {
            top.walk(&mut |e| {
                if let Expr::Call {
                    callee:
                        Callee::Native {
                            name, hash, rva, ..
                        },
                    ..
                } = e
                {
                    // A name that is only the hash spelled `_0x..`, or the address spelled `rva_..`, names nothing.
                    let spelled = name.starts_with("_0x") || name.starts_with("rva_");
                    // A compiled program states no hash of a native no list knows by its address: each is its address then.
                    match (*hash, *rva) {
                        (0, rva) if rva != 0 => {
                            addresses.insert(rva);
                        }
                        (hash, _) => {
                            natives.insert(hash, !spelled);
                        }
                    }
                }
            });
        });
    }
    (natives, addresses)
}

fn indent(out: &mut String, depth: usize) {
    for _ in 0..depth {
        out.push_str("    ");
    }
}

#[cfg(test)]
mod tests;
