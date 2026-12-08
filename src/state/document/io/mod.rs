use std::path::PathBuf;
use std::sync::Arc;

use or_io::decl::Repair;
use or_io::gta5::pose_db::PoseMatcherDatabase;
use or_io::gta5::text::Gxt2;
use or_io::gta5::File as _;

use crate::state::document::{self, DocPayload, DocumentKind, RpfNodeId};
use crate::state::gta6::bodies::save;
use crate::state::jobs::lock;
use crate::state::payload_handlers;
use crate::state::prefs::RpfOutputMode;
use crate::state::rpf::node::RpfNodeBacking;
use crate::state::rpf::session::{RpfDocument, RpfEditSession};

mod kind_io;

use kind_io::{kind_io, Opening, Save, Saving, Step};

/// The message a kind with no [`kind_io`] row and no payload handler gets.
///
/// ⚠ [`DocumentKind`] has an open variant, so `kind_io`'s match is not
/// exhaustive and a kind it forgets lands here at runtime rather than
/// failing to compile. Only kinds with no [`DocumentKind::resource_type`]
/// should arrive; [`tests::a_named_kind_never_falls_through_these_matches`]
/// checks that, building its string through this function.
fn unhandled(kind: DocumentKind, what: &str) -> String {
    let extension = match kind {
        DocumentKind::Registered(resource) => resource.extension(),
        named => named.extension(),
    };
    match or_io::gta5::formats::format(extension) {
        Some(format) => format!("no {what} for {}", format.noun),
        None => format!("no {what} for a .{extension} file"),
    }
}

/// Why a document of `kind` is never written, for the kinds that never are: what greys Save and Save as… over one.
pub fn never_written(kind: DocumentKind) -> Option<&'static str> {
    let Some(io) = kind_io(kind) else {
        let handler =
            payload_handlers::handler_for(kind.resource_type()?, or_io::Generation::Gen8)?;
        return handler.never_written.map(crate::i18n::tr);
    };
    match io.save {
        Save::Never(why) => Some(crate::i18n::tr(why)),
        Save::Writes(_) | Save::Elsewhere(_) => None,
    }
}

pub(in crate::state) fn resource_image_for(
    kind: DocumentKind,
    data: &[u8],
) -> Option<Arc<document::ResourceImage>> {
    kind.resource_type()?;

    let info =
        <or_io::container::resource::Rsc7 as or_io::container::resource::ResourceEnvelope>::open(
            data,
        )
        .ok()?;
    let virtual_size = info.virtual_size as usize;

    tracing::debug!(
        kind = kind.label(),
        compressed = data.len(),
        decompressed = info.data.len(),
        virtual_size,
        "kept the resource image"
    );

    Some(Arc::new(document::ResourceImage {
        data: info.data,
        virtual_size,
        seal: info.seal,
    }))
}

/// The built-in description of a document's declared format at the target its RSC7 version names, and that target's root type.
pub fn described_root(doc: &crate::state::Document) -> Option<(Arc<or_io::desc::Pack>, String)> {
    // ⚠ The format first: a kind with none (a folder, a game root) never has an image to ask for.
    let format = or_io::gta5::formats::format(doc.kind().extension())?;
    let Some(image) = doc.resource.as_ref() else {
        doc.ask_for_image();
        return None;
    };
    described_for(format, image)
}

/// [`described_root`] for `format` and an image no document holds.
pub(in crate::state) fn described_for(
    format: &or_io::gta5::formats::Format,
    image: &document::ResourceImage,
) -> Option<(Arc<or_io::desc::Pack>, String)> {
    let target = format.target_of_version(image.seal.version()).ok()?;
    let described = format
        .description(target)
        .and_then(|pack| Ok((pack, format.root_name(target)?)));
    match described {
        Ok(described) => Some(described),
        Err(error) => {
            tracing::warn!(ext = format.ext, %error, "a declared format has no description");
            None
        }
    }
}

pub(in crate::state) fn parse_payload_from_path(
    gta6: &crate::state::gta6::session::Gta6Session,
    path: &std::path::Path,
    kind: DocumentKind,
    crypto: std::sync::Arc<dyn or_io::container::RpfCryptoProvider>,
) -> std::result::Result<(DocPayload, Option<Arc<document::ResourceImage>>), OpenError> {
    if let Some((archive, offset)) = crate::state::rpf::rpf9_scan::scanned_body(path) {
        return Ok((
            crate::state::rpf::rpf9_scan::read_body(gta6, path, archive, offset)?,
            None,
        ));
    }
    if matches!(kind, DocumentKind::Text) {
        let data = std::fs::read(path).map_err(|e| format!("Read error: {e}"))?;
        return Ok((text_payload_with(gta6, path, data), None));
    }
    // ⚠ Before the whole read: a GTA VI archive can be tens of gigabytes, and is scanned instead, as is the tab of one read again.
    if matches!(kind, DocumentKind::Rpf | DocumentKind::Rpf9) {
        // Where a key opens its table it is the tree every archive opens as, and no scan runs.
        if let Some(tree) = crate::state::rpf::archive_open::gta6_tree(&gta6.rpf9, path) {
            return Ok((tree, None));
        }
        // Else its scan lists it, and a toast says why.
        crate::state::rpf::rpf9_scan::rpf9_table::offer(&gta6.rpf9, path);
        if let Some(scan) = crate::state::rpf::rpf9_scan::Rpf9ScanDocument::open(path)? {
            return Ok((DocPayload::Rpf9(Arc::new(scan)), None));
        }
    }
    // ⚠ Never read whole: a pack can be gigabytes, and a texture is read only when it is shown.
    if matches!(kind, DocumentKind::Ttpf) {
        let ttpf = crate::state::ttpf_document::TtpfDocument::open_with(
            path,
            gta6.ttpf.clone(),
            gta6.install.clone(),
        )
        .map_err(|e| format!("Parse error: {e}"))?;
        return Ok((DocPayload::Ttpf(Arc::new(ttpf)), None));
    }
    let data = std::fs::read(path).map_err(|e| format!("Read error: {e}"))?;
    let payload = parse_payload_with(gta6, path, kind, &data, crypto)?;
    Ok((payload, resource_image_for(kind, &data)))
}

/// The target an RSC7 file's version names for the format its extension names, and the version.
pub(in crate::state) fn read_file_generation(
    path: &std::path::Path,
) -> Option<(or_io::Generation, u32)> {
    use std::io::Read;

    let mut header = [0u8; 16];
    let mut file = std::fs::File::open(path).ok()?;
    // A short read is not an error here: a file too small to hold an RSC7
    // header is simply not a paged resource.
    let read = file.read(&mut header).ok()?;
    let ext = path.extension()?.to_str()?;
    let version = rsc7_version(&header[..read])?;
    let target = or_io::gta5::formats::format(ext)?
        .target_of_version(version)
        .ok()?;
    Some((target, version))
}

fn rsc7_version(data: &[u8]) -> Option<u32> {
    use or_io::container::resource::{ResourceEnvelope, Rsc7};
    Rsc7::peek(data).ok().map(|seal| seal.version())
}

pub(in crate::state) fn parse_payload(
    path: &std::path::Path,
    kind: DocumentKind,
    data: &[u8],
    crypto: std::sync::Arc<dyn or_io::container::RpfCryptoProvider>,
) -> std::result::Result<DocPayload, String> {
    parse_payload_with(&Default::default(), path, kind, data, crypto).map_err(String::from)
}

/// Why a file did not open: no reader is registered for its kind, or the reader's own words.
#[derive(Debug, thiserror::Error)]
pub(in crate::state) enum OpenError {
    #[error("No reader registered for {resource} ({})", .target.slug())]
    NoReader {
        resource: or_io::container::resource::ResourceType,
        target: or_io::Generation,
    },
    #[error("{0}")]
    Refused(String),
}

impl From<String> for OpenError {
    fn from(why: String) -> Self {
        Self::Refused(why)
    }
}

impl From<OpenError> for String {
    fn from(error: OpenError) -> Self {
        error.to_string()
    }
}

pub(in crate::state) fn parse_payload_with(
    gta6: &crate::state::gta6::session::Gta6Session,
    path: &std::path::Path,
    kind: DocumentKind,
    data: &[u8],
    crypto: std::sync::Arc<dyn or_io::container::RpfCryptoProvider>,
) -> std::result::Result<DocPayload, OpenError> {
    if let Some(save) = sniffed_save(&gta6.bodies, data) {
        return Ok(save);
    }
    if let Some(resource) = kind.resource_type() {
        let target = or_io::gta5::formats::target_of_bytes(resource.extension(), data)
            .unwrap_or(or_io::Generation::Gen8);
        let handler = payload_handlers::handler_for(resource, target)
            .ok_or(OpenError::NoReader { resource, target })?;
        return handler.open(path, data).map_err(OpenError::Refused);
    }
    let opening = Opening { gta6, path, crypto };
    let read = match kind_io(kind).map(|io| io.open) {
        Some(Step::Runs(open)) => open(&opening, data),
        Some(Step::Refuses(why)) => Err(crate::i18n::tr(why).to_string()),
        None => Err(unhandled(kind, "reader")),
    };
    read.map_err(OpenError::Refused)
}

/// The GTA VI save `data` start as and read as, under whatever name they came: a save has no
/// extension of its own, and one that does not read is left to the reader its name picks.
fn sniffed_save(
    bodies: &crate::state::gta6::bodies::BodiesSession,
    data: &[u8],
) -> Option<DocPayload> {
    (save::is_save(data).then(|| save::open(bodies, data).ok())).flatten()
}

/// The text `bytes` decode to, or their hex view under the reason they are not text.
/// Bytes a text extension names: a metadata document where they read as one, else text or bytes.
pub(in crate::state) fn text_payload(path: &std::path::Path, data: Vec<u8>) -> DocPayload {
    text_payload_with(&Default::default(), path, data)
}

pub(in crate::state) fn text_payload_with(
    gta6: &crate::state::gta6::session::Gta6Session,
    path: &std::path::Path,
    data: Vec<u8>,
) -> DocPayload {
    if let Some(save) = sniffed_save(&gta6.bodies, &data) {
        return save;
    }
    match DocumentKind::Text.refine_with_bytes(&data) {
        DocumentKind::Meta => DocPayload::Meta(document::MetaDocument::from_bytes_with(
            data,
            gta6.install.clone(),
            gta6.rpf9.clone(),
        )),
        _ => text_or_hex(path, data),
    }
}

fn text_or_hex(path: &std::path::Path, bytes: Vec<u8>) -> DocPayload {
    match document::TextDocument::open(path, &bytes) {
        Ok(text) => DocPayload::Text(text),
        Err(banner) => DocPayload::Hex(document::HexDocument { bytes, banner }),
    }
}

/// Whether bytes no extension names are text: a UTF-16 byte order mark, or UTF-8 with no NUL in the first 8 KiB.
pub(in crate::state) fn is_text(bytes: &[u8]) -> bool {
    if bytes.starts_with(&[0xFF, 0xFE]) || bytes.starts_with(&[0xFE, 0xFF]) {
        return true;
    }
    !bytes[..bytes.len().min(8192)].contains(&0)
        && std::str::from_utf8(bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes)).is_ok()
}

/// The banner over a file whose name no reader claims.
/// `payload` with what its first frames make already made, on the loader rather than the UI thread, and a particle list's
/// rules copied for the simulation.
///
/// ⚠ A metadata document's check writes the whole document: 100 ms of a 1 MB body's first frame. The frame that first
/// previews an effect of a particle list otherwise copies its rules: 90 ms for `core.ypt`.
pub(in crate::state) fn validated(
    mut payload: DocPayload,
) -> (DocPayload, Option<Arc<or_io::gta5::PtxFxList>>) {
    let rules = match &mut payload {
        DocPayload::Meta(meta) => {
            meta.refresh_validation();
            None
        }
        DocPayload::Resource(or_io::Asset::Particles(list)) => {
            Some(or_simulation::manager::rules_from(list))
        }
        _ => None,
    };
    (payload, rules)
}

pub(in crate::state) fn no_reader(path: &std::path::Path) -> String {
    let name = path
        .file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy();
    format!("OpenRage has no reader for {name}, so it opens as its bytes")
}

pub(in crate::state) fn serialize_payload(
    payload: &DocPayload,
    rpf_mode: RpfOutputMode,
    crypto: std::sync::Arc<dyn or_io::container::RpfCryptoProvider>,
) -> std::result::Result<Vec<u8>, String> {
    if let Some(handler) = payload_handlers::handler_for_payload(payload) {
        return handler.save(payload);
    }
    let kind = payload.kind();
    match kind_io(kind).map(|io| io.save) {
        Some(Save::Writes(write)) => write(payload, &Saving { rpf_mode, crypto }),
        Some(Save::Never(why) | Save::Elsewhere(why)) => Err(crate::i18n::tr(why).to_string()),
        None => Err(unhandled(kind, "writer")),
    }
}

/// Whether OpenRage rewrites a file of this name when it saves one.
///
/// ⚠ An archive is left out: rebuilding one re-encrypts it in the output mode
/// the settings name, which is a choice about the archive and not a fix to it.
pub(in crate::state) fn has_canonical_form(name: &str) -> bool {
    DocumentKind::from_path(std::path::Path::new(name)).is_some_and(|k| k != DocumentKind::Rpf)
}

/// [`serialize_payload`], rewriting a count a resource states against its run as `repair` allows, and each count it rewrote.
pub(in crate::state) fn serialize_payload_repairing(
    payload: &DocPayload,
    rpf_mode: RpfOutputMode,
    crypto: std::sync::Arc<dyn or_io::container::RpfCryptoProvider>,
    repair: Repair,
) -> std::result::Result<(Vec<u8>, Vec<String>), String> {
    if let Some(handler) = payload_handlers::handler_for_payload(payload) {
        return (handler.serialize)(payload, repair);
    }
    serialize_payload(payload, rpf_mode, crypto).map(|bytes| (bytes, Vec::new()))
}

/// The bytes saving `data`, opened as `name` and left unedited, writes; `None` where nothing reads and writes it.
pub(in crate::state) fn canonical_form(name: &str, data: &[u8]) -> Option<Vec<u8>> {
    canonical_form_repairing(name, data).map(|(bytes, _)| bytes)
}

/// [`canonical_form`] with OpenRage's fixes applied, which repairs a count only losslessly, and each count it rewrote.
pub(in crate::state) fn canonical_form_repairing(
    name: &str,
    data: &[u8],
) -> Option<(Vec<u8>, Vec<String>)> {
    if !has_canonical_form(name) {
        return None;
    }
    let path = std::path::Path::new(name);
    let kind = DocumentKind::from_path(path)?.refine_with_bytes(data);
    let crypto: Arc<dyn or_io::container::RpfCryptoProvider> =
        Arc::new(or_io::container::NoOpCryptoProvider::new());
    let payload = parse_payload(path, kind, data, Arc::clone(&crypto)).ok()?;
    serialize_payload_repairing(&payload, RpfOutputMode::Open, crypto, Repair::Lossless).ok()
}

pub(in crate::state) fn serialize_archive_records(
    records: Vec<(String, Vec<u8>, bool)>,
    rpf_mode: RpfOutputMode,
    crypto: Arc<dyn or_io::container::RpfCryptoProvider>,
) -> std::result::Result<Vec<u8>, String> {
    use or_io::container::rpf::{NoOpCryptoProvider, RpfEncryption};

    let (encryption, keys): (RpfEncryption, Arc<dyn or_io::container::RpfCryptoProvider>) =
        match rpf_mode {
            RpfOutputMode::Open => (RpfEncryption::Open, Arc::new(NoOpCryptoProvider::new())),
            RpfOutputMode::Aes => {
                if crypto.supports(RpfEncryption::Aes) {
                    (RpfEncryption::Aes, crypto)
                } else {
                    tracing::warn!("AES output requested but no keys loaded; falling back to OPEN");
                    (RpfEncryption::Open, Arc::new(NoOpCryptoProvider::new()))
                }
            }
            RpfOutputMode::Ng => {
                if crypto.supports(RpfEncryption::Ng) {
                    (RpfEncryption::Ng, crypto)
                } else {
                    tracing::warn!("NG output requested but no keys loaded; falling back to OPEN");
                    (RpfEncryption::Open, Arc::new(NoOpCryptoProvider::new()))
                }
            }
        };
    archive_from_records(records, encryption, keys)
}

/// An archive of `records` under `encryption`, where a path ending in `/` is an empty folder.
pub(in crate::state) fn archive_from_records(
    records: Vec<(String, Vec<u8>, bool)>,
    encryption: or_io::container::rpf::RpfEncryption,
    keys: Arc<dyn or_io::container::RpfCryptoProvider>,
) -> std::result::Result<Vec<u8>, String> {
    let mut builder = or_io::container::rpf::RpfBuilder::default().encrypted(encryption, keys);
    for (path, bytes, _is_resource) in records {
        let added = match path.strip_suffix('/') {
            Some(folder) => builder.mkdir(folder),
            None => builder.insert_with(&path, bytes, should_compress_path(&path)),
        };
        added.map_err(|e| e.to_string())?;
    }
    builder.to_bytes().map_err(|e| e.to_string())
}

/// A blank payload built from a compiled default.
pub(in crate::state) fn empty_payload_for_kind(kind: DocumentKind) -> Option<DocPayload> {
    if let Some(resource) = kind.resource_type() {
        if let Some(handler) = payload_handlers::handler_for(resource, or_io::Generation::Gen8) {
            return Some((handler.empty)());
        }
    }

    empty_non_resource_payload(kind)
}

/// The blank of a non-paged kind's row, which logs a kind with no row and is
/// quiet for a row with no blank, since the menu asks every frame.
///
/// ⚠ `None` rather than a text document for a kind with no row: a text
/// fallback gives `File ▸ New ▸ Whatever` a tab that claims to be a
/// `.whatever` and is a text file.
fn empty_non_resource_payload(kind: DocumentKind) -> Option<DocPayload> {
    match kind_io(kind) {
        Some(io) => io.blank.map(|blank| blank()),
        None => {
            tracing::error!("{}", unhandled(kind, "blank payload"));
            None
        }
    }
}

/// Why this build cannot author a `kind`, or `None` if it can.
///
/// ⚠ **The create-new menu must ask this rather than reimplement it.** Two
/// copies of "can we author this" drift into an offer whose click refuses.
/// `nothing_offered_would_refuse_if_clicked` holds the offer and the attempt
/// to one question.
pub(in crate::state) fn why_not_authorable(kind: DocumentKind) -> Option<String> {
    // ⚠ No handler is a refusal: `None` from this function means *can author*,
    // so a `?` here would offer a registered format nothing implements.
    if let Some(resource) = kind.resource_type() {
        if payload_handlers::handler_for(resource, or_io::Generation::Gen8).is_none() {
            return Some(format!(
                "nothing in this build implements .{}",
                kind.extension()
            ));
        }
    }
    // A non-paged kind is asked too: `.fxc` is read-only, so answering `None`
    // here would offer a create-new row whose click refuses.
    authoring_verdict(kind)
}

/// The remembered outcome of actually authoring a blank `kind`, memoised
/// because the menu is drawn every frame and a blank `.ydd` is real work.
fn authoring_verdict(kind: DocumentKind) -> Option<String> {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};

    /// The value is the refusal, or `None` for success.
    type Tried = Mutex<HashMap<DocumentKind, Option<String>>>;
    static TRIED: OnceLock<Tried> = OnceLock::new();

    let cache = TRIED.get_or_init(|| Mutex::new(HashMap::new()));

    if let Some(verdict) = lock(cache).get(&kind) {
        return verdict.clone();
    }

    // ⚠ `author_blank` rather than `empty_file_bytes_for_kind`, which asks *this*
    // function first — and would recurse.
    let verdict = author_blank(kind).err();
    lock(cache).insert(kind, verdict.clone());
    verdict
}

pub(in crate::state) fn empty_file_bytes_for_kind(kind: DocumentKind) -> Result<Vec<u8>, String> {
    author_blank(kind)
}

/// Author a blank `kind`, for real.
///
/// The menu's verdict from [`why_not_authorable`] is this function's error, so
/// this must not ask that function back.
fn author_blank(kind: DocumentKind) -> Result<Vec<u8>, String> {
    if let Some(resource) = kind.resource_type() {
        if let Some(handler) = payload_handlers::handler_for(resource, or_io::Generation::Gen8) {
            return handler.save(&(handler.empty)());
        }
    }
    match kind_io(kind).map(|io| io.blank_bytes) {
        Some(Step::Runs(blank)) => blank(),
        Some(Step::Refuses(why)) => Err(crate::i18n::tr(why).to_string()),
        None => Err(unhandled(kind, "empty byte form")),
    }
}

pub(in crate::state) fn unique_child_name(
    session: &RpfEditSession,
    parent: RpfNodeId,
    stem: &str,
    ext: &str,
) -> String {
    let siblings: std::collections::HashSet<String> = session
        .children_of(parent)
        .into_iter()
        .filter_map(|id| session.node(id).map(|n| n.name.to_ascii_lowercase()))
        .collect();
    // ⚠ A folder on disk the tree has not scanned holds names the tree does not list.
    let disk = session.node(parent).and_then(|n| match &n.backing {
        RpfNodeBacking::DiskFolder { fs_path, .. } => Some(fs_path.as_path()),
        _ => None,
    });
    let free = |name: &str| {
        !siblings.contains(&name.to_ascii_lowercase())
            && disk.is_none_or(|dir| dir.join(name).symlink_metadata().is_err())
    };
    let candidate = format!("{stem}.{ext}");
    if free(&candidate) {
        return candidate;
    }
    for n in 1u32..10_000 {
        let c = format!("{stem}{n}.{ext}");
        if free(&c) {
            return c;
        }
    }
    format!("{stem}.{ext}")
}

pub(in crate::state) fn should_compress_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    !(lower.ends_with(".bik")
        || lower.ends_with(".awc")
        || lower.ends_with(".gxt")
        || lower.ends_with(".rpf"))
}

/// Write `data` to `path`, keeping a copy of whatever was there **first**.
///
/// ⚠ The `.bak` is taken only when none exists, so it holds the file from
/// before OpenRage touched it. Copying on every save leaves it holding the
/// previous edit, and the original is gone by the second save. A stale `.bak`
/// is therefore never refreshed.
pub(in crate::state) fn atomic_write_with_backup(
    path: &PathBuf,
    data: &[u8],
) -> std::io::Result<()> {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("bin")
        .to_string();

    if path.exists() {
        let backup_path = path.with_extension(format!("{}.bak", ext));
        if !backup_path.exists() {
            if let Err(e) = std::fs::copy(path, &backup_path) {
                tracing::warn!(
                    error = %e,
                    backup_path = %backup_path.display(),
                    "Failed to create backup file (continuing with save)"
                );
            }
        }
    }

    let temp_path = path.with_extension(format!("{}.tmp", ext));
    std::fs::write(&temp_path, data)?;

    #[cfg(target_os = "windows")]
    if path.exists() {
        std::fs::remove_file(path)?;
    }

    std::fs::rename(&temp_path, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn no_crypto() -> Arc<dyn or_io::container::RpfCryptoProvider> {
        Arc::new(or_io::container::NoOpCryptoProvider::new())
    }

    /// An archive's path in a folder that goes when the first of the pair drops.
    fn scratch(name: &str) -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::Builder::new()
            .prefix(&format!("openrage-bak-{name}-"))
            .tempdir()
            .expect("scratch dir");
        let path = dir.path().join("archive.rpf");
        (dir, path)
    }

    /// The backup holds what was there **before OpenRage**, across any number
    /// of saves.
    ///
    /// ⚠ Three saves and a check of the bytes: a copy-every-time backup passes
    /// a two-save test that only checks a `.bak` exists.
    #[test]
    fn a_backup_is_taken_once_and_holds_the_original() {
        let (_scratch, path) = scratch("once");
        std::fs::write(&path, b"shipped").expect("seed");

        atomic_write_with_backup(&path, b"edit-one").expect("first save");
        atomic_write_with_backup(&path, b"edit-two").expect("second save");
        atomic_write_with_backup(&path, b"edit-three").expect("third save");

        let backup = path.with_extension("rpf.bak");
        assert_eq!(
            std::fs::read(&path).expect("the file"),
            b"edit-three",
            "the last save must be what is on disk"
        );
        assert_eq!(
            std::fs::read(&backup).expect("the backup"),
            b"shipped",
            "the backup must still hold the bytes from before the first save. \
             Holding `edit-two` means the copy is happening every time, which \
             cuts the seatbelt at the second use — the state this was fixed from."
        );
    }

    /// The temporary file does not survive a successful write.
    #[test]
    fn the_atomic_temporary_does_not_outlive_the_write() {
        let (_scratch, path) = scratch("tmp");
        std::fs::write(&path, b"before").expect("seed");
        atomic_write_with_backup(&path, b"after").expect("write");

        assert!(
            !path.with_extension("rpf.tmp").exists(),
            "a leftover .tmp beside every saved archive is litter a user has to \
             clean up and cannot tell from a real file"
        );
    }

    /// What replaces the compiler's exhaustiveness check on [`kind_io`]'s match.
    ///
    /// ⚠ A new [`DocumentKind`] variant breaks the build only in `document`
    /// (measured: four errors, all four there), never here: it falls into
    /// the match's catch-all and becomes a format
    /// that is offered in the Open dialog, opens to an error and creates
    /// nothing.
    /// Save is greyed for a kind exactly when its row, or its payload handler's, has no save, and the save refuses in the same words.
    #[test]
    fn a_kind_is_never_written_exactly_when_its_row_has_no_save() {
        let _english = crate::i18n::pin("en");
        for &kind in DocumentKind::NAMED {
            let Some(io) = kind_io(kind) else {
                assert!(never_written(kind).is_none(), "{kind:?} has no row");
                continue;
            };
            let no_save = match io.save {
                Save::Never(why) => Some(crate::i18n::tr(why)),
                Save::Writes(_) | Save::Elsewhere(_) => None,
            };
            assert_eq!(
                never_written(kind),
                no_save,
                "{kind:?}: Save is greyed by one answer and the row's save gives another"
            );
        }
        for handler in payload_handlers::HANDLERS {
            let kind = DocumentKind::for_resource(handler.id.resource);
            let no_save = handler.never_written.map(crate::i18n::tr);
            assert_eq!(
                never_written(kind),
                no_save,
                "{:?}: Save is greyed by one answer and the handler's row gives another",
                handler.id
            );
            if let Some(why) = no_save {
                assert_eq!(
                    handler.save(&(handler.empty)()).err().as_deref(),
                    Some(why),
                    "{:?}: the save refuses in other words than grey Save",
                    handler.id
                );
            }
        }
        let hex = DocPayload::Hex(document::HexDocument {
            bytes: vec![0],
            banner: String::new(),
        });
        assert_eq!(
            serialize_payload(&hex, RpfOutputMode::Open, no_crypto())
                .err()
                .as_deref(),
            never_written(DocumentKind::Hex),
            "the save refuses in the words that grey Save"
        );
    }

    #[test]
    fn a_named_kind_never_falls_through_these_matches() {
        for &kind in DocumentKind::NAMED {
            let probe = std::path::PathBuf::from(format!("probe.{}", kind.extension()));

            // Empty bytes are not a valid file of any format, so a real
            // reader is expected to refuse them. What must not happen is
            // being refused because no arm names the kind.
            if let Err(error) = parse_payload(&probe, kind, &[], no_crypto()) {
                assert_ne!(
                    error,
                    unhandled(kind, "reader"),
                    "{kind:?} falls through `parse_payload`, so opening one \
                     fails with a message instead of reading the file"
                );
            }

            if let Err(error) = empty_file_bytes_for_kind(kind) {
                assert_ne!(
                    error,
                    unhandled(kind, "empty byte form"),
                    "{kind:?} falls through `empty_file_bytes_for_kind`, so \
                     `New ▸` inside an archive cannot create one"
                );
            }

            // A paged format's blank is its handler's, and a kind
            // `why_not_authorable` refuses (`.fxc`) is never offered, so neither
            // owes a compiled blank here.
            if kind.resource_type().is_none() {
                if why_not_authorable(kind).is_some() {
                    continue;
                }
                let blank = empty_payload_for_kind(kind).unwrap_or_else(|| {
                    panic!(
                        "{kind:?} falls through `empty_non_resource_payload`, \
                         so `File ▸ New` opens nothing for it"
                    )
                });
                if let Err(error) = serialize_payload(&blank, RpfOutputMode::Open, no_crypto()) {
                    assert_ne!(
                        error,
                        unhandled(blank.kind(), "writer"),
                        "{kind:?} falls through `serialize_payload`, so it \
                         opens and cannot be saved"
                    );
                }
            }
        }
    }
}
