//! Every function of `src/state` and `src/ui/commands` that puts bytes on disk is classified: in
//! `WRITES`, whose functions ask the edit gate, or in `EXEMPT`, with why it needs no gate.

use std::path::Path;

use crate::state::tests::support::write_gate::WRITES;

/// Functions that write and need no gate, as (file under `src/state`, function, why): each writes outside any install,
/// or is reached only after a function of `WRITES` asked.
const EXEMPT: &[(&str, &str, &str)] = &[
    ("batch.rs", "write", "one row of batch_export, which asks"),
    (
        "extract/job.rs",
        "run_extraction",
        "the worker of extract_rpf_nodes, which asks",
    ),
    (
        "overlay/copy.rs",
        "copy_into_place",
        "lands the overlay copy answer_overlay_copy asked for",
    ),
    (
        "overlay/copy.rs",
        "write_into_place",
        "lands the overlay copy refresh_overlay_copy asked for",
    ),
    (
        "overlay/copy.rs",
        "into_place",
        "the rename that lands an overlay copy already asked for",
    ),
    ("presets.rs", "save", "a preset in the configuration folder"),
    (
        "save_destination.rs",
        "restate_story_meta",
        "file 1 beside a save file 0 that save_entry_to asked for",
    ),
    (
        "save_destination.rs",
        "save_entry_loose",
        "the loose half of save_entry_to, which asks",
    ),
    (
        "save_destination.rs",
        "write_holder",
        "the archive half of save_entry_to, which asks",
    ),
    ("prefs/mod.rs", "save_prefs_to", "the preferences file"),
    (
        "prefs/mod.rs",
        "atomic_write",
        "the preferences file, through a temporary beside it",
    ),
    (
        "gta6/textures/gta6_texture_index.rs",
        "keep",
        "a cache in the configuration folder",
    ),
    (
        "gta6/bodies/gta6_resource.rs",
        "keep_effects",
        "a cache in the configuration folder",
    ),
    (
        "gta6/install/gta6_first_entry.rs",
        "copy_span",
        "one body of an extraction its caller asked for",
    ),
    (
        "gta6/install/gta6_first_entry.rs",
        "copy",
        "one body of an extraction its caller asked for",
    ),
    (
        "gta6/install/gta6_install_harvest.rs",
        "keep",
        "a cache in the configuration folder",
    ),
    (
        "gta6/install/gta6_key_words.rs",
        "keep",
        "a cache in the configuration folder",
    ),
    (
        "gta6/drawable/gta6_shaders/layer_index.rs",
        "keep",
        "a cache in the configuration folder",
    ),
    (
        "gta6/drawable/gta6_shaders/mod.rs",
        "keep_effect",
        "a cache in the configuration folder",
    ),
    (
        "gta6/drawable/gta6_shaders/ped_assets/mod.rs",
        "build",
        "a cache in the configuration folder",
    ),
    (
        "gta6/drawable/gta6_shaders/ped_assets/skin_tones.rs",
        "read",
        "a cache in the configuration folder",
    ),
    (
        "gta6/modding/mod_package_install/mod.rs",
        "keep_listed",
        "the list of installed packages, after the install's own question",
    ),
    (
        "gta6/world/gta6_world/fill.rs",
        "write",
        "a cache in the configuration folder",
    ),
    (
        "gta6/characters/mod.rs",
        "save_character_composition",
        "a composition in the configuration folder",
    ),
    (
        "file_index/kept.rs",
        "save",
        "a cache in the configuration folder",
    ),
    (
        "ttpf_document/calibration.rs",
        "decline",
        "a choice kept in the configuration folder",
    ),
    (
        "ttpf_document/mod.rs",
        "saved",
        "the worker of a document's save, which asks",
    ),
    (
        "plugins/install.rs",
        "install_into",
        "a plugin copied into the plugins folder",
    ),
    (
        "plugins/transaction.rs",
        "keep_what_a_step_wrote",
        "the copies a plugin step's Undo keeps",
    ),
    (
        "rpf/rpf9_kept.rs",
        "keep",
        "a cache in the configuration folder",
    ),
    (
        "rpf/rpf_tree.rs",
        "rpf_rename_node_inner",
        "the rename rpf_rename_node asked for",
    ),
    (
        "rpf/rpf_tree.rs",
        "rpf_move_node_inner",
        "the move rpf_move_nodes asked for",
    ),
    (
        "rpf/rpf_tree.rs",
        "add_file_to_row",
        "the add rpf_add_empty_file or rpf_import_file_to_folder asked for",
    ),
    (
        "rpf/rpf_undo.rs",
        "write",
        "an undo or redo that may_write asked for",
    ),
    (
        "rpf/rpf_undo.rs",
        "write_again",
        "an undo or redo that may_write asked for",
    ),
    (
        "rpf/rpf_archive_open/tree_verbs/in_place.rs",
        "write_in_place",
        "a GTA VI archive saved in place, which asks a question of its own",
    ),
    (
        "rpf/rpf9_scan/rpf9_table/gta6_archive_save/mod.rs",
        "ask_and_save_with",
        "reaches write_copy_on_worker, which asks",
    ),
    (
        "rpf/rpf9_scan/rpf9_table/gta6_archive_save/mod.rs",
        "save_into_archive_copy_with",
        "reaches write_copy_on_worker, which asks",
    ),
    (
        "front_door/loader.rs",
        "install_loader",
        "the mod loader into an emulator's mods folder, never a game install",
    ),
    (
        "front_door/sample.rs",
        "make_sample_project",
        "the sample project under the projects folder",
    ),
    (
        "file_io/mod.rs",
        "save_loose_file_inner",
        "the tail of save_active_document, which asks",
    ),
    (
        "file_io/mod.rs",
        "save_one_archive",
        "an archive save_dirty_archives asked for",
    ),
    (
        "file_io/mod.rs",
        "save_as_inner",
        "the tail of save_active_document_as, which asks",
    ),
    (
        "file_io/save_source.rs",
        "write_the_file",
        "the worker of a document's save, which asks",
    ),
    (
        "document/io.rs",
        "atomic_write_with_backup",
        "the helper every save writes through, behind its caller's question",
    ),
    (
        "document/gta6_script/build/mod.rs",
        "put_file",
        "a decompiled script's project in the folder it was built into",
    ),
    (
        "project/machine.rs",
        "keep",
        "the project's own private folder",
    ),
    (
        "project/machine.rs",
        "join",
        "the project's own private folder",
    ),
    (
        "workbench/workspace_memory.rs",
        "remember_workspace",
        "the project's own private folder",
    ),
    (
        "workbench/weapons/mod.rs",
        "apply_weapons_step",
        "an undo or redo inside the project's own pack",
    ),
    (
        "clipboard/mod.rs",
        "write_out",
        "one row of paste_rows, which asks",
    ),
];

/// What a body calls to put bytes on disk.
const WRITE_CALLS: &[&str] = &[
    "fs::write(",
    "File::create(",
    "fs::rename(",
    "fs::copy(",
    "save_with_format(",
    "spawn_save(",
    "write_copy_on_worker(",
    "atomic_write(",
    "atomic_write_with_backup(",
];

/// Every function of `src/state` and `src/ui/commands` that writes is in `WRITES` or `EXEMPT`.
///
/// ⚠ `WRITES` alone was opt-in: three rounds of ungated writes shipped because the function
/// that wrote was never listed, so `the_gate_stands_in_front_of_every_write` never read it.
#[test]
fn every_function_that_writes_is_listed() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let state = src.join("state");
    let mut writers = Vec::new();
    for root in [state.clone(), src.join("ui/commands")] {
        for path in rust_files(&root) {
            let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"));
            let text = without_test_modules(&code_only(&text));
            // ⚠ A file of tests, which a `#[cfg(test)] mod name;` elsewhere declares.
            if text.contains("#[test]") {
                continue;
            }
            let file = match path.strip_prefix(&state) {
                Ok(rel) => rel.to_string_lossy().replace('\\', "/"),
                Err(_) => format!(
                    "../{}",
                    path.strip_prefix(&src)
                        .unwrap_or(&path)
                        .to_string_lossy()
                        .replace('\\', "/")
                ),
            };
            for (function, body) in functions(&text) {
                if WRITE_CALLS.iter().any(|call| body.contains(call)) {
                    writers.push((file.clone(), function));
                }
            }
        }
    }
    let listed = |file: &str, function: &str| {
        (WRITES.iter().chain(EXEMPT)).any(|(f, n, _)| *f == file && *n == function)
    };
    let unlisted: Vec<_> = (writers.iter())
        .filter(|(file, function)| !listed(file, function))
        .map(|(file, function)| format!("{file}: {function}"))
        .collect();
    assert!(
        unlisted.is_empty(),
        "these functions write and are in neither WRITES nor EXEMPT. A write that can land inside an \
         install asks the gate and goes in WRITES; one that cannot goes in EXEMPT with why:\n{}",
        unlisted.join("\n")
    );
    let stale: Vec<_> = (EXEMPT.iter())
        .filter(|(file, function, _)| !writers.iter().any(|(f, n)| f == file && n == function))
        .map(|(file, function, _)| format!("{file}: {function}"))
        .collect();
    assert!(
        stale.is_empty(),
        "EXEMPT names functions that no longer write:\n{}",
        stale.join("\n")
    );
}

/// The body of the function `rest` starts with, by brace depth; `None` for a declaration with no body.
fn body_of(rest: &str) -> Option<String> {
    // ⚠ A `;` inside the signature's brackets, as in `[u8; 4]`, does not end it.
    let mut nested = 0usize;
    let open = rest.char_indices().find_map(|(i, c)| match c {
        '(' | '[' => {
            nested += 1;
            None
        }
        ')' | ']' => {
            nested = nested.saturating_sub(1);
            None
        }
        '{' | ';' if nested == 0 => Some((i, c)),
        _ => None,
    });
    let open = match open? {
        (i, '{') => i,
        _ => return None,
    };
    let mut depth = 0usize;
    for (i, c) in rest[open..].char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(rest[open..open + i].to_string());
                }
            }
            _ => {}
        }
    }
    None
}

/// Every function `text` defines with a body, by name, nested ones included.
fn functions(text: &str) -> Vec<(String, String)> {
    let ident = |c: char| c.is_alphanumeric() || c == '_';
    let mut out = Vec::new();
    for (at, _) in text.match_indices("fn ") {
        if text[..at].chars().next_back().is_some_and(ident) {
            continue;
        }
        let name: String = text[at + 3..].chars().take_while(|&c| ident(c)).collect();
        if let Some(body) = (!name.is_empty()).then(|| body_of(&text[at..])).flatten() {
            out.push((name, body));
        }
    }
    out
}

/// `text` with its comments, strings and character literals blanked, so a brace in one does not count.
fn code_only(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let blank = |c: char| if c == '\n' { '\n' } else { ' ' };
    let mut i = 0;
    while i < chars.len() {
        let rest = &chars[i..];
        let end = match rest {
            ['/', '/', ..] => rest.iter().position(|&c| c == '\n').unwrap_or(rest.len()),
            ['/', '*', ..] => (2..rest.len())
                .find(|&k| rest[k - 1] == '*' && rest[k] == '/')
                .map_or(rest.len(), |k| k + 1),
            ['"', ..] => {
                let mut k = 1;
                while k < rest.len() && rest[k] != '"' {
                    k += if rest[k] == '\\' { 2 } else { 1 };
                }
                (k + 1).min(rest.len())
            }
            ['r', '#' | '"', ..]
                if i == 0 || !(chars[i - 1].is_alphanumeric() || chars[i - 1] == '_') =>
            {
                let hashes = rest[1..].iter().take_while(|&&c| c == '#').count();
                match rest.get(1 + hashes) {
                    Some('"') => {
                        let close: Vec<char> = std::iter::once('"')
                            .chain(std::iter::repeat_n('#', hashes))
                            .collect();
                        (2 + hashes..rest.len())
                            .find(|&k| rest[k..].starts_with(&close))
                            .map_or(rest.len(), |k| k + close.len())
                    }
                    _ => 0,
                }
            }
            ['\'', '\\', ..] => (rest.iter().skip(3))
                .position(|&c| c == '\'')
                .map_or(rest.len(), |k| k + 4),
            ['\'', _, '\'', ..] => 3,
            _ => 0,
        };
        if end == 0 {
            out.push(chars[i]);
            i += 1;
        } else {
            out.extend(rest[..end].iter().map(|&c| blank(c)));
            i += end;
        }
    }
    out
}

/// `text` without its `#[cfg(test)]` modules written inline.
fn without_test_modules(text: &str) -> String {
    let mut out = text.to_string();
    let mut from = 0;
    while let Some(at) = out[from..].find("#[cfg(test)]").map(|i| from + i) {
        from = at + 1;
        let rest = &out[at..];
        let (Some(open), Some(stop)) = (rest.find('{'), rest.find(';')) else {
            continue;
        };
        if open > stop || !rest[..open].contains("mod ") {
            continue;
        }
        let Some(body) = body_of(&rest[rest.find("mod ").unwrap_or(0)..]) else {
            continue;
        };
        let end = at + open + body.len() + 1;
        out.replace_range(at..end, "");
        from = at;
    }
    out
}

/// The `.rs` files under `dir`, outside any folder of tests.
fn rust_files(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let entries = std::fs::read_dir(&dir).unwrap_or_else(|e| panic!("{dir:?}: {e}"));
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if path.is_dir() {
                if name != "tests" && !name.ends_with("_tests") {
                    stack.push(path);
                }
            } else if name.ends_with(".rs") {
                out.push(path);
            }
        }
    }
    out.sort();
    out
}
