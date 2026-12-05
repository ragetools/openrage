//! A ratchet on the app's layering: application state is drawn by `ui` and `render`, so a state
//! file that names either is a back edge. The files that do today are listed here; a new one
//! fails, and a listed file that no longer does fails until its line goes.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::story_imports::{code_of, walk};

/// The composition root, which wires every format's panels and draws into one table by design.
const COMPOSITION_ROOT: &str = "capabilities.rs";

/// The non-test files under `src/state/` that name `crate::ui`, each with what it takes.
const STATE_TO_UI: &[(&str, &str)] = &[
    ("compare/found.rs", "the metadata editor's item summary"),
    (
        "compare/resource.rs",
        "the inspector's declared rows and summary",
    ),
    (
        "document/gta6_script/jobs.rs",
        "the script view's ScriptAsk",
    ),
    ("front_door/cards.rs", "the task screens"),
    (
        "front_door/mod.rs",
        "the dock layout's left_on and the status bar's elide_middle",
    ),
    ("front_door/sample.rs", "the panel registry's PanelId"),
    ("front_door/template.rs", "the task screens"),
    (
        "gta6/drawable/gta6_summaries.rs",
        "a hierarchy panel's filter summary",
    ),
    ("gta6/session.rs", "the Gta6Reads panel state"),
    (
        "gta6/world/gta6_world/worldview/mod.rs",
        "the log panel's grouping",
    ),
    ("jobs.rs", "the panel registry's PanelId"),
    ("kinds.rs", "the theme's colours"),
    ("mod.rs", "WorkspaceDocks and the restored dock layout"),
    (
        "plugins/surface.rs",
        "the plugin panel's registration and the shortcuts",
    ),
    (
        "prefs/mod.rs",
        "SavedLayouts, KeysSeen and WorldViewerPrefs",
    ),
    (
        "workbench/strip.rs",
        "the task screens and the world viewer's offer",
    ),
    ("workbench/tally.rs", "the task screens"),
];

/// The non-test files under `src/state/` that name `crate::render`, each with what it takes.
const STATE_TO_RENDER: &[(&str, &str)] = &[
    ("app_clusters.rs", "GpuUsage, whose reader asks wgpu"),
    (
        "cutscene/load.rs",
        "the dressed scene's parts and the mesh tile job",
    ),
    ("cutscene/mod.rs", "the dressed scene's parts"),
    (
        "gta6/cutscene/cast.rs",
        "meshes_at, skinned_parts and MeshUpload",
    ),
    (
        "gta6/drawable/gta6_shaders/layer_index.rs",
        "the meshlets shown",
    ),
    ("gta6/world/gta6_map/links/mod.rs", "meshes_at"),
    ("gta6/world/gta6_world/worldview/model/mod.rs", "meshes_at"),
    (
        "gta6/world/gta6_world/worldview/texture/mod.rs",
        "CpuTexture",
    ),
    ("particle_target.rs", "the mesh Material"),
    ("preview_scene.rs", "DebugChannel"),
    ("rpf/rpf9_scan/payload.rs", "the GTA VI cloth reader"),
    (
        "viewport_camera.rs",
        "CameraInputs and the viewport's bounds",
    ),
    (
        "workbench/dressed/alone.rs",
        "the game scene's carried parts and surfaces",
    ),
    (
        "workbench/dressed/assemble.rs",
        "the game scene's carried parts",
    ),
    ("workbench/dressed/controls.rs", "DebugChannel"),
    ("workbench/dressed/first_person.rs", "CameraInputs"),
    ("workbench/dressed/mod.rs", "CameraInputs"),
    (
        "workbench/dressed/read.rs",
        "DebugChannel, surfaces_of_asset and the mesh builders",
    ),
    ("workbench/dressed/view.rs", "DebugChannel"),
    ("workbench/maps.rs", "CameraInputs"),
    ("workbench/weapons_scene.rs", "CameraInputs"),
];

fn state_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src/state")
}

/// The end of the item that starts at `code`: its first `;` outside braces, or its closing brace.
fn item_end(code: &str) -> usize {
    let mut depth = 0usize;
    for (at, c) in code.char_indices() {
        match c {
            '{' => depth += 1,
            '}' if depth == 1 => return at + 1,
            '}' => depth = depth.saturating_sub(1),
            ';' if depth == 0 => return at + 1,
            _ => {}
        }
    }
    code.len()
}

/// `code` without the items a `#[cfg(test)]` gates.
fn without_tests(code: &str) -> String {
    const GATE: &str = "#[cfg(test)]";
    let mut out = String::with_capacity(code.len());
    let mut rest = code;
    while let Some(at) = rest.find(GATE) {
        out.push_str(&rest[..at]);
        let item = &rest[at + GATE.len()..];
        rest = &item[item_end(item)..];
    }
    out.push_str(rest);
    out
}

/// The module paths, without `.rs`, that `file` declares under `#[cfg(test)]` as `mod name;`.
fn test_children(file: &Path, code: &str) -> Vec<PathBuf> {
    let base = match file.file_name().is_some_and(|n| n == "mod.rs") {
        true => file.parent().map(Path::to_path_buf).unwrap_or_default(),
        false => file.with_extension(""),
    };
    let mut found = Vec::new();
    for (at, _) in code.match_indices("#[cfg(test)]") {
        let mut item = code[at + "#[cfg(test)]".len()..].trim_start();
        while item.starts_with("#[") {
            item = item[item.find(']').map_or(item.len(), |e| e + 1)..].trim_start();
        }
        if item.starts_with("pub") {
            item = item
                .split_once(' ')
                .map_or("", |(_, after)| after)
                .trim_start();
        }
        let Some(declared) = item.strip_prefix("mod ") else {
            continue;
        };
        let name = declared.split(';').next().unwrap_or("");
        if !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_') {
            found.push(base.join(name));
        }
    }
    found
}

/// Whether `code` names `crate::<layer>` as a path, not as the start of a longer name.
fn names_layer(code: &str, layer: &str) -> bool {
    let needle = format!("crate::{layer}");
    code.match_indices(&needle).any(|(at, _)| {
        let before = code[..at].chars().next_back();
        let after = code[at + needle.len()..].chars().next();
        let ident = |c: char| c.is_alphanumeric() || c == '_';
        !before.is_some_and(|c| ident(c) || c == ':') && !after.is_some_and(ident)
    })
}

/// The state files, relative to `src/state/` with `/` between parts, whose own code names each
/// layer, the composition root left out.
fn back_edges() -> (BTreeSet<String>, BTreeSet<String>) {
    let root = state_root();
    let mut files = Vec::new();
    walk(&root, &mut files);
    files.sort();
    let codes: Vec<(PathBuf, String)> = (files.into_iter())
        .map(|file| {
            let text = std::fs::read_to_string(&file).expect("a state file reads");
            (file, code_of(&text))
        })
        .collect();
    let tests: Vec<PathBuf> = (codes.iter())
        .flat_map(|(file, code)| test_children(file, code))
        .collect();
    let is_test = |file: &Path| {
        let stem = file.with_extension("");
        tests.iter().any(|t| stem == *t || file.starts_with(t))
    };
    let (mut ui, mut render) = (BTreeSet::new(), BTreeSet::new());
    for (file, code) in &codes {
        if is_test(file) {
            continue;
        }
        let rel = file.strip_prefix(&root).expect("under src/state");
        let rel = rel.to_string_lossy().replace('\\', "/");
        if rel == COMPOSITION_ROOT {
            continue;
        }
        let code = without_tests(code);
        if names_layer(&code, "ui") {
            ui.insert(rel.clone());
        }
        if names_layer(&code, "render") {
            render.insert(rel);
        }
    }
    (ui, render)
}

fn compare(layer: &str, found: &BTreeSet<String>, listed: &[(&str, &str)]) -> Vec<String> {
    let listed: BTreeSet<&str> = listed.iter().map(|(file, _)| *file).collect();
    let mut wrong = Vec::new();
    for file in found.iter().filter(|f| !listed.contains(f.as_str())) {
        wrong.push(format!(
            "src/state/{file} names crate::{layer}: a new back edge. Move the type it takes into \
             state, or have {layer} pass it in"
        ));
    }
    for file in listed.iter().filter(|f| !found.contains(**f)) {
        wrong.push(format!(
            "src/state/{file} no longer names crate::{layer}: take its line out of the list"
        ));
    }
    wrong
}

#[test]
fn no_state_file_names_ui_or_render_beyond_the_list() {
    let (ui, render) = back_edges();
    let mut wrong = compare("ui", &ui, STATE_TO_UI);
    wrong.extend(compare("render", &render, STATE_TO_RENDER));
    assert!(
        wrong.is_empty(),
        "src/repo_tests/state_back_edges.rs:\n  {}",
        wrong.join("\n  ")
    );
}

#[test]
fn a_gated_item_and_a_longer_name_are_not_back_edges() {
    let code = "use crate::uikit::Thing;\n\
                fn f() { crate::state::ui::x(); }\n\
                #[cfg(test)]\n\
                mod tests { use crate::ui::theme; }\n";
    assert!(!names_layer(&without_tests(code), "ui"));
    assert!(names_layer("let t = crate::ui::theme::serial();", "ui"));
    assert!(names_layer("use crate::render;", "render"));
    let children = test_children(
        Path::new("src/state/a/mod.rs"),
        "#[cfg(test)]\n#[path = \"x.rs\"]\npub(crate) mod story;\nmod kept;",
    );
    assert_eq!(children, [PathBuf::from("src/state/a/story")]);
}
