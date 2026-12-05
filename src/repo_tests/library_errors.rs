//! A public function of a library crate that declares a `thiserror` error returns a typed error,
//! never a `String`: a caller can match the one and only print the other.

use std::collections::BTreeSet;
use std::path::Path;

use or_test_support::rust_files;

/// The library crates held to it; each declares its own error enum.
const ROOTS: &[&str] = &[
    "crates/io/or-io/src",
    "crates/title/or-title/src",
    "crates/runtime/or-renderer/src",
];

/// The functions that still return a `String` error, by file and name, each with why.
const ALLOWED: &[(&str, &str, &str)] = &[
    (
        "crates/io/or-io/src/container/rpf/rpf9/gta6_query.rs",
        "parse_kind",
        "parses a command-line argument into the refusal its user reads",
    ),
    (
        "crates/io/or-io/src/gta5/script/printed.rs",
        "listing",
        "builds the text `script disasm` prints",
    ),
    (
        "crates/io/or-io/src/gta5/script/printed.rs",
        "source",
        "builds the text `script decompile` prints",
    ),
    (
        "crates/title/or-title/src/dlc/folder.rs",
        "dlc_pack_of_folder",
        "cannot fail and should return the spec, but or-cli's GTA VI pack writer still applies `?` to it",
    ),
    (
        "crates/title/or-title/src/gta6_cutscenes.rs",
        "read_scene",
        "or-cli's GTA VI cutscene command still applies `?` to it",
    ),
    (
        "crates/title/or-title/src/gta6_cutscenes.rs",
        "read_clips",
        "returned beside `read_scene`, so the two move together",
    ),
    (
        "crates/runtime/or-renderer/src/viewport/game_frame.rs",
        "prepare_deferred",
        "the shader tool, the app and the renderer's own tests take its `String`",
    ),
];

fn repo_root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn is_test_file(rel: &str) -> bool {
    rel.contains("/tests/") || rel.ends_with("/tests.rs") || rel.ends_with("_tests.rs")
}

/// The name of each `pub fn` in `text` whose return type is a `Result` with a `String` error.
fn string_error_fns(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    for (at, _) in text.match_indices("pub fn ") {
        let line_start = text[..at].rfind('\n').map_or(0, |i| i + 1);
        if !text[line_start..at].trim().is_empty() {
            continue;
        }
        let rest = &text[at + "pub fn ".len()..];
        let name: String = (rest.chars())
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        let end = rest.find(['{', ';']).unwrap_or(rest.len());
        let signature: String = rest[..end].split_whitespace().collect::<Vec<_>>().join(" ");
        let Some((_, returned)) = signature.rsplit_once("->") else {
            continue;
        };
        let returned = returned.split(" where ").next().unwrap_or("").trim();
        let returned = returned.replace(' ', "").replace(",>", ">");
        if returned.starts_with("Result<") && returned.ends_with(",String>") {
            found.push(name);
        }
    }
    found
}

#[test]
fn no_library_function_returns_a_string_error() {
    let mut seen = BTreeSet::new();
    let mut offenders = Vec::new();
    for root in ROOTS {
        for path in rust_files(&repo_root().join(root)) {
            let rel = (path.strip_prefix(repo_root()).unwrap_or(&path))
                .to_string_lossy()
                .replace('\\', "/");
            if is_test_file(&rel) {
                continue;
            }
            let text = std::fs::read_to_string(&path).expect("a source file reads");
            for name in string_error_fns(&text) {
                match ALLOWED.iter().any(|(f, n, _)| *f == rel && *n == name) {
                    true => {
                        seen.insert((rel.clone(), name));
                    }
                    false => offenders.push(format!("{rel}: {name}")),
                }
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "these return `Result<_, String>` from a crate with its own error type; return that \
         error instead:\n{}",
        offenders.join("\n")
    );
    let stale: Vec<_> = (ALLOWED.iter())
        .filter(|(f, n, _)| !seen.contains(&(f.to_string(), n.to_string())))
        .map(|(f, n, _)| format!("{f}: {n}"))
        .collect();
    assert!(
        stale.is_empty(),
        "these no longer return a `String` error; take them off `ALLOWED`:\n{}",
        stale.join("\n")
    );
}

#[test]
fn the_scan_finds_a_string_error_across_lines() {
    let text = "/// pub fn doc() -> Result<(), String> {}\n\
                pub fn one() -> Result<(), String> {}\n\
                    pub fn two(\n        a: u8,\n    ) -> Result<\n        Vec<u8>,\n        String,\n    > {}\n\
                pub fn typed() -> Result<String, Error> {}\n\
                pub(crate) fn private() -> Result<(), String> {}\n";
    assert_eq!(string_error_fns(text), ["one", "two"]);
}
