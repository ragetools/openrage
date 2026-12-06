//! A Mutex whose holder panicked is taken back through `crate::state::jobs::lock`, never by an
//! `unwrap_or_else` on its `lock()` written out at the call: the one helper is the protocol.
//!
//! ⚠ An `RwLock`'s `read()` and `write()` are left alone: the helper takes a `Mutex`.

use std::path::{Path, PathBuf};

use super::story_imports::walk;

/// The file that defines the helper, where the inline form is the helper's body.
const THE_HELPER: &str = "state/jobs.rs";

/// Each line of `text` where a `.lock()` is followed by `.unwrap_or_else(`, wrapped or not.
fn inline_recoveries(text: &str) -> Vec<usize> {
    let mut found = Vec::new();
    for (at, _) in text.match_indices(".lock()") {
        let after = text[at + ".lock()".len()..].trim_start();
        if after.starts_with(".unwrap_or_else(") {
            found.push(text[..at].lines().count().max(1));
        }
    }
    found
}

#[test]
fn every_poisoned_mutex_is_taken_back_through_the_one_helper() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files: Vec<PathBuf> = Vec::new();
    walk(&src, &mut files);
    files.sort();
    let mut refused = Vec::new();
    for path in files {
        let rel = path.strip_prefix(&src).unwrap_or(&path);
        let rel = rel.to_string_lossy().replace('\\', "/");
        if rel == THE_HELPER {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{rel}: {e}"));
        refused.extend((inline_recoveries(&text).into_iter()).map(|line| format!("{rel}:{line}")));
    }
    assert!(
        refused.is_empty(),
        "a Mutex is taken back inline; call `crate::state::jobs::lock(&cell)` instead:\n{}",
        refused.join("\n")
    );
}

#[test]
fn the_inline_form_is_found_on_one_line_and_wrapped() {
    // ⚠ Spelled with `LOCK` so this file holds no inline form of its own.
    let text = "let a = m.LOCK.unwrap_or_else(|p| p.into_inner());\n\
                let b = self\n    .slot\n    .LOCK\n    .unwrap_or_else(PoisonError::into_inner);\n\
                let c = jobs::lock(&m);\n\
                let d = rw.read().unwrap_or_else(PoisonError::into_inner);\n"
        .replace("LOCK", "lock()");
    assert_eq!(inline_recoveries(&text), [1, 4]);
}
