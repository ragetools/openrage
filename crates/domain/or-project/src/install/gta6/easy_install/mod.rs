//! GTA VI mods: a folder of mods, each an `install.xml` manifest of file replacements and the loose
//! bodies it ships, applied to a build's archives as patched copies whose tables stay byte for byte,
//! the only form of changed archive the game is known to accept. The shape follows Lenny's Mod
//! Loader's `EasyInstall`, the standard the Red Dead Redemption 2 community distributes mods in,
//! with the game path split into the archive and the row, because a GTA VI build is a folder of
//! archives and no device tree.
//!
//! Shares the transactional `.openrage/` patching, backup/restore, and verification engine in
//! [`super::engine`] with [`super::package`] (`mod.json` packages).

use std::collections::{BTreeMap, HashSet};
use std::fs::File;
use std::path::{Path, PathBuf};

use or_io::container::rpf::gta6_archive::NameResolver;
use or_io::container::rpf::gta6_mount::Gta6Mount;
use or_io::container::rpf::gta6_patch::{
    plan_patch_with, BodyPatch, PatchPlan, PatchReport, OPTIMAL_CAP,
};
use or_io::container::rpf::rpf9_toc::GtaViKeys;
use or_io::error::{Error, Result};
use quick_xml::escape::{partial_escape, resolve_predefined_entity};
use quick_xml::events::{BytesRef, Event};
use quick_xml::Reader;

use crate::install::gta6::engine::{
    self as engine, archive_key, beside, kept_path, Kept, OriginalSource, PlannedWrite,
    PreparedCommit, State, STATE_DIR, STATE_FORMAT,
};
use crate::install::gta6::package::{InstallReport, ModError};

/// The folder under a build root that a build's mods live in, as Lenny's Mod Loader's `lml` does.
pub const MODS_FOLDER: &str = "mods";
/// The manifest every mod folder holds.
pub const MANIFEST_FILE: &str = "install.xml";
/// The folder-name suffix that keeps a mod from applying.
pub const DISABLED_SUFFIX: &str = ".disabled";

/// One `FileReplacement` of a manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Replacement {
    /// The archive replaced in, by its path from the build root, `/`-separated, ending `.rpf`.
    pub archive: String,
    /// The row replaced, by its path in the archive as `rpf9 patch --entry` takes it: a recovered
    /// name, a `0x…`/`hash_…` hash or a decimal index, a nested archive a part of the path.
    pub row: String,
    /// The file holding the row's new inflated body, by its path in the mod folder.
    pub file: String,
}

impl Replacement {
    /// The manifest's `GamePath`: the archive from the build root, `/`, then the row.
    pub fn game_path(&self) -> String {
        format!("{}/{}", self.archive, self.row)
    }
}

/// A mod's manifest, parsed from its `install.xml`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModManifest {
    pub name: String,
    pub author: String,
    pub version: String,
    pub replacements: Vec<Replacement>,
}

/// A mod folder under the mods folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModFolder {
    /// The folder's name as on disk, the mod's identity; the manifest's `Name` is its label.
    pub name: String,
    /// Whether the mod applies: a folder whose name ends in `.disabled` does not.
    pub enabled: bool,
    /// The folder itself, against which each replacement's `file` is read.
    pub dir: PathBuf,
    pub manifest: ModManifest,
}

/// Where applying mods writes each patched archive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApplyTarget {
    /// A folder the patched copies are written to, each under its path from the build root.
    Folder(PathBuf),
    /// Over the build's own archives, keeping originals transactionally under `.openrage/originals/`.
    InPlace,
}

/// What applying the mods of a folder did: one line per archive, and whether anything was written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApplyReport {
    pub lines: Vec<String>,
    pub written: bool,
    refused: bool,
}

impl ApplyReport {
    /// Whether applying was refused because one or more rows did not fit in place.
    pub fn is_refused(&self) -> bool {
        self.refused
    }
}

/// The mods of `dir`, one folder each holding an `install.xml`, by folder name. A folder whose name
/// ends in `.disabled` is listed and does not apply; a manifest that does not parse refuses the
/// listing by its folder, enabled or not, so a broken mod is never passed over in silence. A mods
/// folder that does not exist is no error: a build with no mods is the state every build starts in.
///
/// # Errors
///
/// Refused, naming the folder, when a manifest does not parse.
pub fn list_mods(dir: &Path) -> Result<Vec<ModFolder>> {
    let Ok(listed) = std::fs::read_dir(dir) else {
        return Ok(Vec::new());
    };
    let mut folders = Vec::new();
    for item in listed {
        let item = item.map_err(|source| Error::FileReadFailed {
            path: dir.to_path_buf(),
            source,
        })?;
        let path = item.path();
        if !path.is_dir() {
            continue;
        }
        let name = item.file_name().to_string_lossy().into_owned();
        let manifest_path = path.join(MANIFEST_FILE);
        let bytes = std::fs::read(&manifest_path).map_err(|source| Error::FileReadFailed {
            path: manifest_path.clone(),
            source,
        })?;
        let manifest = parse_manifest(&bytes).map_err(|error| Error::Invalid {
            what: format!("the mod folder {name}"),
            why: error.to_string(),
        })?;
        folders.push(ModFolder {
            enabled: !name.ends_with(DISABLED_SUFFIX),
            name,
            dir: path,
            manifest,
        });
    }
    folders.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(folders)
}

/// Parse a mod's `install.xml`: `EasyInstall`, its `Name`, `Author` and `Version`, and its
/// `Resources` of `Resource`s of `FileReplacement`s of a `GamePath` and a `FilePath`. An element
/// the shape does not name is skipped with what it holds, so a manifest of another dialect still
/// reads; a `GamePath` naming no `.rpf` archive or no row, a `FilePath` that leaves its mod
/// folder, and a manifest with no file replacement are refused.
///
/// # Errors
///
/// Refused, naming what is wrong, when the bytes are no manifest of this shape.
pub fn parse_manifest(bytes: &[u8]) -> Result<ModManifest> {
    // A Windows editor writes a byte-order mark before the XML; quick-xml does not skip one.
    let bytes = bytes
        .strip_prefix([0xEF, 0xBB, 0xBF].as_slice())
        .unwrap_or(bytes);
    let mut reader = Reader::from_reader(bytes);
    let cfg = reader.config_mut();
    // Text is trimmed when an element closes, not per event: an entity reference splits the text
    // of `Tom & Jerry` into events, and trimming each would eat the spaces around the `&`.
    cfg.trim_text(false);
    // An empty element opens and closes in one event, so one loop sees every shape.
    cfg.expand_empty_elements = true;

    let mut manifest = ModManifest::default();
    // The open elements of the shape this parser names, outermost first.
    let mut open: Vec<&'static str> = Vec::new();
    // The depth still inside an element the shape does not name, skipped whole.
    let mut unknown = 0usize;
    let (mut game_path, mut file_path) = (String::new(), String::new());
    let mut saw_root = false;
    let mut buf = Vec::new();
    loop {
        let event = reader
            .read_event_into(&mut buf)
            .map_err(|e| manifest_bad(format!("the XML does not read: {e}")))?;
        match event {
            Event::Start(start) => {
                if unknown > 0 {
                    unknown += 1;
                } else if let Some(name) = named_slot(&open, &tag_of(&start)) {
                    saw_root |= name == "EasyInstall";
                    open.push(name);
                } else {
                    unknown = 1;
                }
            }
            Event::End(_) => {
                if unknown > 0 {
                    unknown -= 1;
                    continue;
                }
                if let Some(closed) = open.pop() {
                    match closed {
                        "FileReplacement" => {
                            manifest
                                .replacements
                                .push(replacement_of(game_path.trim(), file_path.trim())?);
                            game_path.clear();
                            file_path.clear();
                        }
                        "Name" => manifest.name = manifest.name.trim().to_owned(),
                        "Author" => manifest.author = manifest.author.trim().to_owned(),
                        "Version" => manifest.version = manifest.version.trim().to_owned(),
                        _ => {}
                    }
                }
            }
            Event::Text(text) => {
                if unknown == 0 {
                    text_into(
                        &mut manifest,
                        &mut game_path,
                        &mut file_path,
                        &open,
                        text.as_ref(),
                    );
                }
            }
            // quick-xml 0.38 splits an entity reference out of `Text` into its own event, so a
            // name holding `&` reaches the fields only if it is read here too.
            Event::GeneralRef(entity) => {
                if unknown == 0 {
                    let resolved = resolve_entity(&entity);
                    text_into(
                        &mut manifest,
                        &mut game_path,
                        &mut file_path,
                        &open,
                        resolved.as_bytes(),
                    );
                }
            }
            Event::CData(text) => {
                if unknown == 0 {
                    text_into(
                        &mut manifest,
                        &mut game_path,
                        &mut file_path,
                        &open,
                        text.as_ref(),
                    );
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if !saw_root {
        return Err(manifest_bad("no EasyInstall element: not a mod manifest"));
    }
    if manifest.replacements.is_empty() {
        return Err(manifest_bad(
            "no FileReplacement: a mod replaces at least one file",
        ));
    }
    Ok(manifest)
}

/// Write a manifest in the shape [`parse_manifest`] reads.
pub fn write_manifest(manifest: &ModManifest) -> Vec<u8> {
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<EasyInstall>\n");
    let field = |out: &mut String, tag: &str, value: &str| {
        if !value.is_empty() {
            let escaped = partial_escape(value);
            out.push_str(&format!("    <{tag}>{escaped}</{tag}>\n"));
        }
    };
    field(&mut out, "Name", &manifest.name);
    field(&mut out, "Author", &manifest.author);
    field(&mut out, "Version", &manifest.version);
    out.push_str("    <Resources>\n        <Resource>\n");
    for replacement in &manifest.replacements {
        let game_path = replacement.game_path();
        let file = replacement.file.clone();
        let (game_path, file) = (partial_escape(&game_path), partial_escape(&file));
        out.push_str(&format!(
            "            <FileReplacement>\n                <GamePath>{game_path}</GamePath>\n                <FilePath>{file}</FilePath>\n            </FileReplacement>\n"
        ));
    }
    out.push_str("        </Resource>\n    </Resources>\n</EasyInstall>\n");
    out.into_bytes()
}

struct ArchiveGroup<'a> {
    spelling: String,
    rows: Vec<(&'a ModFolder, &'a Replacement)>,
}

struct ResolvedEntry {
    label: String,
    game_path: String,
    key: Vec<u64>,
    patch: BodyPatch,
}

struct PlannedArchive {
    key: String,
    archive: String,
    in_place_path: PathBuf,
    source: OriginalSource,
    source_path: PathBuf,
    applied: String,
    rows: Vec<(ResolvedEntry, PatchPlan)>,
}

/// Every archive the enabled mods name, planned before any is written.
#[derive(Default)]
struct Plan {
    conflicts: Vec<String>,
    /// The rows that do not fit in place; any one refuses the apply.
    failures: Vec<String>,
    /// The lines of the archives an in-place apply leaves as they are.
    unchanged: Vec<String>,
    /// The recorded originals of those archives, carried into the new state.
    kept: BTreeMap<String, Kept>,
    archives: Vec<PlannedArchive>,
}

/// Apply the enabled mods of `mods` to the build at `build_root`: every row of every mod is planned
/// against its archive before any archive is written, a row two mods name is taken by the later
/// mod, and in-place applies run through the transactional `.openrage/` backup, journal, and
/// verification store shared with [`super::package`]. Legacy `<archive>.orp` sidecars are read as
/// pristine originals and migrated into `.openrage/originals/`. The mods folder is the state: a mod
/// taken out of it and re-applied takes its rows out of the build again.
///
/// # Errors
///
/// Refused, naming the archive, when one does not open, its state is inconsistent, or its copy does
/// not verify or write.
pub fn apply(
    build_root: &Path,
    mods: &[ModFolder],
    keys: &GtaViKeys,
    resolver: &NameResolver,
    target: &ApplyTarget,
) -> Result<ApplyReport> {
    let in_place = matches!(target, ApplyTarget::InPlace);
    let old = prepare(build_root, in_place)?;
    let enabled: Vec<&ModFolder> = mods.iter().filter(|m| m.enabled).collect();
    let mut lines = vec![mods_line(&enabled)];
    let plan = plan_archives(build_root, &enabled, &old, keys, resolver, in_place)?;

    lines.extend(plan.conflicts);
    if !plan.failures.is_empty() {
        lines.extend(plan.failures);
        lines.push(
            "nothing was written: a row that does not fit needs a rebuilt archive, which the game \
             refuses"
                .into(),
        );
        return Ok(ApplyReport {
            lines,
            written: false,
            refused: true,
        });
    }
    lines.extend(plan.unchanged);

    match target {
        ApplyTarget::Folder(dir) => write_to_folder(dir, keys, plan.archives, lines),
        ApplyTarget::InPlace => {
            let state = State {
                format: STATE_FORMAT.to_owned(),
                order: enabled.iter().map(|m| m.name.clone()).collect(),
                archives: plan.kept,
            };
            write_in_place(build_root, keys, plan.archives, old, state, lines)
        }
    }
}

/// The build's recorded state. An in-place apply first recovers an interrupted commit, clears what
/// one left, and checks every kept original against what is installed.
fn prepare(build_root: &Path, in_place: bool) -> Result<State> {
    if !in_place {
        return Ok(engine::read_state(build_root).unwrap_or_default());
    }
    engine::recover(build_root).map_err(mod_err)?;
    engine::clear_leftovers(build_root);
    let old = engine::read_state(build_root).map_err(mod_err)?;
    engine::no_unlisted(build_root, &old).map_err(mod_err)?;
    for kept in old.archives.values() {
        engine::check_installed(build_root, kept).map_err(mod_err)?;
    }
    Ok(old)
}

/// The report's first line: the enabled mods by name.
fn mods_line(enabled: &[&ModFolder]) -> String {
    if enabled.is_empty() {
        // Not a reason to stop: an in-place apply still takes out the mods no longer enabled.
        return "no enabled mods".into();
    }
    format!(
        "{} mod(s): {}",
        enabled.len(),
        enabled
            .iter()
            .map(|m| m.name.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    )
}

/// The replacements of the enabled mods by case-folded archive key, each archive spelled as
/// `.openrage/` already tracks it so its kept original stays under one path.
fn group<'a>(enabled: &[&'a ModFolder], old: &State) -> BTreeMap<String, ArchiveGroup<'a>> {
    let mut by_archive: BTreeMap<String, ArchiveGroup<'a>> = BTreeMap::new();
    for module in enabled {
        for replacement in &module.manifest.replacements {
            let key = archive_key(&replacement.archive);
            let group = by_archive.entry(key.clone()).or_insert_with(|| {
                let spelling = old
                    .archives
                    .get(&key)
                    .map_or_else(|| replacement.archive.clone(), |prev| prev.path.clone());
                ArchiveGroup {
                    spelling,
                    rows: Vec::new(),
                }
            });
            group.rows.push((module, replacement));
        }
    }
    by_archive
}

/// Every archive the enabled mods name, its rows resolved and planned against its pristine bytes.
fn plan_archives(
    build_root: &Path,
    enabled: &[&ModFolder],
    old: &State,
    keys: &GtaViKeys,
    resolver: &NameResolver,
    in_place: bool,
) -> Result<Plan> {
    let mut plan = Plan::default();
    for (
        key,
        ArchiveGroup {
            spelling: archive,
            rows,
        },
    ) in group(enabled, old)
    {
        let in_place_path = build_root.join(&archive);
        let previous = old.archives.get(&key);
        let (source, source_path) = original_source(build_root, &archive, previous);

        let mut file =
            File::open(&source_path).map_err(|why| archive_error(&archive, &in_place_path, why))?;
        if let Err(error) = Gta6Mount::open_root(&mut file, keys) {
            return Err(engine::playstation_or(&archive, &source_path, error));
        }

        let resolved = resolve_rows(&mut file, rows, keys, resolver, &mut plan.conflicts)?;
        let applied = engine::applied_digest(
            resolved
                .iter()
                .map(|r| (r.key.as_slice(), r.patch.body.as_slice())),
        );

        if in_place {
            if let Some(prev) =
                previous.filter(|p| p.applied == applied && engine::copy_in_place(build_root, p))
            {
                plan.unchanged.push(unchanged_line(&in_place_path));
                plan.kept.insert(key, prev.clone());
                continue;
            }
            engine::no_leftovers(&in_place_path).map_err(mod_err)?;
        }

        let mut planned_rows = Vec::with_capacity(resolved.len());
        for entry in resolved {
            match plan_patch_with(&mut file, keys, &entry.patch, OPTIMAL_CAP, &mut |_, _| true) {
                Ok(patch_plan) => planned_rows.push((entry, patch_plan)),
                Err(refusal) => plan.failures.push(format!(
                    "{}: {} does not fit in place: {refusal}",
                    entry.label, entry.game_path
                )),
            }
        }
        plan.archives.push(PlannedArchive {
            key,
            archive,
            in_place_path,
            source,
            source_path,
            applied,
            rows: planned_rows,
        });
    }
    Ok(plan)
}

/// Where an archive's pristine bytes are read from: the original `.openrage/` keeps, a legacy
/// sidecar an older in-place apply left, or the archive in place.
fn original_source(
    build_root: &Path,
    archive: &str,
    previous: Option<&Kept>,
) -> (OriginalSource, PathBuf) {
    let in_place_path = build_root.join(archive);
    match previous {
        Some(_) if kept_path(build_root, archive).is_file() => {
            (OriginalSource::Kept, kept_path(build_root, archive))
        }
        _ => {
            let legacy = beside(&in_place_path, engine::LEGACY_BACKUP_SUFFIX);
            if legacy.is_file() {
                (OriginalSource::LegacySidecar(legacy.clone()), legacy)
            } else {
                (OriginalSource::InPlace, in_place_path)
            }
        }
    }
}

/// The rows of one archive located in `file`, every row resolved before any is deflated, a row two
/// mods name taken by the later mod with a line in `conflicts`, sorted by row key.
fn resolve_rows(
    file: &mut File,
    rows: Vec<(&ModFolder, &Replacement)>,
    keys: &GtaViKeys,
    resolver: &NameResolver,
    conflicts: &mut Vec<String>,
) -> Result<Vec<ResolvedEntry>> {
    let mut resolved: Vec<ResolvedEntry> = Vec::new();
    for (module, replacement) in rows {
        let (mount, entry, row_key) = engine::locate_path(file, &replacement.row, keys, resolver)
            .map_err(|error| Error::Invalid {
            what: format!("the mod {}", module.name),
            why: format!("{}: {error}", replacement.game_path()),
        })?;
        let body_path = module.dir.join(&replacement.file);
        let body = std::fs::read(&body_path).map_err(|source| Error::FileReadFailed {
            path: body_path,
            source,
        })?;
        let patch = BodyPatch {
            base: mount.base,
            entry: entry.index,
            body,
        };
        match resolved
            .iter()
            .position(|row| row.patch.base == patch.base && row.patch.entry == patch.entry)
        {
            Some(at) => {
                conflicts.push(format!(
                    "{} and {} name one row; the later mod wins",
                    resolved[at].label, module.name
                ));
                resolved[at].label = module.name.clone();
                resolved[at].game_path = replacement.game_path();
                resolved[at].key = row_key;
                resolved[at].patch = patch;
            }
            None => resolved.push(ResolvedEntry {
                label: module.name.clone(),
                game_path: replacement.game_path(),
                key: row_key,
                patch,
            }),
        }
    }
    resolved.sort_by(|a, b| {
        a.key
            .cmp(&b.key)
            .then_with(|| (a.patch.base, a.patch.entry).cmp(&(b.patch.base, b.patch.entry)))
    });
    Ok(resolved)
}

/// Write each planned archive as a patched copy under `dir`, at its path from the build root.
fn write_to_folder(
    dir: &Path,
    keys: &GtaViKeys,
    archives: Vec<PlannedArchive>,
    mut lines: Vec<String>,
) -> Result<ApplyReport> {
    let mut written = false;
    for item in archives {
        let (plans, patches) = unpack_plans(item.rows);
        if unchanged(&item.source, &plans) {
            lines.push(unchanged_line(&item.in_place_path));
            continue;
        }
        let out = dir.join(&item.archive);
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent).map_err(|source| Error::FileWriteFailed {
                path: parent.to_path_buf(),
                source,
            })?;
        }
        let verified = engine::write_and_verify_copy(
            &item.source_path,
            &out,
            keys,
            plans,
            &patches,
            &item.archive,
            (0, 0, 0),
            &mut |_, _| true,
        )
        .map_err(mod_err)?;
        lines.push(touched(&verified.report, &out));
        written = true;
    }
    Ok(ApplyReport {
        lines,
        written,
        refused: false,
    })
}

/// Write each planned archive over the build's own, keeping its original, and restore every archive
/// `old` kept that no enabled mod names any more, in one commit.
fn write_in_place(
    build_root: &Path,
    keys: &GtaViKeys,
    archives: Vec<PlannedArchive>,
    old: State,
    mut state: State,
    mut lines: Vec<String>,
) -> Result<ApplyReport> {
    let mut writes = Vec::new();
    let mut total = 0u64;
    for item in archives {
        let (plans, patches) = unpack_plans(item.rows);
        if unchanged(&item.source, &plans) {
            lines.push(unchanged_line(&item.in_place_path));
            continue;
        }
        let kept = match old.archives.get(&item.key) {
            Some(prev) => Kept {
                applied: item.applied,
                ..prev.clone()
            },
            None => {
                let at = kept_path(build_root, &item.archive);
                if at.exists() {
                    return Err(mod_err(ModError::Unlisted(at)));
                }
                let (size, table) =
                    engine::fingerprint(&item.source_path, &item.archive).map_err(mod_err)?;
                Kept {
                    path: item.archive.clone(),
                    size,
                    table,
                    applied: item.applied,
                    placed: Vec::new(),
                    placed_digest: String::new(),
                }
            }
        };
        total += 2 * kept.size;
        writes.push(PlannedWrite {
            path: item.archive.clone(),
            source: item.source,
            plans,
            patches,
            size: kept.size,
        });
        state.archives.insert(item.key, kept);
    }

    let mut restores = Vec::new();
    for (key, prev) in &old.archives {
        if !state.archives.contains_key(key) {
            engine::no_leftovers(&build_root.join(&prev.path)).map_err(mod_err)?;
            restores.push(prev.clone());
        }
    }
    let active_keys: HashSet<String> = state.archives.keys().cloned().collect();
    let legacy_restores = engine::legacy_restores_for(build_root, &active_keys)?;

    if writes.is_empty() && restores.is_empty() && legacy_restores.is_empty() {
        return Ok(ApplyReport {
            lines,
            written: false,
            refused: false,
        });
    }

    let restored_names: Vec<String> = restores
        .iter()
        .map(|k| k.path.clone())
        .chain(legacy_restores.iter().map(|l| l.archive.clone()))
        .collect();
    let prepared = PreparedCommit {
        writes,
        restores,
        legacy_restores,
        old,
        state,
        report: InstallReport::default(),
        total,
        done: 0,
    };
    let outcome = engine::commit(build_root, keys, prepared, &mut |_, _| true).map_err(mod_err)?;
    for (archive, report) in &outcome.patch_reports {
        lines.push(format!(
            "{}, the original kept in {}",
            touched(report, &build_root.join(archive)),
            kept_path(build_root, archive).display()
        ));
    }
    for archive in restored_names {
        lines.push(format!(
            "{}: no mod names a row of it, restored to its original",
            build_root.join(&archive).display()
        ));
    }
    Ok(ApplyReport {
        lines,
        written: true,
        refused: false,
    })
}

/// Whether an archive is already as the mods want it: no changed chunk and no kept original. An
/// archive with a kept original may hold mods no longer enabled, so its pristine copy still runs.
fn unchanged(source: &OriginalSource, plans: &[PatchPlan]) -> bool {
    let changed = plans
        .iter()
        .any(|plan| plan.chunks.iter().any(|chunk| chunk.changed));
    !changed && matches!(source, OriginalSource::InPlace)
}

/// The report line of an archive left as it is.
fn unchanged_line(path: &Path) -> String {
    format!("{}: unchanged, left as it is", path.display())
}

/// The report line of an archive written.
fn touched(report: &PatchReport, path: &Path) -> String {
    format!(
        "{}: {} row(s), {} chunk(s) changed, {} bytes written",
        path.display(),
        report.plans.len(),
        report.chunks_changed,
        report.bytes_written
    )
}

fn unpack_plans(
    rows: Vec<(ResolvedEntry, PatchPlan)>,
) -> (Vec<PatchPlan>, Vec<(BodyPatch, String)>) {
    rows.into_iter()
        .map(|(entry, plan)| (plan, (entry.patch, entry.game_path)))
        .unzip()
}

/// Restore every archive an in-place apply or package install kept an original of under
/// `.openrage/originals/`, and also restore any legacy `<archive>.orp` sidecars, taking the modded
/// copies away.
///
/// # Errors
///
/// Refused, naming the archive or original, when one does not restore or the state is inconsistent.
pub fn revert(build_root: &Path) -> Result<Vec<String>> {
    let mut lines = Vec::new();
    let mut restored_paths = HashSet::new();

    for archive in engine::uninstall_all_reporting(build_root).map_err(mod_err)? {
        let original = build_root.join(&archive);
        lines.push(format!("{} restored", original.display()));
        restored_paths.insert(original);
    }

    for backup in engine::kept_legacy_originals(build_root)? {
        let original = engine::strip_legacy_backup(&backup);
        if restored_paths.contains(&original) {
            continue;
        }
        if original.exists() {
            std::fs::remove_file(&original).map_err(|source| Error::FileWriteFailed {
                path: original.clone(),
                source,
            })?;
        }
        std::fs::rename(&backup, &original).map_err(|source| Error::FileWriteFailed {
            path: original.clone(),
            source,
        })?;
        lines.push(format!("{} restored", original.display()));
    }

    if lines.is_empty() {
        lines.push(format!(
            "no kept original to restore: the build at {} was never applied in place",
            build_root.display()
        ));
    }
    Ok(lines)
}

/// The static element name `tag` takes under the elements in `open`, or `None` when the shape
/// does not name it there and it is skipped whole with what it holds.
fn named_slot(open: &[&'static str], tag: &str) -> Option<&'static str> {
    match (open.last().copied(), tag) {
        (None, "EasyInstall") => Some("EasyInstall"),
        (Some("EasyInstall"), "Name") => Some("Name"),
        (Some("EasyInstall"), "Author") => Some("Author"),
        (Some("EasyInstall"), "Version") => Some("Version"),
        (Some("EasyInstall"), "Resources") => Some("Resources"),
        (Some("Resources"), "Resource") => Some("Resource"),
        (Some("Resource"), "FileReplacement") => Some("FileReplacement"),
        (Some("FileReplacement"), "GamePath") => Some("GamePath"),
        (Some("FileReplacement"), "FilePath") => Some("FilePath"),
        _ => None,
    }
}

/// The text of an event appended to the field its open element names.
fn text_into(
    manifest: &mut ModManifest,
    game_path: &mut String,
    file_path: &mut String,
    open: &[&'static str],
    bytes: &[u8],
) {
    let text = String::from_utf8_lossy(bytes);
    match open.last().copied() {
        Some("Name") => manifest.name.push_str(&text),
        Some("Author") => manifest.author.push_str(&text),
        Some("Version") => manifest.version.push_str(&text),
        Some("GamePath") => game_path.push_str(&text),
        Some("FilePath") => file_path.push_str(&text),
        _ => {}
    }
}

/// A `FileReplacement` from its two paths, split and checked.
fn replacement_of(game_path: &str, file_path: &str) -> Result<Replacement> {
    if game_path.is_empty() {
        return Err(manifest_bad("a FileReplacement names no GamePath"));
    }
    if file_path.is_empty() {
        return Err(manifest_bad("a FileReplacement names no FilePath"));
    }
    let normalized = game_path.replace('\\', "/");
    let parts: Vec<&str> = normalized.split('/').collect();
    let Some(at) = parts.iter().position(|part| part.ends_with(".rpf")) else {
        return Err(manifest_bad(format!(
            "the GamePath {game_path:?} names no archive: it must name the archive of the build \
             its row lies in, ending .rpf"
        )));
    };
    let archive = parts[..=at].join("/");
    let first = archive.split('/').next();
    if !engine::relative_inside(&archive)
        || first.is_some_and(|f| f.eq_ignore_ascii_case(STATE_DIR))
    {
        return Err(manifest_bad(format!(
            "the GamePath {game_path:?} leaves the build root"
        )));
    }
    let row = parts[at + 1..].join("/");
    if row.is_empty() {
        return Err(manifest_bad(format!(
            "the GamePath {game_path:?} names no row in its archive"
        )));
    }
    let file = file_path.replace('\\', "/");
    if file
        .split('/')
        .any(|part| part.is_empty() || part == "." || part == "..")
    {
        return Err(manifest_bad(format!(
            "the FilePath {file_path:?} leaves its mod folder"
        )));
    }
    Ok(Replacement { archive, row, file })
}

/// The tag of a start event, without its namespace.
fn tag_of(start: &quick_xml::events::BytesStart<'_>) -> String {
    let name = start.name();
    let text = std::str::from_utf8(name.as_ref()).unwrap_or("");
    match text.rsplit_once(':') {
        Some((_, local)) => local.to_string(),
        None => text.to_string(),
    }
}

/// An entity reference resolved to its text, kept as its source spelling where no table resolves it.
fn resolve_entity(entity: &BytesRef<'_>) -> String {
    let Ok(name) = entity.decode() else {
        return String::new();
    };
    if let Ok(Some(ch)) = entity.resolve_char_ref() {
        return ch.to_string();
    }
    match resolve_predefined_entity(&name) {
        Some(text) => text.to_string(),
        None => format!("&{name};"),
    }
}

/// The error of a mod manifest, with its reason.
fn manifest_bad(why: impl Into<String>) -> Error {
    Error::Invalid {
        what: "a mod manifest".into(),
        why: why.into(),
    }
}

/// The error of opening an archive of a build, naming the archive and its file.
fn archive_error(archive: &str, path: &Path, why: std::io::Error) -> Error {
    Error::Invalid {
        what: format!("the archive {archive}"),
        why: format!("{}: {why}", path.display()),
    }
}

fn mod_err(error: ModError) -> Error {
    match error {
        ModError::Io { path, source } => Error::FileReadFailed { path, source },
        other => Error::Invalid {
            what: "the build's mods".into(),
            why: other.to_string(),
        },
    }
}

#[cfg(test)]
mod tests;
