pub(super) mod cache;
pub mod edit;
mod particle;
pub mod resolution;
pub(crate) mod rows;
pub(super) mod sky;
mod source;
pub(super) mod tiles;

use std::borrow::Cow;

use or_io::codec::texture::GrcTextureFormat;
use or_io::decl::{Gen8, Gen9};
use or_io::gta5::data::water_height::{WaterMap, WaterMapRefType};
use or_io::gta5::{gen8, gen9, PgDictionary, RmcDrawable};

use super::capabilities;
use super::document::DocPayload;
use super::selection::{DictPart, SelectionKey};

/// A texture the preview, the cache and the viewport read: a Legacy or an Enhanced owned entry.
// One lookup's answer, borrowed but for that view or a preview's copy, so the
// owned variant's size is not worth a box.
#[derive(Clone)]
#[allow(clippy::large_enum_variant)]
pub enum Texture<'p> {
    Owned(Cow<'p, gen8::GrcTexture>),
    Enhanced(Cow<'p, gen9::GrcTextureG9>),
}

impl Texture<'_> {
    fn pixels(&self) -> &dyn or_io::codec::texture::TextureSource {
        match self {
            Self::Owned(t) => t.as_ref(),
            Self::Enhanced(t) => t.as_ref(),
        }
    }

    pub fn name(&self) -> &str {
        match self {
            Self::Owned(t) => &t.name,
            Self::Enhanced(t) => &t.name,
        }
    }

    pub fn width(&self) -> u16 {
        match self {
            Self::Owned(t) => t.width,
            Self::Enhanced(t) => t.width,
        }
    }

    pub fn height(&self) -> u16 {
        match self {
            Self::Owned(t) => t.height,
            Self::Enhanced(t) => t.height,
        }
    }

    pub fn format(&self) -> GrcTextureFormat {
        self.pixels().pixel_format()
    }

    pub fn mip_count(&self) -> u8 {
        match self {
            Self::Owned(t) => t.mip_count,
            Self::Enhanced(t) => t.mip_levels,
        }
    }

    pub fn has_pixel_data(&self) -> bool {
        !self.pixels().payload().is_empty()
    }

    pub fn into_owned(self) -> Texture<'static> {
        match self {
            Self::Owned(t) => Texture::Owned(Cow::Owned(t.into_owned())),
            Self::Enhanced(t) => Texture::Enhanced(Cow::Owned(t.into_owned())),
        }
    }
}

impl or_io::codec::texture::TextureSource for Texture<'_> {
    fn pixel_format(&self) -> GrcTextureFormat {
        self.pixels().pixel_format()
    }

    fn is_srgb(&self) -> bool {
        self.pixels().is_srgb()
    }

    fn stored_size(&self) -> (u32, u32) {
        self.pixels().stored_size()
    }

    fn stored_levels(&self) -> u32 {
        self.pixels().stored_levels()
    }

    fn payload(&self) -> &[u8] {
        self.pixels().payload()
    }
}

/// A Legacy `.ytd`, as the owned dictionary it opens into.
pub fn legacy_dictionary(payload: &DocPayload) -> Option<&PgDictionary<gen8::GrcTexture>> {
    match payload {
        DocPayload::Resource(or_io::Asset::TextureDict(dict)) => Some(dict),
        _ => None,
    }
}

/// A Legacy `.ytd`'s owned dictionary, to edit.
pub fn legacy_dictionary_mut(
    payload: &mut DocPayload,
) -> Option<&mut PgDictionary<gen8::GrcTexture>> {
    match payload {
        DocPayload::Resource(or_io::Asset::TextureDict(dict)) => Some(dict),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextureSource {
    Document,

    Root,

    Entry { hash: u32 },
}

#[derive(Debug, Clone)]
pub struct DocumentTexture {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub format: GrcTextureFormat,

    pub selection_id: SelectionKey,
}

#[derive(Debug)]
pub enum TextureListing {
    Textures {
        textures: Vec<DocumentTexture>,
        source: TextureSource,
    },

    Nothing(&'static str),
}

#[derive(Debug)]
pub enum TextureResolution {
    Found { name: String, source: TextureSource },

    NotATexture(&'static str),

    Missing,
}

pub(super) const NO_DICTIONARY: &str = "Active document has no texture dictionary";

const NO_TEXTURES: &str = "This document has no textures";

const PICK_IN_TEXTURES_SECTION: &str = "Select one of its textures, under Textures";

const PICK_UNDER_A_DRAWABLE: &str = "Select one of its textures, under Drawable ▸ Textures";

pub const FRAGMENT_ENTRY_HASH: u32 = 0;

pub fn textures_in(payload: &DocPayload, selection: Option<SelectionKey>) -> TextureListing {
    match capabilities::for_payload(payload).and_then(|row| row.textures) {
        Some(list) => list(payload, selection),
        None => TextureListing::Nothing(NO_DICTIONARY),
    }
}

pub fn texture_for_selection(payload: &DocPayload, selection: SelectionKey) -> TextureResolution {
    match capabilities::for_payload(payload).and_then(|row| row.texture_for_selection) {
        Some(resolve) => resolve(payload, selection),
        None => TextureResolution::NotATexture(NO_TEXTURES),
    }
}

pub fn texture_at<'p>(
    payload: &'p DocPayload,
    source: TextureSource,
    name: &str,
) -> Option<Texture<'p>> {
    (capabilities::for_payload(payload)?.texture_at?)(payload, source, name)
}

pub fn texture_named<'p>(
    gta6: &super::gta6::session::Gta6Session,
    payload: &'p DocPayload,
    selection: Option<SelectionKey>,
    name: &str,
) -> Option<Texture<'p>> {
    (capabilities::for_payload(payload)?.texture_named?)(gta6, payload, selection, name)
}

/// The name of the one texture a document is, which the preview shows with nothing selected.
pub fn sole_texture(payload: &DocPayload) -> Option<String> {
    match payload {
        DocPayload::Dds(texture) => Some(texture.name.clone()),
        _ => None,
    }
}

/// What the picture [`document_image`] makes shows, for a document that offers one.
pub fn image_label(payload: &DocPayload) -> Option<&'static str> {
    match payload {
        DocPayload::HeightMap(_) => {
            Some("Each cell's maximum height, north at the top; black has none.")
        }
        DocPayload::WaterMap(_) => Some(
            "Each tile's first water body, north at the top: blue a river, cyan a lake, \
             yellow a pool, navy the ocean; black has none.",
        ),
        DocPayload::WorldBlanket(_) => Some(
            "Each cell's stated value as grey, white at the largest; row 0 at the top, \
             as stored, since the file states no orientation.",
        ),
        DocPayload::NavPrecalc(_) => Some(
            "Each cell's entry count as grey, white at the most, the cells laid out as \
             the square their count makes; row 0 at the top, as stored.",
        ),
        _ => None,
    }
}

/// The picture a document that is not a texture offers the texture workspace.
pub fn document_image(payload: &DocPayload) -> Option<or_io::codec::texture::RgbaImage> {
    match payload {
        DocPayload::HeightMap(map) => height_map_image(map),
        DocPayload::WaterMap(map) => water_map_image(map),
        DocPayload::WorldBlanket(blanket) => {
            grey_square(blanket.cells.iter().map(|&c| usize::from(c)).collect())
        }
        DocPayload::NavPrecalc(precalc) => {
            grey_square(precalc.cells.iter().map(|c| c.entries()).collect())
        }
        _ => None,
    }
}

/// `values` as a square of greys scaled to the largest; `None` unless their count is a square.
fn grey_square(values: Vec<usize>) -> Option<or_io::codec::texture::RgbaImage> {
    let side = values.len().isqrt();
    if side == 0 || side * side != values.len() {
        return None;
    }
    let max = values.iter().copied().max().unwrap_or(0).max(1);
    let data = values
        .iter()
        .flat_map(|&v| {
            let grey = (v * 255 / max) as u8;
            [grey, grey, grey, 0xFF]
        })
        .collect();
    Some(or_io::codec::texture::RgbaImage {
        width: side as u32,
        height: side as u32,
        data,
        is_srgb: false,
    })
}

fn water_map_image(map: &WaterMap) -> Option<or_io::codec::texture::RgbaImage> {
    let (cols, rows) = (map.num_tile_cols, map.num_tile_rows());
    if cols == 0 || rows == 0 {
        return None;
    }
    // Row 0 is the grid's north edge, so the rows stay in their stored order.
    let data = (0..rows)
        .flat_map(|row| (0..cols).map(move |col| (col, row)))
        .flat_map(|(col, row)| {
            let first = map.tile_refs(col, row).and_then(|refs| refs.first());
            match first.map(|r| r.kind()) {
                None => [0, 0, 0, 0xFF],
                Some(WaterMapRefType::Ocean) => [0x20, 0x30, 0x80, 0xFF],
                Some(WaterMapRefType::River) => [0x40, 0x80, 0xFF, 0xFF],
                Some(WaterMapRefType::Lake) => [0x40, 0xE0, 0xE0, 0xFF],
                Some(WaterMapRefType::Pool) => [0xFF, 0xE0, 0x40, 0xFF],
            }
        })
        .collect();
    Some(or_io::codec::texture::RgbaImage {
        width: u32::from(cols),
        height: rows as u32,
        data,
        is_srgb: false,
    })
}

fn height_map_image(
    map: &or_io::height_map::HeightMap,
) -> Option<or_io::codec::texture::RgbaImage> {
    let (cols, rows) = (usize::from(map.num_cols), usize::from(map.num_rows));
    if cols == 0 || rows == 0 {
        return None;
    }
    // Row 0 is the grid's south edge, so the rows are reversed to put north at the top.
    let data = (map.max.get(..cols * rows)?.chunks(cols).rev())
        .flatten()
        .flat_map(|&height| [height, height, height, 0xFF])
        .collect();
    Some(or_io::codec::texture::RgbaImage {
        width: u32::from(map.num_cols),
        height: u32::from(map.num_rows),
        data,
        is_srgb: false,
    })
}

/// Writes `texture` to `path`: its whole mip chain for a `.dds`, else mip `level` as a PNG.
pub fn export_texture(
    texture: &Texture<'_>,
    level: u32,
    path: &std::path::Path,
) -> Result<(), String> {
    use or_io::codec::texture::{decode_level, save_png, to_dds};

    let is_dds = path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("dds"));
    let written = if is_dds {
        to_dds(texture).and_then(|dds| dds.save(path))
    } else {
        decode_level(texture, level).and_then(|image| save_png(path, &image))
    };
    written.map_err(|e| format!("{}: {e}", path.display()))
}

/// The Enhanced texture behind a selection, whatever its format.
pub fn enhanced_texture_at<'p>(
    payload: &'p DocPayload,
    source: TextureSource,
    name: &str,
) -> Option<&'p gen9::GrcTextureG9> {
    let dictionary = match (payload, source) {
        (DocPayload::Resource(or_io::Asset::TextureDictGen9(dict)), TextureSource::Document) => {
            dict
        }
        (DocPayload::Resource(or_io::Asset::DrawableGen9(d)), TextureSource::Root) => {
            drawable_textures(d)?
        }
        (
            DocPayload::Resource(or_io::Asset::DrawableDictGen9(dict)),
            TextureSource::Entry { hash },
        ) => drawable_textures(rows::entry(dict, hash)?)?,
        (
            DocPayload::Resource(or_io::Asset::FragmentGen9(frag)),
            TextureSource::Entry {
                hash: FRAGMENT_ENTRY_HASH,
            },
        ) => rows::fragment_textures(frag)?,
        _ => return None,
    };
    find_in_dictionary_g9(Some(dictionary), name)
}

/// The texture `name`, lowercase, names in a Legacy dictionary.
pub fn find_in_dictionary<'a>(
    dict: Option<&'a PgDictionary<gen8::GrcTexture>>,
    name: &str,
) -> Option<&'a gen8::GrcTexture> {
    (dict?.entries.iter().flatten())
        .find(|t| t.name.to_ascii_lowercase() == name)
        .map(|t| &**t)
}

/// The dictionary a drawable of either target embeds.
pub fn drawable_textures<T: or_io::gta5::DrawableTarget>(
    drawable: &RmcDrawable<T>,
) -> Option<&PgDictionary<T::Texture>> {
    drawable
        .shader_group
        .as_deref()?
        .texture_dictionary
        .as_deref()
}

/// What the browser and the preview read of a texture and its dictionary, per target.
pub(crate) trait Lookup: or_io::gta5::DrawableTarget {
    /// The texture `name`, lowercase, names in `dict`, where the preview decodes it.
    fn named<'a>(dict: &'a PgDictionary<Self::Texture>, name: &str) -> Option<Texture<'a>>;

    /// `texture` as the preview reads it, whether or not it decodes.
    fn wrap(texture: &Self::Texture) -> Texture<'_>;

    /// Whether the preview decodes `texture`.
    fn decodes(texture: &Self::Texture) -> bool;
}

impl Lookup for Gen8 {
    fn named<'a>(dict: &'a PgDictionary<gen8::GrcTexture>, name: &str) -> Option<Texture<'a>> {
        find_in_dictionary(Some(dict), name).map(Self::wrap)
    }

    fn wrap(texture: &gen8::GrcTexture) -> Texture<'_> {
        Texture::Owned(Cow::Borrowed(texture))
    }

    fn decodes(_: &gen8::GrcTexture) -> bool {
        true
    }
}

impl Lookup for Gen9 {
    fn named<'a>(dict: &'a PgDictionary<gen9::GrcTextureG9>, name: &str) -> Option<Texture<'a>> {
        find_in_dictionary_g9(Some(dict), name)
            .filter(|t| decodes_g9(t))
            .map(Self::wrap)
    }

    fn wrap(texture: &gen9::GrcTextureG9) -> Texture<'_> {
        Texture::Enhanced(Cow::Borrowed(texture))
    }

    fn decodes(texture: &gen9::GrcTextureG9) -> bool {
        decodes_g9(texture)
    }
}

/// The texture named `name`, whatever its case, in an Enhanced dictionary.
pub fn find_in_dictionary_g9<'a>(
    dict: Option<&'a PgDictionary<gen9::GrcTextureG9>>,
    name: &str,
) -> Option<&'a gen9::GrcTextureG9> {
    (dict?.entries.iter().flatten())
        .find(|t| t.name.eq_ignore_ascii_case(name))
        .map(|t| &**t)
}

/// Whether the preview decodes an Enhanced texture: its format has a Legacy counterpart.
pub fn decodes_g9(texture: &gen9::GrcTextureG9) -> bool {
    or_io::codec::texture::TextureSource::pixel_format(texture) != GrcTextureFormat::None
}
