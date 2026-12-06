//! `unsafe` where a file's code uses a pointer: on a type's head, or on each member where the type holds an `async` method or an `await`.

use super::*;

/// `text`, a file, with `unsafe` on declarations that use a pointer: a pointer's type, `*p`, `&x`, `p->f`, or a name the file declares a member of a pointer's type.
///
/// Types that contain no `async` method or `await` receive `unsafe` on the type header itself.
/// Types that contain an `async` method or `await` (directly or in a nested type) omit `unsafe` on
/// the enclosing type header — because C# refuses `await` inside an `unsafe` context (`CS4004`) —
/// and place `unsafe` individually on each pointer-using field, global, non-`async` non-iterator
/// member, and non-`async` nested type.
pub(super) fn unsafe_where_pointed(text: &str) -> String {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let pointers = pointer_names(&lines);
    let callables = pointer_callables(&lines);
    let mut out = String::with_capacity(text.len() + 64);
    let mut n = 0;
    while n < lines.len() {
        if let Some((kind, brace, end)) = type_block_end(&lines, n, 0) {
            emit_type_block(
                &lines[n..=end],
                0,
                kind,
                brace - n,
                &pointers,
                &callables,
                &mut out,
            );
            n = end + 1;
        } else {
            out.push_str(lines[n]);
            n += 1;
        }
    }
    out
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TypeBlockKind {
    /// `static partial class` or `public static partial class` (program file class).
    FileClass,
    /// `class`, `struct`, or `interface`.
    UnsafeCapable,
    /// `enum` (never takes `unsafe`).
    Enum,
}

/// Classifies a type declaration header line (already trimmed of leading indentation).
fn type_head_kind(trimmed: &str) -> Option<TypeBlockKind> {
    if trimmed.is_empty() || trimmed.starts_with("//") {
        return None;
    }
    if trimmed.starts_with("static partial class ")
        || trimmed.starts_with("public static partial class ")
    {
        return Some(TypeBlockKind::FileClass);
    }
    let mut rest = trimmed;
    for kw in [
        "public ",
        "internal ",
        "private ",
        "protected ",
        "static ",
        "partial ",
    ] {
        if let Some(after) = rest.strip_prefix(kw) {
            rest = after;
        }
    }
    if rest.starts_with("class ") || rest.starts_with("struct ") || rest.starts_with("interface ") {
        Some(TypeBlockKind::UnsafeCapable)
    } else if rest.starts_with("enum ") {
        Some(TypeBlockKind::Enum)
    } else {
        None
    }
}

/// If `lines[start]` opens a type declaration at `depth`, returns `(kind, brace_line, close_line)`.
fn type_block_end(
    lines: &[&str],
    start: usize,
    depth: usize,
) -> Option<(TypeBlockKind, usize, usize)> {
    let pad = "    ".repeat(depth);
    let line = lines.get(start)?;
    let rest = line.strip_prefix(pad.as_str())?;
    if rest.starts_with(' ') {
        return None;
    }
    let kind = type_head_kind(rest)?;
    // ⚠ A head too wide for one line goes on in lines laid one level deeper: before the `:` of
    // its bases or after a `,` of them.
    let deeper = format!("{pad}    ");
    let mut brace = start + 1;
    while lines
        .get(brace)
        .is_some_and(|line| line.starts_with(deeper.as_str()))
    {
        brace += 1;
    }
    let open_brace = format!("{pad}{{");
    if lines.get(brace).map(|l| l.trim_end()) != Some(open_brace.as_str()) {
        return None;
    }
    let close_brace = format!("{pad}}}");
    let end = (brace + 1..lines.len()).find(|&m| lines[m].trim_end() == close_brace)?;
    Some((kind, brace, end))
}

/// Emits one type block (`block[0..=end]`) with class-level `unsafe` if it contains no `async`/`await`,
/// or per-member `unsafe` if it (or any nested type inside it) contains `async`/`await`.
fn emit_type_block(
    block: &[&str],
    depth: usize,
    kind: TypeBlockKind,
    brace: usize,
    pointers: &BTreeSet<String>,
    callables: &BTreeSet<String>,
    out: &mut String,
) {
    if kind == TypeBlockKind::Enum {
        out.push_str(&block.concat());
        return;
    }
    let uses =
        |line: &str| holds_pointer(line) || names_any(line, pointers) || names_any(line, callables);
    if !block.iter().any(|line| uses(line)) {
        out.push_str(&block.concat());
        return;
    }
    // A nested `public static partial class` (dotted program name) never takes `unsafe` on its own
    // header so `reparse::unfiled` keeps reading it unchanged; its members take `unsafe` instead.
    let nested_file_class = depth > 0 && kind == TypeBlockKind::FileClass;
    if !has_async_or_await(block) && !nested_file_class {
        let head = with_unsafe(&join_laid(&block[..brace]));
        indent(out, depth);
        out.push_str(&print::laid(&head, depth));
        out.push('\n');
        out.push_str(&block[brace..].concat());
        return;
    }
    // Contains `async`/`await`: keep the enclosing type header safe and mark individual members.
    out.push_str(&block[..=brace].concat());
    let member_depth = depth + 1;
    let member_pad = "    ".repeat(member_depth);
    let member_open = format!("{member_pad}{{");
    let member_close = format!("{member_pad}}}");
    let body_end = block.len() - 1;
    let mut i = brace + 1;
    while i < body_end {
        let trimmed = block[i].trim();
        if trimmed.is_empty() || trimmed.starts_with("//") {
            out.push_str(block[i]);
            i += 1;
            continue;
        }
        if let Some((nested_kind, nested_brace, nested_end)) =
            type_block_end(&block[..body_end], i, member_depth)
        {
            emit_type_block(
                &block[i..=nested_end],
                member_depth,
                nested_kind,
                nested_brace - i,
                pointers,
                callables,
                out,
            );
            i = nested_end + 1;
            continue;
        }
        let at_member = block[i]
            .strip_prefix(member_pad.as_str())
            .is_some_and(|rest| !rest.starts_with(' '));
        if !at_member {
            out.push_str(block[i]);
            i += 1;
            continue;
        }
        let mut j = i;
        let mut handled = false;
        while j < body_end {
            if j > i && block[j].trim_end() == member_open {
                if let Some(close) =
                    (j + 1..body_end).find(|&k| block[k].trim_end() == member_close)
                {
                    let member_slice = &block[i..=close];
                    // Non-async, non-iterator methods inside a pointer-using async class may access
                    // cross-file `void*` fields/globals invisible to single-file text scanning; marking
                    // every such member `unsafe` avoids `CS0214` while keeping `async` methods `CS4004`-free.
                    if !has_async_or_await(member_slice) && !has_yield(member_slice) {
                        let head = with_unsafe(&join_laid(&block[i..j]));
                        let mut rendered = String::new();
                        indent(&mut rendered, member_depth);
                        rendered.push_str(&print::laid(&head, member_depth));
                        rendered.push('\n');
                        rendered.push_str(block[j]);
                        out.push_str(&print::heads_relaid(&rendered));
                        out.push_str(&block[j + 1..=close].concat());
                    } else {
                        out.push_str(&member_slice.concat());
                    }
                    i = close + 1;
                    handled = true;
                }
                break;
            }
            let code = block[j].split(" //").next().unwrap_or(block[j]).trim_end();
            if code.ends_with(';') {
                let member_slice = &block[i..=j];
                if !has_async_or_await(member_slice)
                    && member_slice.iter().any(|l| l.contains("=>") || uses(l))
                {
                    let head = with_unsafe(&join_laid(member_slice));
                    indent(out, member_depth);
                    out.push_str(&print::laid(&head, member_depth));
                    out.push('\n');
                } else {
                    out.push_str(&member_slice.concat());
                }
                i = j + 1;
                handled = true;
                break;
            }
            j += 1;
        }
        if !handled {
            out.push_str(block[i]);
            i += 1;
        }
    }
    out.push_str(block[body_end]);
}

/// Inserts `unsafe ` into a type or member header in valid C# modifier order.
fn with_unsafe(head: &str) -> String {
    if head.starts_with("unsafe ") || head.contains(" unsafe ") {
        return head.to_owned();
    }
    for access in ["public ", "internal ", "private ", "protected "] {
        if let Some(rest) = head.strip_prefix(access) {
            return format!("{access}unsafe {rest}");
        }
    }
    if let Some(rest) = head.strip_prefix("static partial class ") {
        return format!("static unsafe partial class {rest}");
    }
    format!("unsafe {head}")
}

/// Rejoins lines previously broken by [`print::laid`] into a single string without adding spaces after `(` or `{`.
pub(super) fn join_laid(lines: &[&str]) -> String {
    let mut out = String::new();
    for (i, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if i > 0 && !out.ends_with('(') && !out.ends_with('{') {
            out.push(' ');
        }
        out.push_str(trimmed);
    }
    out
}

/// Whether `lines` contain an `async` modifier or an `await` expression outside comments and strings.
fn has_async_or_await(lines: &[&str]) -> bool {
    lines
        .iter()
        .any(|line| line_has_keyword(line, "async ") || line_has_keyword(line, "await "))
}

/// Whether `lines` contain a `yield return` or `yield break` statement outside comments and strings.
fn has_yield(lines: &[&str]) -> bool {
    lines
        .iter()
        .any(|line| line_has_keyword(line, "yield return") || line_has_keyword(line, "yield break"))
}

/// Whether `line` contains `phrase` as a C# keyword outside comments and string/char literals.
fn line_has_keyword(line: &str, phrase: &str) -> bool {
    let trimmed = line.trim_start();
    if trimmed.starts_with("//") {
        return false;
    }
    let bytes = trimmed.as_bytes();
    let needle = phrase.as_bytes();
    if needle.is_empty() || bytes.len() < needle.len() {
        return false;
    }
    let is_word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let mut i = 0;
    let mut quote: Option<u8> = None;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == b'\\' {
                i += 2;
                continue;
            }
            if b == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        if b == b'/' && bytes.get(i + 1) == Some(&b'/') {
            break;
        }
        if b == b'"' || b == b'\'' {
            quote = Some(b);
            i += 1;
            continue;
        }
        if bytes[i..].starts_with(needle) {
            let before_ok =
                i == 0 || (!is_word(bytes[i - 1]) && bytes[i - 1] != b'@' && bytes[i - 1] != b'.');
            let after_idx = i + needle.len();
            let after_ok = needle.last() == Some(&b' ')
                || after_idx == bytes.len()
                || !is_word(bytes[after_idx]);
            if before_ok && after_ok {
                return true;
            }
        }
        i += 1;
    }
    false
}

/// The names of `func_*` functions/methods declared in `lines` whose signature holds a pointer.
fn pointer_callables(lines: &[&str]) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    let mut i = 0;
    while i < lines.len() {
        let trimmed = lines[i].trim_start();
        if trimmed.is_empty() || trimmed.starts_with("//") {
            i += 1;
            continue;
        }
        let code = trimmed.split(" //").next().unwrap_or(trimmed).trim_end();
        if !code.contains('(') || code.ends_with(';') {
            i += 1;
            continue;
        }
        let Some((before, _)) = code.split_once('(') else {
            i += 1;
            continue;
        };
        if before.contains(['=', '.', '!']) {
            i += 1;
            continue;
        }
        let mut words = before.split_whitespace();
        let Some(name) = words.next_back() else {
            i += 1;
            continue;
        };
        // A method declaration always has at least a return type before its name.
        if words.next().is_none() || !name.starts_with("func_") {
            i += 1;
            continue;
        }
        let mut j = i;
        while lines[j].trim_end().ends_with(',') && j + 1 < lines.len() {
            j += 1;
        }
        if lines[i..=j].iter().any(|l| holds_pointer(l)) {
            names.insert(name.to_owned());
        }
        i = j + 1;
    }
    names
}

/// The names `lines` declare a member of a pointer's type: a field or a global, `void* f_8;`,
/// `static void* a, b;`, including declarations laid across multiple lines.
// ⚠ Another type's code reads such a member with no pointer in sight, and still needs an unsafe context.
fn pointer_names(lines: &[&str]) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        let code = line.split(" //").next().unwrap_or(line).trim_end();
        let member = line.starts_with("    ") && !line.starts_with("            ");
        if !member
            || code.contains(['(', '='])
            || !code.contains("* ")
            || (!code.ends_with(';') && !code.ends_with(','))
        {
            i += 1;
            continue;
        }
        let mut full = code.trim_start().to_owned();
        let mut ended = full.ends_with(';');
        let mut j = i;
        while !ended && j + 1 < lines.len() {
            j += 1;
            let next = lines[j].split(" //").next().unwrap_or(lines[j]).trim();
            if next.is_empty() || next.contains(['(', '=']) {
                break;
            }
            full.push(' ');
            full.push_str(next);
            ended = next.ends_with(';');
            if !ended && !next.ends_with(',') {
                break;
            }
        }
        i = if ended { j + 1 } else { i + 1 };
        if !ended {
            continue;
        }
        let Some((ty, list)) = full.rsplit_once("* ") else {
            continue;
        };
        if !ty.ends_with(|c: char| c.is_ascii_alphanumeric() || c == '>') {
            continue;
        }
        let declared = list.trim_end_matches(';').split(',').map(str::trim);
        names.extend(declared.filter(|name| !name.is_empty()).map(str::to_owned));
    }
    names
}

/// Whether `line` names one of `names` as a whole word.
fn names_any(line: &str, names: &BTreeSet<String>) -> bool {
    let code = line.split(" //").next().unwrap_or(line);
    code.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .any(|word| !word.is_empty() && names.contains(word))
}

/// Whether a line of code writes a pointer: a pointer's type, `*p`, `&x`, `p->f`, or a pointer-returning helper call, outside a comment.
pub(super) fn holds_pointer(line: &str) -> bool {
    let code = line.trim_start();
    if code.starts_with("//") {
        return false;
    }
    let code = code.split(" //").next().unwrap_or(code);
    let bytes = code.as_bytes();
    let word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let calls_pointer_helper = [
        "addr(",
        "byte_offset(",
        "stack_address(",
        "stack_alloc_zeroed(",
        "stack_value_address(",
    ]
    .iter()
    .any(|helper| {
        code.match_indices(helper)
            .any(|(idx, _)| idx == 0 || !word(bytes[idx - 1]))
    });
    if calls_pointer_helper {
        return true;
    }
    (0..bytes.len()).any(|i| {
        let before = i.checked_sub(1).map(|j| bytes[j]);
        let after = bytes.get(i + 1).copied();
        match bytes[i] {
            b'-' => after == Some(b'>'),
            // `void*`: a type; `*p` and `&x`: a value gone through or the address of one.
            b'*' => {
                let typed = before.is_some_and(|b| word(b) || b == b'>' || b == b']')
                    && after.is_none_or(|b| b" ,)>[;".contains(&b));
                let through = !before.is_some_and(|b| word(b) || b == b')' || b == b']')
                    && after.is_some_and(|b| word(b) || b == b'(');
                typed || through
            }
            b'&' => before != Some(b'&') && after.is_some_and(|b| word(b) || b == b'('),
            _ => false,
        }
    })
}
