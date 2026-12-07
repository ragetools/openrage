//! A widget of `src/ui` is handed its English through `tr!`, never as a literal: a literal is
//! drawn in English whatever the language in use.

use std::collections::BTreeSet;
use std::path::Path;

use or_test_support::rust_files;

/// The files that still hand a widget a literal, each with why.
const ALLOWED: &[(&str, &str)] = &[
    (
        "src/ui/panels/hierarchy/ypt/menus.rs",
        "the particle editor, which Interface_Languages.md keeps English",
    ),
    (
        "src/ui/panels/inspector/ypt/mod.rs",
        "the particle editor, which Interface_Languages.md keeps English",
    ),
    (
        "src/ui/panels/inspector/ypt/model.rs",
        "the particle editor, which Interface_Languages.md keeps English",
    ),
];

fn repo_root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn is_test_file(rel: &str) -> bool {
    rel.contains("/tests/") || rel.ends_with("/tests.rs") || rel.ends_with("_tests.rs")
}

/// `text` up to its `#[cfg(test)]` module, which ends a file by convention.
fn before_tests(text: &str) -> &str {
    static TESTS: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"#\[cfg\(test\)\]\s*(?:pub(?:\([^)]*\))?\s+)?mod\s")
            .expect("the pattern compiles")
    });
    TESTS.find(text).map_or(text, |m| &text[..m.start()])
}

/// Whether `literal` is words a person reads rather than a value: it starts with a capital and
/// holds a small letter, and is not one word with a capital inside it (`InstanceList`, `LOD`),
/// which is an engine name.
fn is_words(literal: &str) -> bool {
    let mut chars = literal.chars();
    let starts = chars.next().is_some_and(|c| c.is_ascii_uppercase());
    let rest = chars.as_str();
    let one_name = !literal.contains(char::is_whitespace) && rest.contains(char::is_uppercase);
    starts && literal.contains(char::is_lowercase) && !one_name
}

/// Each literal in `text` that is words and is handed straight to a widget that draws it.
fn literals(text: &str) -> Vec<String> {
    static CALL: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(
            r#"(?s)\b(?:label|button|small_button|on_hover_text|heading|checkbox|selectable_label|row|empty)\(\s*(?:[^()"]*?,\s*)?"((?:[^"\\]|\\.)*)""#,
        )
        .expect("the pattern compiles")
    });
    (CALL.captures_iter(before_tests(text)))
        .map(|c| c[1].to_string())
        .filter(|literal| is_words(literal))
        .collect()
}

/// Every non-test file of `src/ui` that hands a widget words as a literal, with the first of them.
fn offenders() -> Vec<(String, String)> {
    let mut found = Vec::new();
    for path in rust_files(&repo_root().join("src/ui")) {
        let rel = (path.strip_prefix(repo_root()).unwrap_or(&path))
            .to_string_lossy()
            .replace('\\', "/");
        if is_test_file(&rel) {
            continue;
        }
        let text = std::fs::read_to_string(&path).expect("a source file reads");
        if let Some(first) = literals(&text).into_iter().next() {
            found.push((rel, first));
        }
    }
    found
}

#[test]
fn no_ui_file_hands_a_widget_english_without_tr() {
    let found = offenders();
    let joined: Vec<String> = (found.iter())
        .filter(|(rel, _)| !ALLOWED.iter().any(|(a, _)| a == rel))
        .map(|(rel, first)| format!("{rel}: {first:?}"))
        .collect();
    assert!(
        joined.is_empty(),
        "these hand a widget English that no language can replace; wrap it in `tr!` and give it \
         an entry in every catalog:\n{}",
        joined.join("\n")
    );
    let listed: BTreeSet<&str> = found.iter().map(|(rel, _)| rel.as_str()).collect();
    let stale: Vec<&str> = (ALLOWED.iter())
        .map(|(rel, _)| *rel)
        .filter(|rel| !listed.contains(rel))
        .collect();
    assert!(
        stale.is_empty(),
        "these no longer hand a widget a literal; take them off `ALLOWED`:\n{}",
        stale.join("\n")
    );
}

#[test]
fn the_scan_finds_a_literal_a_widget_is_handed() {
    let text = "ui.label(\"Frame time\");\n\
                row(\n    ui,\n    \"Vertex count\",\n    &n.to_string(),\n);\n\
                ui.checkbox(&mut on, \"Sky\").on_hover_text(\"Draw the sky\");\n\
                ui.label(tr!(\"Frame time\"));\n\
                row(ui, tr!(\"Name\"), &name);\n\
                row(ui, \"InstanceList\", &n);\n\
                row(ui, \"X\", &x);\n\
                row(ui, \"LOD\", &lod);\n\
                ui.label(\"x \");\n\
                ui.label(\"Two \\\n     lines\");\n\
                #[cfg(test)]\nmod tests {\n    fn t() { ui.label(\"In a test\"); }\n}\n";
    assert_eq!(
        literals(text),
        [
            "Frame time",
            "Vertex count",
            "Sky",
            "Draw the sky",
            "Two \\\n     lines"
        ]
    );
}
