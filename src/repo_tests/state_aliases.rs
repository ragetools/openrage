//! The root of each listed module tree brings in no module by a shorter path and renames nothing
//! it imports: a caller names a module by the folder it lives in, so a flat spelling cannot come back.
//! No file under `src/ui/` republishes a state path, renamed or not.

use std::path::Path;

/// The roots held to this, from the repository root; a crate's root is its `src/lib.rs`.
const ROOTS: &[&str] = &[
    "src/state/mod.rs",
    "crates/domain/or-wardrobe/src/lib.rs",
    "crates/domain/or-world-gta5/src/lib.rs",
];

fn repository() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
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

/// Whether `path`, read from the root file whose folder is `dir`, names a module of its crate.
fn names_a_module(dir: &Path, path: &str) -> bool {
    let segments: Vec<&str> = path.split("::").filter(|s| *s != "self").collect();
    let src = (dir.ancestors())
        .find(|a| a.file_name().is_some_and(|n| n == "src"))
        .unwrap_or(dir);
    let (root, segments) = match segments.split_first() {
        Some((&"crate", rest)) => (src.to_path_buf(), rest),
        _ => (dir.to_path_buf(), &segments[..]),
    };
    if segments.is_empty() || path.ends_with("::self") {
        return true;
    }
    let Some((last, folders)) = segments.split_last() else {
        return true;
    };
    let parent = folders.iter().fold(root, |dir, s| dir.join(s));
    holds(&parent, &format!("{last}.rs"))
        || (holds(&parent, last) && parent.join(last).join("mod.rs").is_file())
}

/// Whether `dir` holds an entry named exactly `name`: on a file system that ignores case, `model/Wardrobe.rs` is a file.
fn holds(dir: &Path, name: &str) -> bool {
    std::fs::read_dir(dir).is_ok_and(|entries| entries.flatten().any(|e| e.file_name() == name))
}

fn refusals(dir: &Path, text: &str) -> Vec<String> {
    let mut refused = Vec::new();
    for statement in use_statements(text) {
        let mut found = Vec::new();
        leaves("", &statement, &mut found);
        for (path, renamed) in found {
            if let Some(name) = renamed.filter(|name| name != "_") {
                refused.push(format!("`{path}` is renamed `{name}`"));
            } else if names_a_module(dir, &path) {
                refused.push(format!("`{path}` is a module brought in by a shorter path"));
            }
        }
    }
    refused
}

#[test]
fn each_listed_root_imports_no_module_and_renames_nothing() {
    let mut refused = Vec::new();
    for root in ROOTS {
        let path = repository().join(root);
        let text = std::fs::read_to_string(&path).expect("a listed root reads");
        let dir = path.parent().expect("a root file is in a folder");
        refused.extend((refusals(dir, &text).into_iter()).map(|r| format!("{root}: {r}")));
    }
    assert!(
        refused.is_empty(),
        "a root imports by another name; callers name the module by its path \
         (crate::state::gta6::anim::face, or_wardrobe::ops::edit), with no alias left at the old one:\n  {}",
        refused.join("\n  "),
    );
}

#[test]
fn a_module_alias_and_a_rename_are_both_refused() {
    let text = "pub(crate) use gta6::anim::face;\n\
                pub use rpf::{rpf9_scan, node::RpfSessionNode};\n\
                pub use gta6::world::world_fits::{Fit as WorldFit, WorldFits};\n\
                pub use toasts::{ToastType, Toasts};\n";
    assert_eq!(
        refusals(&repository().join("src/state"), text),
        [
            "`gta6::anim::face` is a module brought in by a shorter path",
            "`rpf::rpf9_scan` is a module brought in by a shorter path",
            "`gta6::world::world_fits::Fit` is renamed `WorldFit`",
        ],
    );
}

/// Each `pub use crate::state::…` statement of `text`, at any visibility above private.
fn state_exports(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut lines = text.lines().map(str::trim_start);
    while let Some(line) = lines.next() {
        let Some(rest) = line.strip_prefix("pub") else {
            continue;
        };
        let rest = match rest.strip_prefix('(') {
            Some(scoped) => scoped.split_once(')').map_or("", |(_, after)| after),
            None => rest,
        };
        if !rest.trim_start().starts_with("use crate::state") {
            continue;
        }
        let mut statement = line.to_string();
        while !statement.contains(';') {
            let Some(next) = lines.next() else { break };
            statement.push(' ');
            statement.push_str(next);
        }
        found.push(statement.split_whitespace().collect::<Vec<_>>().join(" "));
    }
    found
}

#[test]
fn no_ui_file_republishes_a_state_path() {
    let mut files = Vec::new();
    super::story_imports::walk(&repository().join("src/ui"), &mut files);
    files.sort();
    let mut refused = Vec::new();
    for file in files {
        let text = std::fs::read_to_string(&file).expect("a ui file reads");
        let rel = file
            .strip_prefix(repository())
            .unwrap_or(&file)
            .display()
            .to_string();
        refused.extend((state_exports(&text).into_iter()).map(|s| format!("{rel}: `{s}`")));
    }
    assert!(
        refused.is_empty(),
        "a ui file gives a state path a second spelling; callers name it under crate::state and the ui file imports it privately:\n  {}",
        refused.join("\n  "),
    );
}

#[test]
fn a_published_state_path_is_refused_renamed_or_not_and_a_private_one_is_not() {
    let text = "pub use crate::state::panel_ids as ids;\n\
                use crate::state::panel_ids as ids;\n\
                pub(crate) use crate::state::{\n    a::B as C,\n};\n\
                pub use crate::state::Workspace;\n";
    assert_eq!(
        state_exports(text),
        [
            "pub use crate::state::panel_ids as ids;",
            "pub(crate) use crate::state::{ a::B as C, };",
            "pub use crate::state::Workspace;",
        ],
    );
}
