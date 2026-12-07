//! Members of one class that come to one C# signature, told apart by an interface they implement or a name of their own.

use super::*;

/// The C# signature identity of an emitted class member, for detecting duplicate declarations (`CS0111`/`CS0102`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum MemberSig {
    Method { name: String, params: Vec<String> },
    Property { name: String },
}

impl MemberSig {
    pub(super) fn name(&self) -> &str {
        match self {
            MemberSig::Method { name, .. } | MemberSig::Property { name } => name,
        }
    }

    fn with_name(&self, name: String) -> MemberSig {
        match self {
            MemberSig::Method { params, .. } => MemberSig::Method {
                name,
                params: params.clone(),
            },
            MemberSig::Property { .. } => MemberSig::Property { name },
        }
    }
}

/// Whether `sig` is a method of the name and the parameters of one in `seen` but for a `void*` where the other takes an `object`: a cell, which C# turns into both, makes a call of the two ambiguous (`CS0121`).
pub(super) fn ties_a_seen(sig: &MemberSig, seen: &BTreeSet<MemberSig>) -> bool {
    let MemberSig::Method { name, params } = sig else {
        return false;
    };
    let tie = |a: &String, b: &String| {
        matches!(
            (a.as_str(), b.as_str()),
            ("void*", "object") | ("object", "void*")
        )
    };
    seen.iter().any(|other| match other {
        MemberSig::Method {
            name: other_name,
            params: other_params,
        } => {
            other_name == name
                && other_params.len() == params.len()
                && params.iter().zip(other_params).any(|(a, b)| tie(a, b))
                && params
                    .iter()
                    .zip(other_params)
                    .all(|(a, b)| a == b || tie(a, b))
        }
        MemberSig::Property { .. } => false,
    })
}

/// Picks a validated interface from `project.interface_slots` to explicitly qualify a duplicate
/// member `sig` when it has not already been used for `sig`. Never guesses from `class.interfaces`,
/// never qualifies `get_*`/`set_*` methods, and rejects BCL interfaces whose C# signature differs
/// as well as non-interface or generic script types.
pub(super) fn fallback_explicit_interface(
    class: &Class,
    method: &Method,
    sig: &MemberSig,
    seen_explicit: &BTreeSet<(TypeKey, MemberSig)>,
    cx: &Context<'_>,
) -> Option<TypeKey> {
    let iface = method
        .slot
        .and_then(|slot| cx.project.interface_of(class.key, slot))?;
    if seen_explicit.contains(&(iface, sig.clone())) {
        return None;
    }
    valid_fallback_explicit_target(iface, sig, method, cx).then_some(iface)
}

/// Whether `iface` is a valid C# explicit interface target for `sig` without triggering `CS0538`/`CS0539`/`CS0683`.
fn valid_fallback_explicit_target(
    iface: TypeKey,
    sig: &MemberSig,
    method: &Method,
    cx: &Context<'_>,
) -> bool {
    let display = types::display(cx.project, cx.names, iface);
    if display.is_empty() || display.contains('\n') {
        return false;
    }
    if let MemberSig::Method { name, params } = sig {
        if classes::accessor(name).is_some() {
            return false;
        }
        if display.starts_with("System.") {
            return matches!(
                (
                    display.as_str(),
                    name.as_str(),
                    params.len(),
                    method.function.head.returns
                ),
                ("System.IDisposable", "Dispose", 0, Returns::Void)
                    | ("System.Collections.IEnumerator", "Reset", 0, Returns::Void)
                    | (
                        "System.Collections.IDictionary" | "System.Collections.IList",
                        "Clear",
                        0,
                        Returns::Void
                    )
            );
        }
    } else if display.starts_with("System.") {
        // BCL interface properties (e.g. `IEnumerator.Current`) require exact BCL return types.
        return false;
    }
    let Some(facts) = cx.project.types.get(&iface) else {
        return false;
    };
    !facts.is_value()
        && facts.base.is_none()
        && facts.flags & 0x2_0000 != 0
        && facts.generic.is_none()
}

/// Picks a disambiguated member signature not yet in `seen_sigs` using `method`'s slot or offset.
pub(super) fn disambiguate_member_sig(
    sig: &MemberSig,
    method: &Method,
    seen_sigs: &BTreeSet<MemberSig>,
) -> MemberSig {
    let stem = sig.name().trim_start_matches('@');
    if let Some(slot) = method.slot {
        let candidate = sig.with_name(format!("{stem}_{slot}"));
        if !seen_sigs.contains(&candidate) {
            return candidate;
        }
    }
    let by_offset = sig.with_name(format!("{stem}_{:06X}", method.function.head.at));
    if !seen_sigs.contains(&by_offset) {
        return by_offset;
    }
    let mut n = 2usize;
    loop {
        let candidate = sig.with_name(format!("{stem}_{:06X}_{n}", method.function.head.at));
        if !seen_sigs.contains(&candidate) {
            return candidate;
        }
        n += 1;
    }
}

/// Removes a standalone `override ` modifier from a member head prefix so a disambiguated name does not trigger `CS0115`.
pub(super) fn strip_override(prefix: &str) -> String {
    if let Some(rest) = prefix.strip_prefix("override ") {
        rest.to_owned()
    } else {
        prefix.replacen(" override ", " ", 1)
    }
}

/// Renames the declared member name in an emitted member's head to `new_name` and re-lays it at `depth`.
pub(super) fn rename_emitted_member(
    text: &str,
    sig: &MemberSig,
    new_name: &str,
    depth: usize,
) -> String {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let Some(first) = lines.iter().position(|line| {
        let code = line.trim_start();
        !code.is_empty() && !code.starts_with("//")
    }) else {
        return text.to_owned();
    };
    let mut last = first;
    while lines[last].trim_end().ends_with(',') && last + 1 < lines.len() {
        last += 1;
    }
    let full_head = lines[first..=last]
        .iter()
        .map(|line| line.trim())
        .collect::<Vec<_>>()
        .join(" ");
    let (code, comment) = match full_head.split_once(" //") {
        Some((code, comment)) => (code.trim_end(), Some(comment)),
        None => (full_head.trim_end(), None),
    };
    let old_name = sig.name();
    let new_code = match sig {
        MemberSig::Method { .. } => {
            let Some(inner) = code.strip_suffix(')') else {
                return text.to_owned();
            };
            let Some(open) = matching_open(inner, b'(', b')') else {
                return text.to_owned();
            };
            let before = code[..open].trim_end();
            let Some(prefix) = before.strip_suffix(old_name) else {
                return text.to_owned();
            };
            let prefix = strip_override(prefix);
            format!("{prefix}{new_name}{}", &code[open..])
        }
        MemberSig::Property { .. } => {
            let (decl, expr_tail) = match code.split_once(" => ") {
                Some((decl, tail)) => (decl.trim_end(), Some(tail)),
                None => (code, None),
            };
            let Some(prefix) = decl.strip_suffix(old_name) else {
                return text.to_owned();
            };
            let prefix = strip_override(prefix);
            match expr_tail {
                Some(tail) => format!("{prefix}{new_name} => {tail}"),
                None => format!("{prefix}{new_name}"),
            }
        }
    };
    let new_head = match comment {
        Some(comment) => format!("{new_code} //{comment}"),
        None => new_code,
    };
    let mut out: String = lines[..first].concat();
    indent(&mut out, depth);
    out.push_str(&print::laid(&new_head, depth));
    out.push('\n');
    out.push_str(&lines[last + 1..].concat());
    out
}

/// Extracts the emitted C# signature and whether its name is already explicitly interface-qualified.
pub(super) fn emitted_sig(text: &str) -> Option<(MemberSig, bool)> {
    let lines: Vec<&str> = text.lines().collect();
    let first = lines.iter().position(|line| {
        let code = line.trim_start();
        !code.is_empty() && !code.starts_with("//")
    })?;
    let mut last = first;
    while lines[last].trim_end().ends_with(',') && last + 1 < lines.len() {
        last += 1;
    }
    let head = lines[first..=last]
        .iter()
        .map(|line| line.trim())
        .collect::<Vec<_>>()
        .join(" ");
    let mut head = head.split(" //").next().unwrap_or(&head).trim();
    loop {
        let stripped = [
            "public ",
            "internal ",
            "private ",
            "protected ",
            "static ",
            "virtual ",
            "override ",
            "async ",
            "unsafe ",
            "new ",
            "sealed ",
        ]
        .iter()
        .find_map(|kw| head.strip_prefix(kw));
        match stripped {
            Some(rest) => head = rest.trim_start(),
            None => break,
        }
    }
    if head.is_empty() || head.starts_with("this[") || head.contains(" this[") {
        return None;
    }
    let decl = head.split(" => ").next().unwrap_or(head).trim_end();
    if let Some(inner) = decl.strip_suffix(')') {
        let open = matching_open(inner, b'(', b')')?;
        let before = inner[..open].trim_end();
        let raw_name = trailing_member_name(before)?;
        let already_qualified = raw_name.contains('.');
        let base_name = raw_name.rsplit('.').next().unwrap_or(raw_name).to_owned();
        let params_text = inner[open + 1..].trim();
        let params = split_top_level(params_text, b',')
            .into_iter()
            .filter_map(|p| param_type_key(p.trim()).map(|t| normalize_type(&t)))
            .collect();
        return Some((
            MemberSig::Method {
                name: base_name,
                params,
            },
            already_qualified,
        ));
    }
    let raw_name = trailing_member_name(decl)?;
    let already_qualified = raw_name.contains('.');
    let base_name = raw_name.rsplit('.').next().unwrap_or(raw_name).to_owned();
    Some((MemberSig::Property { name: base_name }, already_qualified))
}

/// Extracts the trailing member name (including any generic interface prefix like `IDictionary<int, Cell>.CopyTo`) from `head`.
pub(super) fn trailing_member_name(head: &str) -> Option<&str> {
    let bytes = head.as_bytes();
    let mut angle = 0usize;
    let mut start = 0usize;
    for i in (0..bytes.len()).rev() {
        match bytes[i] {
            b'>' => angle += 1,
            b'<' => angle = angle.saturating_sub(1),
            b' ' | b'\t' if angle == 0 => {
                start = i + 1;
                break;
            }
            _ => {}
        }
    }
    let name = &head[start..];
    (!name.is_empty()).then_some(name)
}

/// Finds the byte index of the opening delimiter matching a closing delimiter that was stripped from the end of `text`.
pub(super) fn matching_open(text: &str, open: u8, close: u8) -> Option<usize> {
    let mut depth = 0usize;
    for (i, b) in text.bytes().enumerate().rev() {
        if b == close {
            depth += 1;
        } else if b == open {
            if depth == 0 {
                return Some(i);
            }
            depth -= 1;
        }
    }
    None
}

/// Splits `text` on `sep` at angle/paren/bracket depth 0.
pub(super) fn split_top_level(text: &str, sep: u8) -> Vec<&str> {
    if text.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    for (i, b) in text.bytes().enumerate() {
        match b {
            b'(' | b'[' | b'<' => depth += 1,
            b')' | b']' | b'>' => depth = depth.saturating_sub(1),
            b if b == sep && depth == 0 => {
                out.push(&text[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(&text[start..]);
    out
}

/// Strips the parameter's variable name from one C# parameter declaration, returning its normalized type + ref/out modifier.
pub(super) fn param_type_key(param: &str) -> Option<String> {
    if param.is_empty() {
        return None;
    }
    let bytes = param.as_bytes();
    let mut depth = 0usize;
    let mut split = None;
    for i in (0..bytes.len()).rev() {
        match bytes[i] {
            b')' | b']' | b'>' => depth += 1,
            b'(' | b'[' | b'<' => depth = depth.saturating_sub(1),
            b' ' | b'\t' if depth == 0 => {
                split = Some(i);
                break;
            }
            _ => {}
        }
    }
    let ty = match split {
        Some(at) => param[..at].trim(),
        None => param,
    };
    let normalized = ty.split_whitespace().collect::<Vec<_>>().join(" ");
    (!normalized.is_empty()).then_some(normalized)
}
