//! No crate lists a crate of a later layer: the one-way rule of `AGENTS.md`, read from every manifest.

use std::collections::BTreeMap;

use super::repo_root;

/// The layers in the order dependencies run: a crate lists crates of its own layer or one before it.
const LAYERS: [&str; 6] = ["foundation", "io", "title", "domain", "runtime", "tools"];

/// The crates a manifest lists in any dependency table, `[dev-dependencies]` and a target's among them.
fn dependency_names(manifest: &str) -> Vec<&str> {
    let mut names = Vec::new();
    let mut in_table = false;
    for line in manifest.lines().map(str::trim) {
        if let Some(header) = line.strip_prefix('[') {
            let header = header.trim_end_matches(']');
            in_table = header.ends_with("dependencies");
            // `[dependencies.name]` names its crate in the header.
            if let Some((table, name)) = header.rsplit_once('.') {
                if table.ends_with("dependencies") {
                    names.push(name);
                }
            }
            continue;
        }
        if in_table && !line.starts_with('#') {
            if let Some(name) = line.split(['.', '=', ' ']).next().filter(|n| !n.is_empty()) {
                names.push(name);
            }
        }
    }
    names
}

/// Each edge of `manifests` (layer, crate, text) that breaks the one-way rule of AGENTS.md.
fn layer_disagreements(manifests: &[(String, String, String)]) -> Vec<String> {
    let rank = |layer: &str| LAYERS.iter().position(|l| *l == layer);
    let layer_of: BTreeMap<&str, &str> = manifests
        .iter()
        .map(|(layer, krate, _)| (krate.as_str(), layer.as_str()))
        .collect();
    let mut found = Vec::new();
    for (layer, krate, text) in manifests {
        for listed in dependency_names(text) {
            if let Some(&listed_layer) = layer_of.get(listed) {
                if krate == "xtask" {
                    found.push(format!("xtask lists the workspace crate {listed}"));
                } else if rank(listed_layer) > rank(layer) {
                    found.push(format!(
                        "{krate} ({layer}) lists {listed} ({listed_layer}), a later layer"
                    ));
                }
            }
            if krate == "or-anim" && listed == "or-particle-model" {
                found.push("or-anim lists or-particle-model: its clock is or-transport".into());
            }
            if krate == "or-renderer" && listed.starts_with("egui") {
                found.push(format!("or-renderer lists {listed}: the app owns egui"));
            }
        }
    }
    found
}

#[test]
fn no_crate_lists_a_crate_of_a_later_layer() {
    let mut manifests = Vec::new();
    for layer in LAYERS {
        for member in std::fs::read_dir(repo_root().join("crates").join(layer))
            .expect("every layer has a directory")
            .flatten()
        {
            if let Ok(text) = std::fs::read_to_string(member.path().join("Cargo.toml")) {
                let krate = member.file_name().to_string_lossy().into_owned();
                manifests.push((layer.to_string(), krate, text));
            }
        }
    }
    assert!(
        manifests.len() > 15,
        "found {} manifest(s)",
        manifests.len()
    );
    assert_eq!(
        layer_disagreements(&manifests),
        Vec::<String>::new(),
        "dependencies run foundation, io, title, domain, runtime, tools, then the app, \
         dev-dependencies included; xtask depends on no workspace crate"
    );
}

#[test]
fn the_layer_check_can_tell_an_upward_edge_from_a_downward_one() {
    let manifest = |layer: &str, krate: &str, text: &str| {
        (layer.to_string(), krate.to_string(), text.to_string())
    };
    let manifests = [
        manifest("io", "or-io", "[dependencies]\nor-job.workspace = true\n"),
        manifest(
            "foundation",
            "or-job",
            "[dev-dependencies]\nor-io = { workspace = true }\n",
        ),
        manifest(
            "title",
            "or-title",
            "[dependencies.or-anim]\nworkspace = true\n",
        ),
        manifest(
            "runtime",
            "or-anim",
            "[target.'cfg(windows)'.dependencies]\nor-particle-model.workspace = true\n",
        ),
        manifest(
            "domain",
            "or-particle-model",
            "[dependencies]\nor-io-extra = \"1\"\n",
        ),
        manifest(
            "runtime",
            "or-renderer",
            "[dependencies]\negui-wgpu = \"1\"\n",
        ),
        manifest(
            "tools",
            "xtask",
            "[dependencies]\n# or-io.workspace = true\nor-job = \"1\"\n",
        ),
    ];
    assert_eq!(
        layer_disagreements(&manifests),
        [
            "or-job (foundation) lists or-io (io), a later layer",
            "or-title (title) lists or-anim (runtime), a later layer",
            "or-anim lists or-particle-model: its clock is or-transport",
            "or-renderer lists egui-wgpu: the app owns egui",
            "xtask lists the workspace crate or-job",
        ],
        "an earlier layer, a dev-dependency, a table named in its header and a target's table are \
         read; a longer name and a commented line are not the crate"
    );
}
