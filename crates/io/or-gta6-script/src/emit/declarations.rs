//! The heads of classes, members and fields, and the names classes are declared under.

use super::*;

/// Whether code outside `method`'s class reaches it, and how its head says so: `public` for a slot's filler, `internal` for any other member reached, nothing for one no other code reaches or that takes no word (an interface's member, a static constructor, a finalizer, an explicit interface implementation).
pub(super) fn member_access(
    access: &Access,
    class: &Class,
    method: &Method,
    unit: &Unit,
    cx: &Context<'_>,
    nested: bool,
    is_explicit: bool,
) -> Option<&'static str> {
    if class.kind == ClassKind::Interface
        || matches!(
            print::written_role(method),
            Role::StaticConstructor | Role::Finalizer
        )
        || is_explicit
    {
        return None;
    }
    // ⚠ Every filler of a slot is public: an interface's members are, and an override takes the access of what it overrides.
    if method.slot.is_some() && !method.is_static {
        return Some("public ");
    }
    let at = method.function.head.at;
    (nested || access.function(unit.program, at, cx)).then_some("internal ")
}

/// The head of a function written as a member `depth` levels in with `words` before its first line that is no comment, the head laid again at the width.
pub(super) fn modified(text: &str, depth: usize, words: &str) -> String {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let first = lines.iter().position(|line| {
        let code = line.trim_start();
        !code.is_empty() && !code.starts_with("//")
    });
    let Some(first) = first else {
        return text.to_owned();
    };
    // A head laid over lines goes on under itself, each line but its last ending with a comma.
    let mut last = first;
    while lines[last].trim_end().ends_with(',') && last + 1 < lines.len() {
        last += 1;
    }
    let head: Vec<&str> = lines[first..=last].iter().map(|line| line.trim()).collect();
    let mut out: String = lines[..first].concat();
    indent(&mut out, depth);
    out.push_str(&print::laid(&format!("{words}{}", head.join(" ")), depth));
    out.push('\n');
    out.push_str(&lines[last + 1..].concat());
    out
}

/// The name each class of a unit is declared under, by key: a C# name, the shorter form where no two classes of the unit come to one.
pub(super) fn declared_names(unit: &Unit, cx: &Context<'_>) -> BTreeMap<TypeKey, String> {
    let mut all: Vec<(TypeKey, String)> = Vec::new();
    let mut open: Vec<&Class> = unit.classes.iter().collect();
    while let Some(class) = open.pop() {
        all.push((class.key, types::display(cx.project, cx.names, class.key)));
        open.extend(&class.nested);
    }
    let short: Vec<String> = all
        .iter()
        .map(|(_, shown)| print::declared_name(shown, false))
        .collect();
    let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
    for name in &short {
        *seen.entry(name.as_str()).or_default() += 1;
    }
    let shared = |name: &str| seen.get(name).is_some_and(|n| *n > 1);
    let names = all
        .iter()
        .zip(&short)
        .map(|((key, shown), name)| match shared(name) {
            true => (*key, print::declared_name(shown, true)),
            false => (*key, name.clone()),
        });
    names.collect()
}

/// The head of a class and the brace that opens it, under the name it is declared by and, in a comment over it where that differs, the one its uses are written by.
pub(super) fn opened(
    out: &mut String,
    class: &Class,
    names: (&str, &str),
    depth: usize,
    cx: &Context<'_>,
    word: &str,
) {
    let (name, used) = names;
    let shown = |key: &TypeKey| types::display(cx.project, cx.names, *key);
    // ⚠ An enum of C# holds constants alone, and a value type names no base: an enum with
    // members is written as the value type it is, and the base of one as a comment.
    let bare = class.fields.is_empty() && class.methods.is_empty() && class.nested.is_empty();
    let word_before = word;
    let (word, note) = match class.kind {
        ClassKind::Class => ("class", ""),
        ClassKind::Struct => ("struct", ""),
        ClassKind::Interface => ("interface", ""),
        ClassKind::Enum if bare => ("enum", ""),
        ClassKind::Enum => ("struct", " // an enum"),
        ClassKind::Delegate => ("class", " // a delegate type"),
        ClassKind::Closure => ("class", " // a closure"),
        ClassKind::StateMachine => ("class", " // a state machine"),
    };
    let value = matches!(class.kind, ClassKind::Struct | ClassKind::Enum);
    let base = class.base.as_ref().map(shown);
    let mut listed: Vec<String> = Vec::new();
    if let (false, Some(base)) = (value, &base) {
        listed.push(base.clone());
    }
    // ⚠ What follows the name of a C# enum is the integer its values are: its base and its
    // interfaces are a comment's.
    let as_enum = word == "enum" && cx.options.on(Pass::Kinds);
    let interfaces: Vec<String> = class.interfaces.iter().map(shown).collect();
    let mut head = format!("{word_before}{word} {name}");
    match as_enum {
        true => {
            if let Some(of) = types::enumeration(cx.project, class.key) {
                let underlying = print::kind_text(&of.underlying, cx.names, true);
                let _ = write!(head, " : {underlying}");
            }
            let mut said: Vec<String> = base.iter().map(|base| format!("base {base}")).collect();
            if !interfaces.is_empty() {
                said.push(format!("implements {}", interfaces.join(", ")));
            }
            if !said.is_empty() {
                let _ = write!(head, " // {}", said.join("; "));
            }
        }
        false => {
            listed.extend(interfaces);
            if !listed.is_empty() {
                let _ = write!(head, " : {}", listed.join(", "));
            }
            head.push_str(note);
            if let (true, Some(base)) = (value, &base) {
                let _ = write!(head, " // base {base}");
            }
        }
    }
    // The type a class of another name is declared for is said over its head.
    if name.trim_start_matches('@') != used {
        out.push_str(&print::comment(&format!("the code of {used}"), depth));
    }
    // A list of bases that passes the width goes on under the head, one level in.
    indent(out, depth);
    out.push_str(&print::laid(&head, depth));
    out.push('\n');
    indent(out, depth);
    out.push_str("{\n");
    if class.kind != ClassKind::Enum {
        return;
    }
    // The values an enum's constants take, by value: a member each where a list names it, the rest said.
    let mut constants = cx
        .project
        .types
        .get(&class.key)
        .map(|facts| facts.constants.clone())
        .unwrap_or_default();
    constants.sort_unstable();
    let members = match as_enum {
        true => enum_members(class.key, cx),
        false => Vec::new(),
    };
    let mut left: Vec<String> = Vec::new();
    let mut written: BTreeSet<i64> = BTreeSet::new();
    for value in &constants {
        let line = members.iter().find(|(held, _)| held == value);
        match line.filter(|_| written.insert(*value)) {
            Some((_, line)) => {
                indent(out, depth + 1);
                out.push_str(line);
                out.push('\n');
            }
            None => left.push(value.to_string()),
        }
    }
    if !left.is_empty() {
        let said = match members.is_empty() {
            true => format!("values: {}", left.join(", ")),
            false => format!("values no list names a member of: {}", left.join(", ")),
        };
        out.push_str(&print::comment(&said, depth + 1));
    }
}

/// The members of the enum `key` a list names, each as the line that declares it, by the constant whose value it is: one name a member and one member a value.
fn enum_members(key: TypeKey, cx: &Context<'_>) -> Vec<(i64, String)> {
    let texts = cx.options.on(Pass::Enums) && cx.options.on(Pass::HashValues);
    let members = types::declared_members_with(cx.project, cx.names, texts, key);
    let line = |(value, low, member): (i64, u64, &str)| {
        let written = match low <= 0x1_0000 {
            true => low.to_string(),
            false => format!("0x{low:X}"),
        };
        (value, format!("{member} = {written},"))
    };
    members.into_iter().map(line).collect()
}

/// One field: `[static] <type> <name>;`, with the offset that a user's name leaves unsaid.
pub(super) fn field_line(
    out: &mut String,
    class: &Class,
    field: &Field,
    depth: usize,
    cx: &Context<'_>,
    word: &str,
) {
    let ty = match &field.kind {
        // A field of no proved kind is as wide as its bytes say.
        Kind::Unknown if field.bytes == 8 => "Cell".to_owned(),
        Kind::Unknown if field.bytes > 8 && field.bytes.is_multiple_of(8) => {
            format!("Cells{}", field.bytes / 8)
        }
        Kind::Unknown => format!("Bytes{}", field.bytes),
        kind => kind_shown(kind, cx),
    };
    let fixed = if field.is_static { "static " } else { "" };
    let fixed = format!("{word}{fixed}");
    indent(out, depth);
    let _ = match cx.names.field(class.key, field.offset) {
        Some(name) => writeln!(
            out,
            "{fixed}{ty} {}; // f_{:X}",
            print::ident(name),
            field.offset
        ),
        None => writeln!(out, "{fixed}{ty} f_{:X};", field.offset),
    };
}

/// The C# type a declaration writes of `kind`: an instance of a generic type no list names as that type and its arguments, as the code that uses it names it.
// ⚠ Spelled by its own hash, such an instance is a type no file declares.
pub(super) fn kind_shown(kind: &Kind, cx: &Context<'_>) -> String {
    match kind {
        Kind::Object(listed) | Kind::Value { ty: listed, .. } => {
            let instance = TypeKey::of_name(listed).filter(|key| {
                let generic =
                    (cx.project.types.get(key)).is_some_and(|facts| facts.generic.is_some());
                generic && cx.names.listed_type(listed).is_none()
            });
            match instance {
                Some(key) => types::display(cx.project, cx.names, key),
                None => print::kind_text(kind, cx.names, true),
            }
        }
        Kind::Array(of) => format!("{}[]", kind_shown(of, cx)),
        _ => print::kind_text(kind, cx.names, true),
    }
}
