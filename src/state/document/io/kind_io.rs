//! One row per non-paged kind: how its bytes open, how it saves, and the blank File ▸ New makes.

use super::*;

/// Why a `.fxc` has no write path, said once so the offer and the attempt say
/// the same thing.
///
/// The DXBC blobs in a `.fxc` are `fxc.exe`'s output, and `or-shader-tool`
/// bakes rather than rewrites them.
const READ_ONLY_FXC: &str =
    tr_key!("a .fxc holds compiled shader bytecode; OpenRage reads one and does not write one");

const READ_ONLY_GTA6_SCRIPT: &str =
    tr_key!("a GTA VI script holds compiled bytecode; OpenRage reads one and does not write one");

const READ_ONLY_BIK: &str =
    tr_key!("a .bik is previewed and played; OpenRage writes no video, so it does not write one");

const NO_BLANK_GFX: &str =
    tr_key!("a .gfx is opened or imported from an SWF; OpenRage does not author an empty one");

const NO_BLANK_MRF: &str =
    tr_key!("a .mrf is opened and saved as it was read; OpenRage does not author an empty one");

const NO_BLANK_DDS: &str = tr_key!(
    "a .dds is opened and its pixels replaced from an image; OpenRage does not author an empty one"
);

const NO_BLANK_AWC: &str =
    tr_key!("an .awc is opened and its streams replaced; OpenRage does not author an empty one");

const NO_BLANK_WORLD_DAT: &str =
    tr_key!("a binary world .dat is opened from the game; OpenRage does not author an empty one");
const READ_ONLY_HEX: &str = tr_key!("a file no reader opens is shown as its bytes, read-only");
const NO_BLANK_TTPF: &str = tr_key!(
    "a GTA VI texture pack is opened, its textures replaced and saved; OpenRage does not author an empty one"
);
const TTPF_FROM_DISK: &str =
    tr_key!("a GTA VI texture pack opens from its own file, which is read a texture at a time");
const READ_ONLY_RPF9: &str = tr_key!(
    "a GTA VI archive is scanned for the bodies stored in the clear and shown; OpenRage does not write one"
);
const RPF9_FROM_DISK: &str =
    tr_key!("a GTA VI archive opens from its own file, which is scanned a slice at a time");
const READ_ONLY_GTA6_ANIM: &str = tr_key!(
    "a GTA VI animation resource opened from a scan is saved once edited, as a loose resource; any other is read and shown"
);
const GTA6_ANIM_FROM_SCAN: &str = tr_key!(
    "a GTA VI animation resource opens only from a scan of the archive that holds it, or from the audio stream that stores it"
);

/// A GTA VI animation resource stored whole in an RSC8 of version 65, as an audio stream stores one.
fn stored_gta6_anim(data: &[u8]) -> std::result::Result<DocPayload, String> {
    use or_io::container::rpf::rsc8::Rsc8;
    let rsc = Rsc8::from_bytes(data)
        .ok()
        .filter(|rsc| rsc.resource_id() == or_io::gta6::anim::RSC8_VERSION)
        .ok_or_else(|| crate::i18n::tr(GTA6_ANIM_FROM_SCAN).to_string())?;
    let section = &rsc.data()[..rsc.virtual_size().min(rsc.data().len())];
    // A body stored as it is, as every audio stream's is, keeps its section, so its edits save.
    let kept = (data.get(5).is_some_and(|c| c & 0x1F == 0x1F)).then(|| {
        Arc::new(or_io::container::rpf::Rpf9Sections {
            form: or_io::container::rpf::Rpf9Form::StoredRsc8 { config: data[7] },
            virtual_section: section.to_vec(),
            physical: Vec::new(),
        })
    });
    or_io::gta6::anim::read_stored(section)
        .map(|mut resource| {
            resource.sections = kept;
            DocPayload::Gta6Anim(Arc::new(resource))
        })
        .map_err(|e| {
            tr!(
                "GTA VI's animation reader does not read this body: {e}",
                e = e
            )
        })
}
const READ_ONLY_GTA6_DRAWABLE: &str = tr_key!(
    "a GTA VI drawable is written only once its materials are edited, as a loose resource of its own"
);
const GTA6_DRAWABLE_FROM_SCAN: &str =
    tr_key!("a GTA VI drawable opens only from a scan of the archive that holds it");
const GTA6_TEXT_SAVE: &str = tr_key!(
    "a GTA VI text table opens from a scan or a loose resource, and saves as a loose resource or as GTA V's text table"
);
const READ_ONLY_GTA6_AUDIO_DATA: &str = tr_key!(
    "GTA VI audio game data is read only: a new or renamed item needs a name in its encrypted name table"
);
const EXPRESSIONS_FROM_SCAN: &str = tr_key!(
    "a GTA VI expression set opens only from a scan of the archive that holds it, and Save As writes the body as it is stored"
);
const GTA6_SAVE_FROM_FILE: &str = tr_key!(
    "a GTA VI save opens from a file that starts with JSAV or ASAV, and no blank one is made"
);
const NO_FILE_COMPARE: &str =
    tr_key!("a comparison is made from two files and shown, and is never a file of its own");

const NO_BLANK_DAT_TABLE: &str =
    tr_key!("a cache file, metadata.dat or the audio sector grid is opened from the game; OpenRage does not author an empty one");
const NO_BLANK_REL: &str =
    tr_key!("a .rel is opened and saved as it was read; OpenRage does not author an empty one");
const NO_BLANK_NAME_TABLE: &str = tr_key!(
    "a .nametable names what its .dat holds; OpenRage opens one and does not author an empty one"
);

/// What a non-paged kind does at each step of a document's life, one row per kind; a paged kind's is its [`payload_handlers::PayloadHandler`].
pub(super) struct KindIo {
    /// The document a file's bytes hold.
    pub(super) open: Step<OpenFn>,
    pub(super) save: Save,
    /// The document File ▸ New opens; `None` where it opens none.
    pub(super) blank: Option<fn() -> DocPayload>,
    /// The bytes New ▸ inside an archive writes.
    pub(super) blank_bytes: Step<fn() -> Result<Vec<u8>, String>>,
}

type OpenFn = fn(&Opening<'_>, &[u8]) -> Result<DocPayload, String>;
type WriteFn = fn(&DocPayload, &Saving) -> Result<Vec<u8>, String>;

/// A step a kind takes, or the `tr_key!` reason it refuses it.
pub(super) enum Step<F> {
    Runs(F),
    Refuses(&'static str),
}

/// How a kind's document becomes bytes.
pub(super) enum Save {
    Writes(WriteFn),
    /// Never written: Save and Save as… are greyed with this reason, and a save refuses with it.
    Never(&'static str),
    /// Written only by its own path, a GTA VI body's save: Save stays offered, and a save of the document's bytes refuses with this reason.
    Elsewhere(&'static str),
}

/// What opening a non-paged kind's bytes reads beside them.
pub(super) struct Opening<'a> {
    pub(super) gta6: &'a crate::state::gta6::session::Gta6Session,
    pub(super) path: &'a std::path::Path,
    pub(super) crypto: Arc<dyn or_io::container::RpfCryptoProvider>,
}

/// What writing an archive reads beside its document.
pub(super) struct Saving {
    pub(super) rpf_mode: RpfOutputMode,
    pub(super) crypto: Arc<dyn or_io::container::RpfCryptoProvider>,
}

/// A [`Save::Writes`] of the payload variant `$variant`.
macro_rules! writes {
    ($variant:ident, |$doc:pat_param, $saving:pat_param| $body:expr) => {
        Save::Writes(|payload, $saving| match payload {
            DocPayload::$variant($doc) => $body,
            other => Err(unhandled(other.kind(), "writer")),
        })
    };
}

/// The row of a kind no paged format names, or `None` for a paged or registered kind.
pub(super) fn kind_io(kind: DocumentKind) -> Option<KindIo> {
    use payload_handlers::{parse_error, save_error};
    use DocumentKind as K;
    use Step::{Refuses, Runs};

    let read_only = |why| KindIo {
        open: Refuses(why),
        save: Save::Never(why),
        blank: None,
        blank_bytes: Refuses(why),
    };
    let row = match kind {
        K::Gxt2 => KindIo {
            open: Runs(|_, data| {
                Gxt2::from_bytes(data)
                    .map(DocPayload::Gxt2)
                    .map_err(parse_error)
            }),
            save: writes!(Gxt2, |v, _| v.to_bytes().map_err(save_error)),
            blank: Some(|| DocPayload::Gxt2(Gxt2::new())),
            blank_bytes: Runs(|| Gxt2::new().to_bytes().map_err(save_error)),
        },
        K::Ypdb => KindIo {
            open: Runs(|_, data| {
                (PoseMatcherDatabase::from_bytes(data).map(DocPayload::Ypdb)).map_err(parse_error)
            }),
            save: writes!(Ypdb, |v, _| v.to_bytes().map_err(save_error)),
            blank: Some(|| DocPayload::Ypdb(Default::default())),
            blank_bytes: Runs(|| {
                PoseMatcherDatabase::default()
                    .to_bytes()
                    .map_err(save_error)
            }),
        },
        K::Fxc => KindIo {
            open: Runs(|_, data| {
                or_io::gta5::shaders::fxc::GrcEffect::parse(data)
                    .map(|effect| {
                        DocPayload::Fxc(document::FxcDocument {
                            effect,
                            bytes: data.to_vec(),
                        })
                    })
                    .map_err(parse_error)
            }),
            ..read_only(READ_ONLY_FXC)
        },
        K::Rpf => KindIo {
            open: Runs(|opening, data| {
                use or_io::container::rpf::RpfArchive;
                let name = opening.path.file_name().and_then(|n| n.to_str());
                RpfArchive::from_bytes_with(data.to_vec(), name, Arc::clone(&opening.crypto))
                    .map_err(|e| e.to_string())
                    .and_then(RpfDocument::new)
                    .map(DocPayload::Rpf)
                    .map_err(parse_error)
            }),
            save: Save::Writes(save_tree),
            blank: Some(|| blank_tree(crate::state::rpf::session::RpfTreeKind::Archive)),
            blank_bytes: Runs(|| {
                (or_io::container::RpfBuilder::default().to_bytes()).map_err(save_error)
            }),
        },
        K::GameRoot => KindIo {
            open: Runs(|_, _| {
                Err("GameRoot documents are auto-created from the install folder, not loaded from disk"
                    .to_string())
            }),
            save: Save::Writes(save_tree),
            blank: Some(|| blank_tree(crate::state::rpf::session::RpfTreeKind::GameRoot)),
            blank_bytes: Runs(|| {
                Err(
                    "GameRoot documents have no on-disk byte form; cannot embed in an RPF"
                        .to_string(),
                )
            }),
        },
        K::Folder => KindIo {
            open: Runs(|_, _| {
                Err("Folder documents are created via File ▸ Open folder…, not loaded from disk as files"
                    .to_string())
            }),
            save: Save::Writes(save_tree),
            blank: Some(|| blank_tree(crate::state::rpf::session::RpfTreeKind::Folder)),
            blank_bytes: Runs(|| {
                Err(
                    "Folder documents have no on-disk byte form; cannot embed in an RPF"
                        .to_string(),
                )
            }),
        },
        K::Bik => KindIo {
            open: Runs(|_, data| Ok(DocPayload::Bik(crate::video::BikDocument::new(data)))),
            ..read_only(READ_ONLY_BIK)
        },
        K::Awc => KindIo {
            open: Runs(|_, data| crate::audio::AwcDocument::open(data).map(DocPayload::Awc)),
            save: writes!(Awc, |awc, _| awc.to_bytes()),
            blank: None,
            blank_bytes: Refuses(NO_BLANK_AWC),
        },
        K::HeightMap => KindIo {
            open: Runs(|_, data| {
                (or_io::height_map::HeightMap::from_bytes(data).map(DocPayload::HeightMap))
                    .map_err(parse_error)
            }),
            save: writes!(HeightMap, |map, _| map.to_bytes().map_err(save_error)),
            blank: None,
            blank_bytes: Refuses(NO_BLANK_WORLD_DAT),
        },
        K::DistantLights => KindIo {
            open: Runs(|_, data| {
                or_io::gta5::data::distant_lights::DistantLights::from_bytes(data)
                    .map(DocPayload::DistantLights)
                    .map_err(parse_error)
            }),
            save: writes!(DistantLights, |lights, _| lights
                .to_bytes()
                .map_err(save_error)),
            blank: None,
            blank_bytes: Refuses(NO_BLANK_WORLD_DAT),
        },
        K::WaterMap => KindIo {
            open: Runs(|_, data| {
                or_io::gta5::data::water_height::WaterMap::from_bytes(data)
                    .map(DocPayload::WaterMap)
                    .map_err(parse_error)
            }),
            save: writes!(WaterMap, |map, _| map.to_bytes().map_err(save_error)),
            blank: None,
            blank_bytes: Refuses(NO_BLANK_WORLD_DAT),
        },
        K::WorldBlanket => KindIo {
            open: Runs(|_, data| {
                or_io::gta5::data::world_blanket::WorldBlanket::from_bytes(data)
                    .map(DocPayload::WorldBlanket)
                    .map_err(parse_error)
            }),
            save: writes!(WorldBlanket, |blanket, _| blanket
                .to_bytes()
                .map_err(save_error)),
            blank: None,
            blank_bytes: Refuses(NO_BLANK_WORLD_DAT),
        },
        K::NavPrecalc => KindIo {
            open: Runs(|_, data| {
                or_io::gta5::data::nav_precalc::NavPrecalc::from_bytes(data)
                    .map(DocPayload::NavPrecalc)
                    .map_err(parse_error)
            }),
            save: writes!(NavPrecalc, |precalc, _| precalc
                .to_bytes()
                .map_err(save_error)),
            blank: None,
            blank_bytes: Refuses(NO_BLANK_WORLD_DAT),
        },
        K::DatTable => KindIo {
            open: Runs(|opening, data| {
                document::DatTable::open(opening.path, data).map(DocPayload::DatTable)
            }),
            save: writes!(DatTable, |table, _| table.save()),
            blank: None,
            blank_bytes: Refuses(NO_BLANK_DAT_TABLE),
        },
        K::Rel => KindIo {
            open: Runs(|opening, data| {
                document::RelDocument::open(opening.path, data).map(DocPayload::Rel)
            }),
            save: writes!(Rel, |rel, _| rel.to_bytes()),
            blank: None,
            blank_bytes: Refuses(NO_BLANK_REL),
        },
        K::NameTable => KindIo {
            open: Runs(|_, data| document::name_table_text(data).map(DocPayload::NameTable)),
            save: writes!(NameTable, |text, _| document::name_table_bytes(text)),
            blank: None,
            blank_bytes: Refuses(NO_BLANK_NAME_TABLE),
        },
        K::Gfx => KindIo {
            open: Runs(|_, data| {
                (or_io::gfx::GfxMovie::from_bytes(data).map(DocPayload::Gfx)).map_err(parse_error)
            }),
            save: writes!(Gfx, |movie, _| movie.to_bytes().map_err(save_error)),
            blank: None,
            blank_bytes: Refuses(NO_BLANK_GFX),
        },
        K::MoveNetwork => KindIo {
            open: Runs(|_, data| {
                (or_io::mrf::MvNetworkDef::from_bytes(data).map(DocPayload::MoveNetwork))
                    .map_err(parse_error)
            }),
            save: writes!(MoveNetwork, |network, _| network
                .to_bytes()
                .map_err(save_error)),
            blank: None,
            blank_bytes: Refuses(NO_BLANK_MRF),
        },
        K::Dds => KindIo {
            open: Runs(|opening, data| {
                or_io::dds::Dds::from_bytes(data)
                    .map_err(|e| e.to_string())
                    .and_then(|dds| {
                        let name = (opening.path.file_stem())
                            .and_then(|s| s.to_str())
                            .unwrap_or("texture");
                        document::dds::open(name, &dds)
                    })
                    .map(DocPayload::Dds)
                    .map_err(parse_error)
            }),
            save: writes!(Dds, |texture, _| document::dds::save(texture)),
            blank: None,
            blank_bytes: Refuses(NO_BLANK_DDS),
        },
        K::Ttpf => KindIo {
            open: Refuses(TTPF_FROM_DISK),
            save: writes!(Ttpf, |ttpf, _| ttpf.save()),
            blank: None,
            blank_bytes: Refuses(NO_BLANK_TTPF),
        },
        K::Rpf9 => KindIo {
            open: Refuses(RPF9_FROM_DISK),
            ..read_only(READ_ONLY_RPF9)
        },
        // An edited resource no scan holds, as an audio stream's, saves as the loose resource it is.
        K::Gta6Anim => KindIo {
            open: Runs(|_, data| stored_gta6_anim(data)),
            save: writes!(
                Gta6Anim,
                |r, _| match r.sections.as_deref().filter(|_| r.edited) {
                    Some(sections) => {
                        or_io::container::rpf::write_rpf9_resource(sections).map_err(save_error)
                    }
                    None => Err(crate::i18n::tr(READ_ONLY_GTA6_ANIM).to_string()),
                }
            ),
            blank: None,
            blank_bytes: Refuses(READ_ONLY_GTA6_ANIM),
        },
        K::Gta6Drawable => KindIo {
            open: Refuses(GTA6_DRAWABLE_FROM_SCAN),
            save: Save::Elsewhere(READ_ONLY_GTA6_DRAWABLE),
            blank: None,
            blank_bytes: Refuses(READ_ONLY_GTA6_DRAWABLE),
        },
        K::Gta6Text => KindIo {
            save: Save::Elsewhere(GTA6_TEXT_SAVE),
            ..read_only(GTA6_TEXT_SAVE)
        },
        K::Gta6AudioData => read_only(READ_ONLY_GTA6_AUDIO_DATA),
        K::Gta6Expressions => KindIo {
            save: Save::Elsewhere(EXPRESSIONS_FROM_SCAN),
            ..read_only(EXPRESSIONS_FROM_SCAN)
        },
        K::Gta6Save => KindIo {
            open: Runs(|opening, data| match save::is_save(data) {
                true => save::open(&opening.gta6.bodies, data),
                false => Err(crate::i18n::tr(GTA6_SAVE_FROM_FILE).to_string()),
            }),
            save: writes!(Gta6Save, |save, _| save.to_bytes()),
            blank: None,
            blank_bytes: Refuses(GTA6_SAVE_FROM_FILE),
        },
        K::Gta6Script => KindIo {
            open: Runs(|opening, data| document::gta6_script::open(&opening.gta6.script, data)),
            ..read_only(READ_ONLY_GTA6_SCRIPT)
        },
        K::Text => KindIo {
            open: Runs(|opening, data| Ok(text_or_hex(opening.path, data.to_vec()))),
            save: writes!(Text, |text, _| Ok(text.encode())),
            blank: Some(|| DocPayload::Text(document::TextDocument::empty())),
            blank_bytes: Runs(|| Ok(document::TextDocument::empty().encode())),
        },
        K::Meta => KindIo {
            open: Runs(|opening, data| {
                Ok(DocPayload::Meta(document::MetaDocument::from_bytes_with(
                    data.to_vec(),
                    opening.gta6.install.clone(),
                    opening.gta6.rpf9.clone(),
                )))
            }),
            save: writes!(Meta, |m, _| {
                crate::state::gta6::bodies::meta_save::meta_bytes(m, || {
                    crate::state::rpf::rpf9_scan::rpf9_table::keys(&m.rpf9).ok()
                })
                .map_err(|e| format!("meta serialize: {e}"))
            }),
            blank: Some(|| DocPayload::Meta(document::MetaDocument::empty())),
            blank_bytes: Runs(|| Ok(b"<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n".to_vec())),
        },
        K::Hex => KindIo {
            open: Runs(open_hex),
            ..read_only(READ_ONLY_HEX)
        },
        K::Compare => read_only(NO_FILE_COMPARE),
        _ => return None,
    };
    Some(row)
}

/// Bytes no name claims: a deciphered GTA VI script, a metadata document, a save, text, else the bytes themselves.
fn open_hex(opening: &Opening<'_>, data: &[u8]) -> Result<DocPayload, String> {
    let gta6 = opening.gta6;
    if let Some(script) = document::gta6_script::sniffed(&gta6.script, data) {
        return Ok(script);
    }
    if or_io::meta::binary::classify(data).is_meta() {
        return Ok(DocPayload::Meta(document::MetaDocument::from_bytes_with(
            data.to_vec(),
            gta6.install.clone(),
            gta6.rpf9.clone(),
        )));
    }
    if save::is_save(data) {
        return save::open(&gta6.bodies, data);
    }
    if is_text(data) {
        return Ok(DocPayload::Text(document::TextDocument::decode(data)));
    }
    Ok(DocPayload::Hex(document::HexDocument {
        bytes: data.to_vec(),
        banner: no_reader(opening.path),
    }))
}

/// An archive, a game root or a folder as the archive its edits make.
fn save_tree(payload: &DocPayload, saving: &Saving) -> Result<Vec<u8>, String> {
    let DocPayload::Rpf(v) = payload else {
        return Err(unhandled(payload.kind(), "writer"));
    };
    match crate::state::rpf::archive_open::tree_verbs::refused_tree(&v.session) {
        Some(why) => Err(why),
        None => serialize_archive_records(
            v.session.file_records()?,
            saving.rpf_mode,
            Arc::clone(&saving.crypto),
        ),
    }
}

fn blank_tree(tree_kind: crate::state::rpf::session::RpfTreeKind) -> DocPayload {
    DocPayload::Rpf(RpfDocument {
        session: RpfEditSession::empty(),
        expanded: std::collections::HashSet::from([0]),
        focused_node: None,
        tree_kind,
        entry_documents: std::collections::HashMap::new(),
    })
}
