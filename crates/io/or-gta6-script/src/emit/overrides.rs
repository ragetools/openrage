//! Whether an emitted member's `override` is one C# accepts, read from the members the file writes.

use super::*;

/// Virtual dispatch modifier on an emitted class member.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum MemberDispatch {
    Virtual,
    Override,
    Plain,
}

/// Full C# signature of an emitted member including its return type, for `override` matching (`CS0115`/`CS0508`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum OverrideSig {
    Method {
        ret: String,
        name: String,
        params: Vec<String>,
    },
    Property {
        ret: String,
        name: String,
    },
    Indexer {
        ret: String,
        params: Vec<String>,
    },
}

/// Name + parameter identity of an emitted member (without return type), for detecting non-virtual hiding (`CS0506`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum MemberKey {
    Method { name: String, params: Vec<String> },
    Property { name: String },
    Indexer { params: Vec<String> },
}

impl OverrideSig {
    pub(super) fn member_key(&self) -> MemberKey {
        match self {
            OverrideSig::Method { name, params, .. } => MemberKey::Method {
                name: name.clone(),
                params: params.clone(),
            },
            OverrideSig::Property { name, .. } => MemberKey::Property { name: name.clone() },
            OverrideSig::Indexer { params, .. } => MemberKey::Indexer {
                params: params.clone(),
            },
        }
    }
}

/// Normalizes a C# type string (including optional `ref`/`out`/`in`/`params` prefix) so BCL aliases compare equal to keywords.
pub(super) fn normalize_type(ty: &str) -> String {
    let compact = ty.split_whitespace().collect::<Vec<_>>().join(" ");
    for prefix in ["ref ", "out ", "in ", "params "] {
        if let Some(rest) = compact.strip_prefix(prefix) {
            return format!("{prefix}{}", normalize_type(rest));
        }
    }
    match compact.as_str() {
        "System.Object" => "object".to_owned(),
        "System.String" => "string".to_owned(),
        "System.Boolean" => "bool".to_owned(),
        "System.Int32" => "int".to_owned(),
        "System.UInt32" => "uint".to_owned(),
        "System.Int64" => "long".to_owned(),
        "System.UInt64" => "ulong".to_owned(),
        "System.Single" => "float".to_owned(),
        "System.Double" => "double".to_owned(),
        "System.Byte" => "byte".to_owned(),
        "System.SByte" => "sbyte".to_owned(),
        "System.Int16" => "short".to_owned(),
        "System.UInt16" => "ushort".to_owned(),
        "System.Void" => "void".to_owned(),
        _ => compact,
    }
}

/// Parses an emitted member's virtual/override modifier and full signature (with return type).
pub(super) fn parse_override_info(text: &str) -> Option<ParsedOverrideInfo> {
    let lines: Vec<&str> = text.lines().collect();
    let first = lines.iter().position(|line| {
        let code = line.trim_start();
        !code.is_empty() && !code.starts_with("//")
    })?;
    let mut last = first;
    while lines[last].trim_end().ends_with([',', '(']) && last + 1 < lines.len() {
        last += 1;
    }
    let head = join_laid(&lines[first..=last]);
    let mut head = head.split(" //").next().unwrap_or(&head).trim();
    let mut is_static = false;
    let mut dispatch = MemberDispatch::Plain;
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
        .find_map(|kw| head.strip_prefix(kw).map(|rest| (*kw, rest)));
        match stripped {
            Some((kw, rest)) => {
                if kw == "static " {
                    is_static = true;
                } else if kw == "virtual " {
                    dispatch = MemberDispatch::Virtual;
                } else if kw == "override " {
                    dispatch = MemberDispatch::Override;
                }
                head = rest.trim_start();
            }
            None => break,
        }
    }
    if head.is_empty() {
        return None;
    }
    let decl = head.split(" => ").next().unwrap_or(head).trim_end();
    if let Some(inner) = decl.strip_suffix(']') {
        let open = matching_open(inner, b'[', b']')?;
        let before = inner[..open].trim_end();
        let raw_name = trailing_member_name(before)?;
        if raw_name != "this" && !raw_name.ends_with(".this") {
            return None;
        }
        let ret = normalize_type(before[..before.len() - raw_name.len()].trim());
        if ret.is_empty() {
            return None;
        }
        let already_qualified = raw_name.contains('.');
        let params_text = inner[open + 1..].trim();
        let params = split_top_level(params_text, b',')
            .into_iter()
            .filter_map(|p| param_type_key(p.trim()).map(|t| normalize_type(&t)))
            .collect();
        return Some(ParsedOverrideInfo {
            is_static,
            already_qualified,
            dispatch,
            sig: OverrideSig::Indexer { ret, params },
        });
    }
    if let Some(inner) = decl.strip_suffix(')') {
        let open = matching_open(inner, b'(', b')')?;
        let before = inner[..open].trim_end();
        let raw_name = trailing_member_name(before)?;
        let ret = normalize_type(before[..before.len() - raw_name.len()].trim());
        if ret.is_empty() {
            return None;
        }
        let already_qualified = raw_name.contains('.');
        let base_name = raw_name.rsplit('.').next().unwrap_or(raw_name).to_owned();
        let params_text = inner[open + 1..].trim();
        let params = split_top_level(params_text, b',')
            .into_iter()
            .filter_map(|p| param_type_key(p.trim()).map(|t| normalize_type(&t)))
            .collect();
        return Some(ParsedOverrideInfo {
            is_static,
            already_qualified,
            dispatch,
            sig: OverrideSig::Method {
                ret,
                name: base_name,
                params,
            },
        });
    }
    let raw_name = trailing_member_name(decl)?;
    let ret = normalize_type(decl[..decl.len() - raw_name.len()].trim());
    if ret.is_empty() {
        return None;
    }
    let already_qualified = raw_name.contains('.');
    let base_name = raw_name.rsplit('.').next().unwrap_or(raw_name).to_owned();
    Some(ParsedOverrideInfo {
        is_static,
        already_qualified,
        dispatch,
        sig: OverrideSig::Property {
            ret,
            name: base_name,
        },
    })
}

/// Whether `display` names a terminal BCL root base with no user virtual members beyond `System.Object`.
fn is_bcl_root_base(display: &str) -> bool {
    matches!(
        display,
        "object"
            | "System.Object"
            | "System.ValueType"
            | "System.MulticastDelegate"
            | "System.Delegate"
            | "System.Enum"
            | "ScriptDelegate"
    )
}

/// Whether `sig` matches one of `System.Object`'s overridable virtual methods.
fn is_object_virtual(sig: &OverrideSig) -> bool {
    match sig {
        OverrideSig::Method { ret, name, params } => match name.as_str() {
            "ToString" => params.is_empty() && ret == "string",
            "GetHashCode" => params.is_empty() && ret == "int",
            "Equals" => params.len() == 1 && params[0] == "object" && ret == "bool",
            "Finalize" => params.is_empty() && ret == "void",
            _ => false,
        },
        OverrideSig::Property { .. } | OverrideSig::Indexer { .. } => false,
    }
}

/// Whether `override` on `sig` in `owner` is valid (or plausibly valid on an external cross-file base).
///
/// Returns `false` only when we have proof that the base chain terminates at a struct, interface,
/// `object`/BCL root, or same-file classes with no matching `virtual` member.
pub(super) fn valid_override(
    owner: TypeKey,
    sig: &OverrideSig,
    classes: &BTreeMap<TypeKey, EmittedClassInfo>,
    cx: &Context<'_>,
) -> bool {
    let Some(me) = classes.get(&owner) else {
        return true;
    };
    if matches!(me.kind, ClassKind::Struct | ClassKind::Enum) {
        return is_object_virtual(sig);
    }
    if me.kind == ClassKind::Interface {
        return false;
    }
    let key = sig.member_key();
    let mut visited = BTreeSet::from([owner]);
    let mut cur = me.base;
    for _ in 0..64 {
        let Some(base_key) = cur else {
            return is_object_virtual(sig);
        };
        if !visited.insert(base_key) {
            return false;
        }
        if let Some(base_info) = classes.get(&base_key) {
            if matches!(
                base_info.kind,
                ClassKind::Struct | ClassKind::Enum | ClassKind::Interface
            ) {
                return false;
            }
            if base_info.virtual_sigs.contains(sig) {
                return true;
            }
            if base_info.hiding_sigs.contains(&key) {
                return false;
            }
            cur = base_info.base;
            continue;
        }
        let display = types::display(cx.project, cx.names, base_key);
        if is_bcl_root_base(&display) {
            return is_object_virtual(sig);
        }
        if let Some(facts) = cx.project.types.get(&base_key) {
            if facts.is_value() {
                return false;
            }
            if facts.base.is_none() && facts.flags & 0x2_0000 != 0 {
                return false;
            }
        }
        // External / cross-file class whose members are not in this file: keep `override`.
        return true;
    }
    false
}

/// Strips `override ` from an emitted member's head and re-lays the head at `depth`.
pub(super) fn strip_override_from_member(text: &str, depth: usize) -> String {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let Some(first) = lines.iter().position(|line| {
        let code = line.trim_start();
        !code.is_empty() && !code.starts_with("//")
    }) else {
        return text.to_owned();
    };
    let mut last = first;
    while lines[last].trim_end().ends_with([',', '(']) && last + 1 < lines.len() {
        last += 1;
    }
    let head_joined = join_laid(&lines[first..=last]);
    let stripped = strip_override(&head_joined);
    if stripped == head_joined {
        return text.to_owned();
    }
    let mut out: String = lines[..first].concat();
    indent(&mut out, depth);
    out.push_str(&print::laid(&stripped, depth));
    out.push('\n');
    out.push_str(&lines[last + 1..].concat());
    out
}
