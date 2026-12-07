//! A public function of a library crate returns a typed error, never a `String`: a caller can
//! match the one and only print the other.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use or_test_support::rust_files;

/// The crates under `crates/` that are not held to it, each with why; every other crate is.
const EXEMPT: &[(&str, &str)] = &[
    (
        "crates/tools/or-cli",
        "a command line, whose errors are the sentences it prints",
    ),
    (
        "crates/tools/or-shader-tool",
        "a developer tool, whose errors are the lines it prints",
    ),
    (
        "crates/tools/or-loader",
        "the loader injected into the game, whose errors are the lines its log writes",
    ),
    (
        "crates/tools/xtask",
        "the repository's own tasks, which print what failed",
    ),
    (
        "crates/foundation/or-test-support",
        "test support, whose errors are the messages a failing test prints",
    ),
    (
        "crates/io/or-gta6-script",
        "another session is changing it; it joins once that work lands",
    ),
];

/// The `src` of every crate under `crates/` that `EXEMPT` does not name.
fn roots() -> Vec<PathBuf> {
    let dirs = |dir: &Path| -> Vec<PathBuf> {
        let mut found: Vec<PathBuf> = (std::fs::read_dir(dir).into_iter().flatten().flatten())
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        found.sort();
        found
    };
    let mut roots = Vec::new();
    for layer in dirs(&repo_root().join("crates")) {
        for krate in dirs(&layer) {
            let rel = (krate.strip_prefix(repo_root()).unwrap_or(&krate))
                .to_string_lossy()
                .replace('\\', "/");
            if krate.join("Cargo.toml").is_file() && !EXEMPT.iter().any(|(e, _)| *e == rel) {
                roots.push(krate.join("src"));
            }
        }
    }
    roots
}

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
        "crates/domain/or-world/src/kit.rs",
        "check",
        "a conformance kit's verdict: the `Err` is why a rule does not hold, which a test prints",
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
        let mut depth = 0i32;
        let end = (rest.char_indices())
            .find(|&(_, c)| {
                match c {
                    '(' | '[' => depth += 1,
                    ')' | ']' => depth -= 1,
                    _ => {}
                }
                depth == 0 && matches!(c, '{' | ';')
            })
            .map_or(rest.len(), |(at, _)| at);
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
    for root in roots() {
        for path in rust_files(&root) {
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
                pub fn three(a: [u8; 2]) -> Result<(), String> {}\n\
                pub fn typed() -> Result<String, Error> {}\n\
                pub(crate) fn private() -> Result<(), String> {}\n";
    assert_eq!(string_error_fns(text), ["one", "two", "three"]);
}

#[test]
fn every_crate_but_the_exempt_is_held() {
    let held: Vec<String> = (roots().iter())
        .map(|r| r.to_string_lossy().replace('\\', "/"))
        .collect();
    for krate in [
        "crates/io/or-io/src",
        "crates/io/or-kraken/src",
        "crates/domain/or-world/src",
    ] {
        assert!(
            held.iter().any(|r| r.ends_with(krate)),
            "{krate} is not held"
        );
    }
    for (krate, _) in EXEMPT {
        assert!(
            repo_root().join(krate).join("Cargo.toml").is_file(),
            "{krate} is exempt and is no crate; take it off `EXEMPT`"
        );
        assert!(!held.iter().any(|r| r.ends_with(&format!("{krate}/src"))));
    }
}
