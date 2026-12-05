//! The base game's data-file registry, read through a mounted [`Vfs`].
//!
//! `common.rpf` has no `content.xml`: the base game registers its data files
//! through `ContentsOfDataFileXml` documents (`startup`, `default`,
//! `contentpatch`, and each level file `levels.ymt` names), whose `dataFiles`
//! list is what a search by file type filters on; `includedDataFiles` and
//! `includedXmlFiles` are followed, to any depth. The title update's
//! `update:/content` is the mount builder's, not this loader's.

use std::collections::HashSet;

use or_io::meta::{MetaInstance, SchemaLibrary, Value};

use super::game_mount::{apply_effective_disabled, expand_platform};
use super::mount::Vfs;
use crate::dlc::{ContentXml, DataFileEntry, ListItem};

/// What the base game's registries list, and what could not be read.
pub struct BaseRegistry {
    pub files: Vec<DataFileEntry>,
    pub warnings: Vec<String>,
    enabled: Vec<ListItem>,
}

/// Read the base game's registries from `vfs`, decoding a binary one with `schema`.
pub fn load_base_game(vfs: &Vfs, schema: &SchemaLibrary) -> BaseRegistry {
    let mut out = BaseRegistry {
        files: Vec::new(),
        warnings: Vec::new(),
        enabled: Vec::new(),
    };
    let mut visited: HashSet<String> = HashSet::new();

    for path in [
        "platform:/data/startup",
        "platform:/data/default",
        "common:/data/contentpatch",
    ] {
        load_contents(vfs, schema, path, &mut out, &mut visited);
    }

    for level_file in load_level_files(vfs, schema, &mut out) {
        load_contents(vfs, schema, &level_file, &mut out, &mut visited);
    }

    apply_effective_disabled(&mut out.files, &out.enabled);
    out
}

fn load_level_files(vfs: &Vfs, schema: &SchemaLibrary, out: &mut BaseRegistry) -> Vec<String> {
    let Some((bytes, _)) = resolve(vfs, "platform:/data/levels") else {
        return Vec::new();
    };
    let inst = match decode_meta(schema, &bytes) {
        Some(i) => i,
        None => {
            out.warnings
                .push("platform:/data/levels: could not decode".into());
            return Vec::new();
        }
    };
    let mut files = Vec::new();
    if let Some(Value::Array(levels)) = inst.get("aLevelsData") {
        for lvl in levels {
            if let Value::Struct(s) = lvl {
                if let Some(Value::String(name)) = s.get("cFilename") {
                    if !name.is_empty() {
                        files.push(name.clone());
                    }
                }
            }
        }
    }
    files
}

fn load_contents(
    vfs: &Vfs,
    schema: &SchemaLibrary,
    logical_path: &str,
    out: &mut BaseRegistry,
    visited: &mut HashSet<String>,
) {
    let Some((bytes, resolved)) = resolve(vfs, logical_path) else {
        return;
    };
    if !visited.insert(resolved.clone()) {
        return;
    }
    let (files, includes, files_to_enable) = match extract_contents(schema, &bytes) {
        Some(v) => v,
        None => {
            out.warnings
                .push(format!("{resolved}: not a data-file registry"));
            return;
        }
    };
    out.files.extend(files);
    out.enabled.extend(files_to_enable);
    for inc in includes {
        load_contents(vfs, schema, &inc, out, visited);
    }
}

type Contents = (Vec<DataFileEntry>, Vec<String>, Vec<ListItem>);

fn extract_contents(schema: &SchemaLibrary, bytes: &[u8]) -> Option<Contents> {
    if or_io::meta::detect_binary_format(bytes).is_some() {
        let inst = decode_meta(schema, bytes)?;
        Some(extract_from_instance(&inst))
    } else {
        let content = ContentXml::parse(bytes).ok()?;
        let enabled = content.files_to_enable();
        let includes = content
            .included_data_files
            .into_iter()
            .map(|i| i.value)
            .collect();
        Some((content.data_files, includes, enabled))
    }
}

fn extract_from_instance(inst: &MetaInstance) -> Contents {
    let mut files = Vec::new();
    let mut includes = Vec::new();
    let mut files_to_enable = Vec::new();

    if let Some(Value::Array(items)) = inst.get("dataFiles") {
        for item in items {
            if let Value::Struct(s) = item {
                if let Some(df) = data_file_from_struct(s) {
                    files.push(df);
                }
            }
        }
    }
    if let Some(Value::Array(items)) = inst.get("includedDataFiles") {
        for item in items {
            if let Value::String(s) = item {
                includes.push(s.clone());
            }
        }
    }
    if let Some(Value::Array(items)) = inst.get("includedXmlFiles") {
        for item in items {
            if let Value::Struct(s) = item {
                if let Some(Value::Array(inner)) = s.get("dataFiles") {
                    for d in inner {
                        if let Value::Struct(ds) = d {
                            if let Some(df) = data_file_from_struct(ds) {
                                files.push(df);
                            }
                        }
                    }
                }
            }
        }
    }
    if let Some(Value::Array(sets)) = inst.get("contentChangeSets") {
        for cs in sets {
            if let Value::Struct(s) = cs {
                collect_files_to_enable(s, &mut files_to_enable);
            }
        }
    }
    (files, includes, files_to_enable)
}

fn collect_files_to_enable(cs: &MetaInstance, out: &mut Vec<ListItem>) {
    if let Some(Value::Array(items)) = cs.get("filesToEnable") {
        for it in items {
            if let Value::String(f) = it {
                out.push(f.clone().into());
            }
        }
    }
    if let Some(Value::Array(maps)) = cs.get("mapChangeSetData") {
        for m in maps {
            if let Value::Struct(ms) = m {
                collect_files_to_enable(ms, out);
            }
        }
    }
}

fn data_file_from_struct(s: &MetaInstance) -> Option<DataFileEntry> {
    let filename = match s.get("filename") {
        Some(Value::String(f)) if !f.is_empty() => f.clone(),
        _ => return None,
    };
    let file_type = match s.get("fileType") {
        Some(Value::Enum { variant, .. }) => variant.clone(),
        Some(Value::String(v)) => v.clone(),
        _ => "RPF_FILE".to_string(),
    };
    let disabled = matches!(s.get("disabled"), Some(Value::Bool(true)));
    Some(DataFileEntry {
        filename,
        file_type,
        disabled,
        ..DataFileEntry::default()
    })
}

fn decode_meta(schema: &SchemaLibrary, bytes: &[u8]) -> Option<MetaInstance> {
    or_io::meta::binary::parse_meta_binary(schema, bytes).ok()
}

fn resolve(vfs: &Vfs, path: &str) -> Option<(Vec<u8>, String)> {
    let norm = normalize_device(path);
    for candidate in extension_candidates(&norm) {
        if let Some(bytes) = vfs.open(&candidate) {
            return Some((bytes, candidate));
        }
    }
    None
}

fn normalize_device(path: &str) -> String {
    let expanded = expand_platform(path);
    if let Some((mount, rest)) = expanded.split_once(":/") {
        let m = mount.to_ascii_lowercase();
        let base = m.strip_suffix("crc").unwrap_or(&m);
        format!("{base}:/{rest}")
    } else {
        expanded
    }
}

fn extension_candidates(path: &str) -> Vec<String> {
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".ymt")
        || lower.ends_with(".meta")
        || lower.ends_with(".xml")
        || lower.ends_with(".pso")
    {
        vec![path.to_string()]
    } else {
        vec![
            format!("{path}.ymt"),
            format!("{path}.meta"),
            format!("{path}.xml"),
        ]
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::dlc::ContentChangeSet;
    use crate::vfs::FolderDevice;

    /// A level's registry that includes another, whose disabled entry a change set enables.
    #[test]
    fn an_included_registry_is_followed_and_a_file_to_enable_is_enabled() {
        let dir = tempfile::tempdir().expect("a scratch folder");
        let data = dir.path().join("data");
        std::fs::create_dir_all(&data).expect("the data folder");
        let entry = |filename: &str, disabled| DataFileEntry {
            filename: filename.into(),
            file_type: "RPF_FILE".into(),
            disabled,
            ..DataFileEntry::default()
        };
        let startup = ContentXml {
            data_files: vec![entry("platform:/levels/one.rpf", false)],
            included_data_files: vec!["platform:/data/more.xml".into()],
            ..ContentXml::default()
        };
        let more = ContentXml {
            data_files: vec![
                entry("platform:/levels/two.rpf", true),
                entry("platform:/levels/three.rpf", true),
            ],
            content_change_sets: vec![ContentChangeSet {
                files_to_enable: vec!["platform:/levels/two.rpf".into()],
                ..ContentChangeSet::default()
            }],
            ..ContentXml::default()
        };
        std::fs::write(data.join("startup.xml"), startup.to_xml()).expect("startup");
        std::fs::write(data.join("more.xml"), more.to_xml()).expect("more");
        let mut vfs = Vfs::new();
        vfs.mount("platform:", Arc::new(FolderDevice::new(dir.path())));

        let base = load_base_game(&vfs, &SchemaLibrary::default());

        let listed: Vec<(&str, bool)> = (base.files.iter())
            .map(|f| (f.filename.as_str(), f.disabled))
            .collect();
        assert_eq!(
            listed,
            [
                ("platform:/levels/one.rpf", false),
                ("platform:/levels/two.rpf", false),
                ("platform:/levels/three.rpf", true),
            ]
        );
        assert!(base.warnings.is_empty(), "{:?}", base.warnings);
    }
}
