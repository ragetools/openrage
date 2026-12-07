//! `src/state/mod.rs` brings in no module by a shorter path and renames nothing it imports: a
//! caller names a state module by the folder it lives in, so a flat spelling cannot come back.

use std::path::{Path, PathBuf};

fn src_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src")
}

/// Each top-level `use` statement of `text`, comments dropped, from `use` to its `;`.
fn use_statements(text: &str) -> Vec<String> {
    let code: Vec<&str> = (text.lines())
        .map(|line| line.split_once("//").map_or(line, |(code, _)| code))
        .collect();
    let mut found = Vec::new();
    let mut lines = code.iter();
    while let Some(line) = lines.next() {
        let visible = line
            .strip_prefix("pub")
            .map(|rest| match rest.strip_prefix('(') {
                Some(scoped) => scoped.split_once(')').map_or("", |(_, after)| after),
                None => rest,
            });
        let Some(tree) = visible.unwrap_or(line).trim_start().strip_prefix("use ") else {
            continue;
        };
        if line.starts_with(char::is_whitespace) {
            continue;
        }
        let mut statement = tree.to_string();
        while !statement.contains(';') {
            let Some(next) = lines.next() else { break };
            statement.push(' ');
            statement.push_str(next);
        }
        let statement = statement.split(';').next().unwrap_or("");
        found.push(statement.split_whitespace().collect::<Vec<_>>().join(" "));
    }
    found
}

/// The leaves of a use tree: each imported path with the name it is bound to, if renamed.
fn leaves(prefix: &str, tree: &str, out: &mut Vec<(String, Option<String>)>) {
    let tree = tree.trim();
    if let Some(open) = tree.find('{') {
        let head = tree[..open].trim_end_matches("::");
        let inner = &tree[open + 1..tree.rfind('}').unwrap_or(tree.len())];
        let joined = join(prefix, head);
        let (mut depth, mut start) = (0, 0);
        for (i, c) in inner.char_indices() {
            match c {
                '{' => depth += 1,
                '}' => depth -= 1,
                ',' if depth == 0 => {
                    leaves(&joined, &inner[start..i], out);
                    start = i + 1;
                }
                _ => {}
            }
        }
        leaves(&joined, &inner[start..], out);
    } else if !tree.is_empty() {
        let (path, renamed) = match tree.split_once(" as ") {
            Some((path, name)) => (path.trim(), Some(name.trim().to_string())),
            None => (tree, None),
        };
        out.push((join(prefix, path), renamed));
    }
}

fn join(prefix: &str, path: &str) -> String {
    match (prefix.is_empty(), path.is_empty()) {
        (true, _) => path.to_string(),
        (_, true) => prefix.to_string(),
        _ => format!("{prefix}::{path}"),
    }
}

/// Whether `path`, read from `src/state/mod.rs`, names a module of this crate.
fn names_a_module(path: &str) -> bool {
    let segments: Vec<&str> = path.split("::").filter(|s| *s != "self").collect();
    let (root, segments) = match segments.split_first() {
        Some((&"crate", rest)) => (src_root(), rest),
        _ => (src_root().join("state"), &segments[..]),
    };
    if segments.is_empty() || path.ends_with("::self") {
        return true;
    }
    let dir = segments.iter().fold(root, |dir, s| dir.join(s));
    dir.with_extension("rs").is_file() || dir.join("mod.rs").is_file()
}

fn refusals(text: &str) -> Vec<String> {
    let mut refused = Vec::new();
    for statement in use_statements(text) {
        let mut found = Vec::new();
        leaves("", &statement, &mut found);
        for (path, renamed) in found {
            if let Some(name) = renamed.filter(|name| name != "_") {
                refused.push(format!("`{path}` is renamed `{name}`"));
            } else if names_a_module(&path) {
                refused.push(format!("`{path}` is a module brought in by a shorter path"));
            }
        }
    }
    refused
}

#[test]
fn the_state_root_imports_no_module_and_renames_nothing() {
    let path = src_root().join("state/mod.rs");
    let text = std::fs::read_to_string(&path).expect("src/state/mod.rs reads");
    let refused = refusals(&text);
    assert!(
        refused.is_empty(),
        "src/state/mod.rs imports by another name; callers name the module by its path \
         (crate::state::gta6::anim::gta6_face), with no alias left at the old one:\n  {}",
        refused.join("\n  "),
    );
}

#[test]
fn a_module_alias_and_a_rename_are_both_refused() {
    let text = "pub(crate) use gta6::anim::gta6_face;\n\
                pub use rpf::{rpf9_scan, rpf_node::RpfSessionNode};\n\
                pub use gta6::world::gta6_world_fits::{Fit as WorldFit, WorldFits};\n\
                pub use toasts::{ToastType, Toasts};\n";
    assert_eq!(
        refusals(text),
        [
            "`gta6::anim::gta6_face` is a module brought in by a shorter path",
            "`rpf::rpf9_scan` is a module brought in by a shorter path",
            "`gta6::world::gta6_world_fits::Fit` is renamed `WorldFit`",
        ],
    );
}

#[test]
fn the_world_gta5_root_imports_no_module_by_a_shorter_path() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("crates/domain/or-world-gta5/src");
    let text = std::fs::read_to_string(root.join("lib.rs")).expect("or-world-gta5's lib.rs reads");
    let mut refused = Vec::new();
    for statement in use_statements(&text) {
        let mut found = Vec::new();
        leaves("", &statement, &mut found);
        for (path, _) in found {
            let dir =
                (path.split("::").filter(|s| *s != "crate")).fold(root.clone(), |d, s| d.join(s));
            if dir.with_extension("rs").is_file() || dir.join("mod.rs").is_file() {
                refused.push(path);
            }
        }
    }
    assert!(
        refused.is_empty(),
        "or-world-gta5's root brings in modules by a shorter path; callers name the folder \
         (or_world_gta5::archetypes::catalogue):\n  {}",
        refused.join("\n  "),
    );
}
