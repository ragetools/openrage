//! Members written that are no functions of the program: stubs of unfilled slots and of an interface's slots, the bare constructor, and the types no class stands for.

use super::*;

/// The flag of a type no object is made of where it states no base: an interface.
pub(super) const ABSTRACT: u32 = 0x2_0000;

/// The flag of a type a compiler made.
pub(super) const GENERATED: u32 = 0x10_0000;

/// The types of the unit's program that have no field, no constant and no method, which no class of the unit stands for: each as a class with no member, by rising key.
// ⚠ Code of this program and of others names such a type: an interface of the engine, an enum
// whose constants no program keeps, a class only made. Only one written by one C# name is
// declared, since its uses are written by that name; an instance of a generic type a list names
// is written as C# writes it and has no declaration.
pub(super) fn memberless(
    unit: &Unit,
    declared: &BTreeMap<TypeKey, String>,
    cx: &Context<'_>,
) -> Vec<Class> {
    if !(print::true_csharp(&cx.options) && cx.options.on(Pass::Classes)) {
        return Vec::new();
    }
    let mut taken: BTreeSet<String> = declared.values().cloned().collect();
    taken.extend(program_path(unit.program, cx).split('.').map(str::to_owned));
    let mut found = Vec::new();
    for (key, facts) in &cx.project.types {
        if facts.home != unit.program || declared.contains_key(key) || key.builtin().is_some() {
            continue;
        }
        let shown = types::display(cx.project, cx.names, *key);
        if print::declared_name(&shown, false) != shown || print::prelude::declares(&shown) {
            continue;
        }
        if !taken.insert(shown) {
            continue;
        }
        // ⚠ A frame the compiler made of an `async` method or an iterator is dissolved into the
        // method written: one with no member is named by nothing, and declared it is dead text.
        if facts.is_value() && facts.flags & GENERATED != 0 {
            continue;
        }
        let kind = match (facts.is_value(), facts.base) {
            (true, _) => match types::enumeration(cx.project, *key) {
                Some(_) => ClassKind::Enum,
                None => ClassKind::Struct,
            },
            (false, None) if facts.flags & ABSTRACT != 0 => ClassKind::Interface,
            (false, _) => ClassKind::Class,
        };
        found.push(Class {
            key: *key,
            kind,
            base: facts.base,
            interfaces: facts.interfaces.clone(),
            fields: Vec::new(),
            methods: Vec::new(),
            nested: Vec::new(),
        });
    }
    found
}

/// What the comment over the stubs of a class's unfilled slots says.
pub(super) const UNFILLED_SLOTS: &str =
    "no functions of the program: the slots the class calls and leaves \
                              to the classes derived from it";

/// What the comment over the stubs of an interface's slots says.
pub(super) const INTERFACE_SLOTS: &str =
    "no functions of the program: the slots the interface states, \
                               each with the cells it returns";

/// What the comment over the conversion of a class to the type its uses name says.
pub(super) const INSTANCE: &str =
    "no function of the program: the class is the code of the type its uses name";

/// The conversion of the class declared `name` to `shown`, the instance of a generic type of the runtime it is the code of and its uses name: `this` is then handed where a parameter names the instance.
// ⚠ C# declares no instance of a generic type, so the class and the type its uses name are two
// types to it. Only an instance of a type of `System` is one C# has; a pointer is no argument.
pub(super) fn instance_conversion(name: &str, shown: &str) -> Option<String> {
    let instance = shown.starts_with("System.") && shown.ends_with('>') && !shown.contains('*');
    (instance && name.trim_start_matches('@') != shown)
        .then(|| format!("public static implicit operator {shown}({name} v) => throw null;"))
}

/// What a call of a slot that returns `cells` cells is declared to return.
fn returned(cells: u32) -> String {
    match cells {
        0 => "void".to_owned(),
        1 => "Cell".to_owned(),
        n => format!("Cells{n}"),
    }
}

/// A stub for each slot `class` calls on itself as `Method_N(` in `body`, the text of its members, that neither it nor a base of it fills: the member a derived class fills, which the program holds no function of.
// ⚠ A slot the class fills is declared by its filler, and one a base fills by the base's: only
// a slot with no function down the line of bases is no member of any class written.
pub(super) fn unfilled_slot_stubs(class: &Class, body: &str, cx: &Context<'_>) -> Vec<String> {
    let mut slots: BTreeSet<u32> = BTreeSet::new();
    let word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    for (at, _) in body.match_indices("Method_") {
        let before = body[..at].trim_end_matches("this.").as_bytes().last();
        if before.is_some_and(|b| word(*b) || *b == b'.') {
            continue;
        }
        let rest = &body[at + "Method_".len()..];
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        if digits == 0 || !rest[digits..].starts_with('(') {
            continue;
        }
        if let Ok(slot) = rest[..digits].parse::<u32>() {
            slots.insert(slot);
        }
    }
    let mut stubs = Vec::new();
    for slot in slots {
        let named = cx.names.method(class.key, slot).is_some();
        let declared = class.methods.iter().any(|method| method.slot == Some(slot));
        if named || declared || cx.project.slot(class.key, slot).is_some() {
            continue;
        }
        let result = returned(cx.project.slot_returns(class.key, slot).unwrap_or(1));
        stubs.push(format!(
            "public virtual {result} Method_{slot}(params object[] args) => throw null;"
        ));
    }
    stubs
}

/// A stub for each slot the interface `class`, one with no member written, states the returned cells of, under the name a call of the slot is written by: what a call through the interface binds to.
// ⚠ Each has a body, so that no class that lists the interface is asked for the member: a
// class fills the slot with a method of its own name and parameters.
pub(super) fn interface_slot_stubs(class: &Class, cx: &Context<'_>) -> Vec<String> {
    let Some(facts) = cx.project.types.get(&class.key) else {
        return Vec::new();
    };
    if facts.generic.is_some() || facts.parameters != 0 {
        return Vec::new();
    }
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut stubs = Vec::new();
    for (slot, cells) in &facts.returns {
        let name = match cx.names.method(class.key, *slot) {
            Some(name) => name.to_owned(),
            None => format!("Method_{slot}"),
        };
        // ⚠ A call of an accessor is written as its property is read or stored.
        if classes::accessor(&name).is_some() || print::declared_name(&name, false) != name {
            continue;
        }
        if seen.insert(name.clone()) {
            let result = returned(*cells);
            stubs.push(format!(
                "{result} {name}(params object[] args) => throw null;"
            ));
        }
    }
    stubs
}

/// Writes `stubs`, members of one line each that are no functions of the program, under the comment `said`.
pub(super) fn emit_stubs(
    out: &mut String,
    stubs: &[String],
    said: &str,
    depth: usize,
    written: &mut bool,
) {
    if stubs.is_empty() {
        return;
    }
    if std::mem::replace(written, true) {
        out.push('\n');
    }
    out.push_str(&print::comment(said, depth));
    for stub in stubs {
        indent(out, depth);
        out.push_str(stub);
        out.push('\n');
    }
}

/// Where [`print::member_rank`] stands a constructor.
pub(super) const CONSTRUCTOR_RANK: u8 = 1;

/// Whether `class` is written as a C# class with constructors that all take arguments: C# then gives it none without, which an object initialiser and a derived class's constructor call.
// ⚠ A struct always has one, and a constructor with no body is a comment and declares nothing.
pub(super) fn lacks_bare_constructor(class: &Class, methods: &[&Method]) -> bool {
    if matches!(
        class.kind,
        ClassKind::Struct | ClassKind::Interface | ClassKind::Enum
    ) {
        return false;
    }
    let mut declared = (methods.iter())
        .filter(|method| {
            print::written_role(method) == Role::Constructor
                && method.function.head.incomplete.is_none()
        })
        .peekable();
    // The receiver is the first parameter of a constructor.
    declared.peek().is_some() && declared.all(|method| method.function.head.params > 1)
}

/// Writes the constructor without arguments of the class `name`: no function of the program, so it is said so and has no body to read back.
pub(super) fn emit_bare_constructor(
    out: &mut String,
    name: &str,
    depth: usize,
    written: &mut bool,
) {
    if std::mem::replace(written, true) {
        out.push('\n');
    }
    indent(out, depth);
    let _ = writeln!(out, "internal {name}() // no function of the program");
    indent(out, depth);
    out.push_str("{\n");
    indent(out, depth);
    out.push_str("}\n");
}
