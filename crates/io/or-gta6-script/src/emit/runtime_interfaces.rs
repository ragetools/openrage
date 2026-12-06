//! The members a class implements for each interface of the runtime it lists, which C# asks for and no function of the program fills.

use super::*;

/// An interface of the runtime: its name, the interfaces it holds, and its members as a class implements each for it alone.
// ⚠ `{I}` is the interface as the member names it, `$0` and `$1` its arguments. A member that ends
// with `=` is one read and written; a name with no `(` is a property.
type RuntimeInterface = (
    &'static str,
    &'static [&'static str],
    &'static [&'static str],
);

/// The interfaces of the runtime a class of a script lists, which C# asks every member of.
const RUNTIME_INTERFACES: &[RuntimeInterface] = &[
    ("System.IDisposable", &[], &["void {I}.Dispose()"]),
    (
        "System.IComparable",
        &[],
        &["int {I}.CompareTo(object obj)"],
    ),
    (
        "System.Runtime.CompilerServices.IAsyncStateMachine",
        &[],
        &[
            "void {I}.MoveNext()",
            "void {I}.SetStateMachine(System.Runtime.CompilerServices.IAsyncStateMachine stateMachine)",
        ],
    ),
    (
        "System.Collections.IEnumerable",
        &[],
        &["System.Collections.IEnumerator {I}.GetEnumerator()"],
    ),
    (
        "System.Collections.IEnumerator",
        &[],
        &[
            "object {I}.Current",
            "bool {I}.MoveNext()",
            "void {I}.Reset()",
        ],
    ),
    (
        "System.Collections.IDictionaryEnumerator",
        &["System.Collections.IEnumerator"],
        &[
            "System.Collections.DictionaryEntry {I}.Entry",
            "object {I}.Key",
            "object {I}.Value",
        ],
    ),
    (
        "System.Collections.ICollection",
        &["System.Collections.IEnumerable"],
        &[
            "int {I}.Count",
            "bool {I}.IsSynchronized",
            "object {I}.SyncRoot",
            "void {I}.CopyTo(System.Array array, int index)",
        ],
    ),
    (
        "System.Collections.IList",
        &["System.Collections.ICollection"],
        &[
            "object {I}.this[int index]=",
            "bool {I}.IsFixedSize",
            "bool {I}.IsReadOnly",
            "int {I}.Add(object value)",
            "void {I}.Clear()",
            "bool {I}.Contains(object value)",
            "int {I}.IndexOf(object value)",
            "void {I}.Insert(int index, object value)",
            "void {I}.Remove(object value)",
            "void {I}.RemoveAt(int index)",
        ],
    ),
    (
        "System.Collections.IDictionary",
        &["System.Collections.ICollection"],
        &[
            "object {I}.this[object key]=",
            "bool {I}.IsFixedSize",
            "bool {I}.IsReadOnly",
            "System.Collections.ICollection {I}.Keys",
            "System.Collections.ICollection {I}.Values",
            "void {I}.Add(object key, object value)",
            "void {I}.Clear()",
            "bool {I}.Contains(object key)",
            "System.Collections.IDictionaryEnumerator {I}.GetEnumerator()",
            "void {I}.Remove(object key)",
        ],
    ),
    (
        "System.Collections.Generic.IEnumerable<$0>",
        &["System.Collections.IEnumerable"],
        &["System.Collections.Generic.IEnumerator<$0> {I}.GetEnumerator()"],
    ),
    (
        "System.Collections.Generic.IEnumerator<$0>",
        &["System.IDisposable", "System.Collections.IEnumerator"],
        &["$0 {I}.Current"],
    ),
    (
        "System.Collections.Generic.ICollection<$0>",
        &["System.Collections.Generic.IEnumerable<$0>"],
        &[
            "int {I}.Count",
            "bool {I}.IsReadOnly",
            "void {I}.Add($0 item)",
            "void {I}.Clear()",
            "bool {I}.Contains($0 item)",
            "void {I}.CopyTo($0[] array, int arrayIndex)",
            "bool {I}.Remove($0 item)",
        ],
    ),
    (
        "System.Collections.Generic.IList<$0>",
        &["System.Collections.Generic.ICollection<$0>"],
        &[
            "$0 {I}.this[int index]=",
            "int {I}.IndexOf($0 item)",
            "void {I}.Insert(int index, $0 item)",
            "void {I}.RemoveAt(int index)",
        ],
    ),
    (
        "System.Collections.Generic.IReadOnlyCollection<$0>",
        &["System.Collections.Generic.IEnumerable<$0>"],
        &["int {I}.Count"],
    ),
    (
        "System.Collections.Generic.IReadOnlyList<$0>",
        &["System.Collections.Generic.IReadOnlyCollection<$0>"],
        &["$0 {I}.this[int index]"],
    ),
    (
        "System.Collections.Generic.IDictionary<$0, $1>",
        &["System.Collections.Generic.ICollection<System.Collections.Generic.KeyValuePair<$0, $1>>"],
        &[
            "$1 {I}.this[$0 key]=",
            "System.Collections.Generic.ICollection<$0> {I}.Keys",
            "System.Collections.Generic.ICollection<$1> {I}.Values",
            "void {I}.Add($0 key, $1 value)",
            "bool {I}.ContainsKey($0 key)",
            "bool {I}.Remove($0 key)",
            "bool {I}.TryGetValue($0 key, out $1 value)",
        ],
    ),
    (
        "System.Collections.Generic.IReadOnlyDictionary<$0, $1>",
        &["System.Collections.Generic.IReadOnlyCollection<System.Collections.Generic.KeyValuePair<$0, $1>>"],
        &[
            "$1 {I}.this[$0 key]",
            "System.Collections.Generic.IEnumerable<$0> {I}.Keys",
            "System.Collections.Generic.IEnumerable<$1> {I}.Values",
            "bool {I}.ContainsKey($0 key)",
            "bool {I}.TryGetValue($0 key, out $1 value)",
        ],
    ),
];

/// The name of the interface `shown` before its arguments, and each argument; `None` for one whose brackets do not close.
fn interface_parts(shown: &str) -> Option<(&str, Vec<&str>)> {
    let Some(open) = shown.find('<') else {
        return Some((shown, Vec::new()));
    };
    let inner = shown[open + 1..].strip_suffix('>')?;
    let (mut args, mut depth, mut start) = (Vec::new(), 0usize, 0);
    for (at, byte) in inner.bytes().enumerate() {
        match byte {
            b'<' | b'(' | b'[' => depth += 1,
            b'>' | b')' | b']' => depth = depth.checked_sub(1)?,
            b',' if depth == 0 => {
                args.push(inner[start..at].trim());
                start = at + 1;
            }
            _ => {}
        }
    }
    args.push(inner[start..].trim());
    Some((&shown[..open], args))
}

/// `pattern` of [`RUNTIME_INTERFACES`] with `args` where it names the interface's arguments.
fn with_arguments(pattern: &str, args: &[&str]) -> String {
    let mut text = pattern.to_owned();
    for (n, arg) in args.iter().enumerate() {
        text = text.replace(&format!("${n}"), arg);
    }
    text
}

/// Whether a type of the programs down the line of bases from `base` lists the interface `iface`: its declaration, or one of a base of it, implements what the interface asks.
// ⚠ A class takes each member of an interface its base implements from the base, even where it
// lists the interface again: its own declaration need not implement them a second time.
pub(super) fn listed_by_a_base(base: Option<TypeKey>, iface: TypeKey, cx: &Context<'_>) -> bool {
    let mut next = base;
    for _ in 0..MAX_BASES {
        let Some(key) = next else {
            return false;
        };
        let Some(facts) = cx.project.types.get(&key) else {
            return false;
        };
        if key.builtin().is_some() || facts.is_value() {
            return false;
        }
        if facts.interfaces.contains(&iface) {
            return true;
        }
        next = facts.base;
    }
    false
}

/// The most bases a line of them is followed up.
const MAX_BASES: usize = 64;

/// Whether `body`, the members of a class written so far, implements `member` for the interface `iface` alone.
fn implements_alone(body: &str, iface: &str, member: &str) -> bool {
    let named = format!("{iface}.{member}");
    body.match_indices(&named).any(|(at, _)| {
        let before = body[..at].bytes().next_back();
        let after = body[at + named.len()..].bytes().next();
        let word = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_';
        !before.is_some_and(|byte| word(byte) || byte == b'.') && !after.is_some_and(word)
    })
}

/// The members C# asks a class for by each interface of the runtime among `listed` and by those it holds, each implemented for its interface alone; none where `body` implements it so already.
// ⚠ A public member of the class's own with the member's name, parameters and result as written
// fills it and none is written; one that differs in any of them, or that the head read here does
// not tell from it, leaves it asked for. A member implemented for its interface alone stands
// beside the class's own of the same name and never against it.
pub(super) fn runtime_interface_stubs(
    listed: &[String],
    body: &str,
    own: &[(OverrideSig, bool)],
) -> Vec<String> {
    let mut stubs = Vec::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut open: Vec<String> = listed.iter().rev().cloned().collect();
    while let Some(shown) = open.pop() {
        // ⚠ A pointer is no argument of a generic type.
        if shown.contains('*') || !seen.insert(shown.clone()) {
            continue;
        }
        let Some((name, args)) = interface_parts(&shown) else {
            continue;
        };
        let found = RUNTIME_INTERFACES.iter().find(|(pattern, ..)| {
            interface_parts(pattern)
                .is_some_and(|(held, slots)| held == name && slots.len() == args.len())
        });
        let Some((pattern, bases, members)) = found else {
            continue;
        };
        let iface = with_arguments(pattern, &args);
        for member in *members {
            let (member, written) = match member.strip_suffix('=') {
                Some(member) => (member, true),
                None => (*member, false),
            };
            let head = with_arguments(member, &args).replace("{I}", &iface);
            let after = member.split_once("{I}.").map_or("", |(_, after)| after);
            let short = after.split(['(', '[']).next().unwrap_or(after);
            if implements_alone(body, &iface, short) || implements_alone(body, &shown, short) {
                continue;
            }
            let asked = parse_override_info(&head).map(|parsed| parsed.sig);
            let filled = asked.is_some_and(|asked| {
                (own.iter()).any(|(sig, set)| *sig == asked && (*set || !written))
            });
            if filled {
                continue;
            }
            stubs.push(match (after.starts_with("this["), written) {
                (true, true) => format!("{head} {{ get => throw null; set => throw null; }}"),
                (true, false) => format!("{head} {{ get => throw null; }}"),
                (false, _) => format!("{head} => throw null;"),
            });
        }
        for base in bases.iter().rev() {
            open.push(with_arguments(base, &args));
        }
    }
    stubs
}

/// Writes `stubs`, the members a class implements for the interfaces of the runtime alone, under a comment that says they are no functions of the program.
// ⚠ An indexer's accessors stand on lines of their own: a member of one line ends with `;`
// wherever the file's text is read by its lines.
pub(super) fn emit_interface_stubs(
    out: &mut String,
    stubs: &[String],
    depth: usize,
    written: &mut bool,
) {
    if stubs.is_empty() {
        return;
    }
    if std::mem::replace(written, true) {
        out.push('\n');
    }
    let said = "no functions of the program: what the interfaces of the runtime ask for";
    out.push_str(&print::comment(said, depth));
    for stub in stubs {
        indent(out, depth);
        match stub.split_once(" { ") {
            Some((head, accessors)) => {
                out.push_str(&print::laid(head, depth));
                out.push('\n');
                indent(out, depth);
                out.push_str("{\n");
                let accessors = accessors.trim_end_matches(" }");
                for accessor in accessors.split_inclusive(';') {
                    indent(out, depth + 1);
                    out.push_str(accessor.trim());
                    out.push('\n');
                }
                indent(out, depth);
                out.push_str("}\n");
            }
            None => {
                out.push_str(&print::laid(stub, depth));
                out.push('\n');
            }
        }
    }
}
