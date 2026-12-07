//! Each format's answer to `textures_in`, `texture_for_selection`, `texture_at` and `texture_named`, which the capability rows name.

use super::*;

pub(super) fn selected_entry_index(
    hashes: &[u32],
    selection: Option<SelectionKey>,
) -> Option<usize> {
    let hash = selection?.dict_hash()?;
    hashes.iter().position(|h| *h == hash)
}

pub(super) fn fragment_textures<T: or_io::gta5::DrawableTarget>(
    frag: &or_io::gta5::FragType<T>,
) -> Option<&PgDictionary<T::Texture>> {
    drawable_textures(&frag.common_drawable.as_deref()?.base)
}

/// The row the browser lists for `texture`, whichever target it is of.
pub(crate) fn row<T: Lookup>(texture: &T::Texture, selection_id: SelectionKey) -> DocumentTexture {
    let texture = T::wrap(texture);
    DocumentTexture {
        name: texture.name().to_string(),
        width: u32::from(texture.width()),
        height: u32::from(texture.height()),
        format: texture.format(),
        selection_id,
    }
}

/// A drawable dictionary's entry under `hash`.
pub(super) fn entry<T: or_io::gta5::DrawableTarget>(
    dict: &PgDictionary<or_io::gta5::GtaDrawable<T>>,
    hash: u32,
) -> Option<&or_io::gta5::GtaDrawable<T>> {
    let at = dict.codes.iter().position(|h| *h == hash)?;
    dict.entries.get(at)?.as_deref()
}

pub(crate) mod list {
    use super::*;
    use crate::state::particle_target::on_particle_target;
    use crate::state::selection::lookup::texture_selection_key;
    use crate::state::textures::particle;

    pub(crate) fn ytd(payload: &DocPayload, _selection: Option<SelectionKey>) -> TextureListing {
        let id = |name: &str| SelectionKey::YtdTexture(texture_selection_key(name));
        let textures: Vec<DocumentTexture> = match payload {
            DocPayload::Resource(or_io::Asset::TextureDict(dict)) => (dict.entries.iter())
                .flatten()
                .map(|t| row::<Gen8>(t, id(&t.name)))
                .collect(),
            DocPayload::Resource(or_io::Asset::TextureDictGen9(dict)) => (dict.entries.iter())
                .flatten()
                .map(|t| row::<Gen9>(t, id(&t.name)))
                .collect(),
            _ => return TextureListing::Nothing(NO_DICTIONARY),
        };
        TextureListing::Textures {
            textures,
            source: TextureSource::Document,
        }
    }

    pub(crate) fn ypt(payload: &DocPayload, selection: Option<SelectionKey>) -> TextureListing {
        on_particle_target!(payload, T => particle::list::<T>(payload, selection),
            else TextureListing::Nothing(NO_DICTIONARY))
    }

    pub(crate) fn ydr(payload: &DocPayload, _selection: Option<SelectionKey>) -> TextureListing {
        let id = |name: &str| SelectionKey::DrawableTexture(texture_selection_key(name));
        let textures: Vec<DocumentTexture> = match payload {
            DocPayload::Resource(or_io::Asset::Drawable(drawable)) => {
                let Some(dict) = drawable_textures(drawable) else {
                    return TextureListing::Nothing("This drawable has no embedded textures");
                };
                (dict.entries.iter().flatten())
                    .map(|t| row::<Gen8>(t, id(&t.name)))
                    .collect()
            }
            DocPayload::Resource(or_io::Asset::DrawableGen9(drawable)) => {
                let Some(dict) = drawable_textures(drawable) else {
                    return TextureListing::Nothing("This drawable has no embedded textures");
                };
                (dict.entries.iter().flatten())
                    .map(|t| row::<Gen9>(t, id(&t.name)))
                    .collect()
            }
            _ => return TextureListing::Nothing(NO_DICTIONARY),
        };
        TextureListing::Textures {
            textures,
            source: TextureSource::Root,
        }
    }

    pub(crate) fn ydd(payload: &DocPayload, selection: Option<SelectionKey>) -> TextureListing {
        let part = |hash: u32, i: usize| SelectionKey::dict_part(hash, DictPart::Texture(i as u32));

        let (hash, textures): (u32, Vec<DocumentTexture>) = match payload {
            DocPayload::Resource(or_io::Asset::DrawableDict(dict)) => {
                let Some(index) = selected_entry_index(&dict.codes, selection) else {
                    return TextureListing::Nothing("Select one of its drawables");
                };
                let Some(entry) = dict.entries.get(index).and_then(Option::as_deref) else {
                    return TextureListing::Nothing("Selection is no longer valid");
                };
                let hash = dict.codes[index];
                let Some(textures) = drawable_textures(entry) else {
                    return TextureListing::Nothing("This drawable has no embedded textures");
                };
                (
                    hash,
                    (textures.entries.iter().flatten())
                        .enumerate()
                        .map(|(i, t)| row::<Gen8>(t, part(hash, i)))
                        .collect(),
                )
            }
            DocPayload::Resource(or_io::Asset::DrawableDictGen9(dict)) => {
                let Some(index) = selected_entry_index(&dict.codes, selection) else {
                    return TextureListing::Nothing("Select one of its drawables");
                };
                let Some(entry) = dict.entries.get(index).and_then(Option::as_deref) else {
                    return TextureListing::Nothing("Selection is no longer valid");
                };
                let hash = dict.codes[index];
                let Some(textures) = drawable_textures(entry) else {
                    return TextureListing::Nothing("This drawable has no embedded textures");
                };
                (
                    hash,
                    (textures.entries.iter().flatten())
                        .enumerate()
                        .map(|(i, t)| row::<Gen9>(t, part(hash, i)))
                        .collect(),
                )
            }
            _ => return TextureListing::Nothing(NO_DICTIONARY),
        };

        TextureListing::Textures {
            textures,
            source: TextureSource::Entry { hash },
        }
    }

    pub(crate) fn yft(payload: &DocPayload, _selection: Option<SelectionKey>) -> TextureListing {
        match payload {
            DocPayload::Resource(or_io::Asset::Fragment(frag)) => fragment_rows(frag),
            DocPayload::Resource(or_io::Asset::FragmentGen9(frag)) => fragment_rows(frag),
            _ => TextureListing::Nothing(NO_DICTIONARY),
        }
    }

    fn fragment_rows<T: Lookup>(frag: &or_io::gta5::FragType<T>) -> TextureListing {
        let Some(textures) = fragment_textures(frag) else {
            return TextureListing::Nothing("This fragment has no embedded textures");
        };
        let id =
            |i: usize| SelectionKey::dict_part(FRAGMENT_ENTRY_HASH, DictPart::Texture(i as u32));
        TextureListing::Textures {
            textures: (textures.entries.iter().flatten())
                .enumerate()
                .map(|(i, t)| row::<T>(t, id(i)))
                .collect(),
            source: TextureSource::Entry {
                hash: FRAGMENT_ENTRY_HASH,
            },
        }
    }

    pub(crate) fn dds(payload: &DocPayload, _selection: Option<SelectionKey>) -> TextureListing {
        let DocPayload::Dds(texture) = payload else {
            return TextureListing::Nothing(NO_DICTIONARY);
        };
        TextureListing::Textures {
            textures: vec![row::<Gen8>(
                texture,
                SelectionKey::YtdTexture(texture_selection_key(&texture.name)),
            )],
            source: TextureSource::Document,
        }
    }

    /// A texture pack's rows, from its directory alone; the selection is the index.
    pub(crate) fn ttpf(payload: &DocPayload, _selection: Option<SelectionKey>) -> TextureListing {
        let DocPayload::Ttpf(ttpf) = payload else {
            return TextureListing::Nothing(NO_DICTIONARY);
        };
        let textures = (ttpf.pack.entries.iter().enumerate())
            .map(|(index, entry)| DocumentTexture {
                name: ttpf.name(index),
                width: entry.width,
                height: entry.height,
                format: entry
                    .format()
                    .map_or(GrcTextureFormat::None, |f| f.format()),
                selection_id: SelectionKey::Row(index as u64),
            })
            .collect();
        TextureListing::Textures {
            textures,
            source: TextureSource::Document,
        }
    }
}

pub(crate) mod selected {
    use super::*;
    use crate::state::selection::lookup::{
        texture_name_for_selection, texture_selection_key, ydr_drawable_texture_name_for_selection,
        ypt_model_texture_name_for_selection, ypt_texture_name_for_selection,
    };

    fn found(name: String, source: TextureSource) -> TextureResolution {
        TextureResolution::Found { name, source }
    }

    pub(crate) fn ytd(payload: &DocPayload, selection: SelectionKey) -> TextureResolution {
        let name = match payload {
            DocPayload::Resource(or_io::Asset::TextureDictGen9(dict)) => match selection {
                SelectionKey::YtdTexture(target) => (dict.entries.iter())
                    .flatten()
                    .find(|t| texture_selection_key(&t.name) == target)
                    .map(|t| t.name.clone()),
                _ => None,
            },
            _ => texture_name_for_selection(payload, selection),
        };
        match name {
            Some(name) => found(name, TextureSource::Document),
            None => TextureResolution::Missing,
        }
    }

    pub(crate) fn ypt(payload: &DocPayload, selection: SelectionKey) -> TextureResolution {
        match selection {
            SelectionKey::YptTexture(_) => {
                match ypt_texture_name_for_selection(payload, selection) {
                    Some(name) => found(name, TextureSource::Document),
                    None => TextureResolution::Missing,
                }
            }
            SelectionKey::DictEntry {
                hash: model_hash,
                part: DictPart::Texture(_),
            } => match ypt_model_texture_name_for_selection(payload, selection) {
                Some(name) => found(name, TextureSource::Entry { hash: model_hash }),
                None => TextureResolution::Missing,
            },
            _ => TextureResolution::NotATexture(PICK_IN_TEXTURES_SECTION),
        }
    }

    pub(crate) fn ydr(payload: &DocPayload, selection: SelectionKey) -> TextureResolution {
        if !matches!(selection, SelectionKey::DrawableTexture(_)) {
            return TextureResolution::NotATexture(PICK_UNDER_A_DRAWABLE);
        }
        match ydr_drawable_texture_name_for_selection(payload, selection) {
            Some(name) => found(name, TextureSource::Root),
            None => TextureResolution::Missing,
        }
    }

    pub(crate) fn ydd(payload: &DocPayload, selection: SelectionKey) -> TextureResolution {
        let SelectionKey::DictEntry {
            hash,
            part: DictPart::Texture(index),
        } = selection
        else {
            return TextureResolution::NotATexture(PICK_UNDER_A_DRAWABLE);
        };
        let name = match payload {
            DocPayload::Resource(or_io::Asset::DrawableDict(dict)) => entry(dict, hash)
                .and_then(|d| drawable_textures(d))
                .and_then(|td| td.entries.iter().flatten().nth(index as usize))
                .map(|t| t.name.clone()),
            DocPayload::Resource(or_io::Asset::DrawableDictGen9(dict)) => entry(dict, hash)
                .and_then(|d| drawable_textures(d))
                .and_then(|td| td.entries.iter().flatten().nth(index as usize))
                .map(|t| t.name.clone()),
            _ => return TextureResolution::Missing,
        };
        match name {
            Some(name) => found(name, TextureSource::Entry { hash }),
            None => TextureResolution::Missing,
        }
    }

    pub(crate) fn yft(payload: &DocPayload, selection: SelectionKey) -> TextureResolution {
        fn name_in<T: Lookup>(frag: &or_io::gta5::FragType<T>, index: u32) -> Option<String> {
            let texture = fragment_textures(frag)?.entries.iter().flatten();
            texture
                .map(|t| T::texture_name(t).to_string())
                .nth(index as usize)
        }
        let SelectionKey::DictEntry {
            hash,
            part: DictPart::Texture(index),
        } = selection
        else {
            return TextureResolution::NotATexture(PICK_UNDER_A_DRAWABLE);
        };
        let name = match payload {
            DocPayload::Resource(or_io::Asset::Fragment(frag)) => name_in(frag, index),
            DocPayload::Resource(or_io::Asset::FragmentGen9(frag)) => name_in(frag, index),
            _ => return TextureResolution::Missing,
        };
        if hash != FRAGMENT_ENTRY_HASH {
            return TextureResolution::Missing;
        }
        match name {
            Some(name) => found(name, TextureSource::Entry { hash }),
            None => TextureResolution::Missing,
        }
    }

    /// A `.dds` is one texture, whatever row is selected.
    pub(crate) fn dds(payload: &DocPayload, _selection: SelectionKey) -> TextureResolution {
        match sole_texture(payload) {
            Some(name) => found(name, TextureSource::Document),
            None => TextureResolution::Missing,
        }
    }

    pub(crate) fn ttpf(payload: &DocPayload, selection: SelectionKey) -> TextureResolution {
        match (payload, selection) {
            (DocPayload::Ttpf(ttpf), SelectionKey::Row(index))
                if (index as usize) < ttpf.pack.entries.len() =>
            {
                found(ttpf.name(index as usize), TextureSource::Document)
            }
            _ => TextureResolution::Missing,
        }
    }
}

pub(crate) mod at {
    use super::*;
    use crate::state::particle_target::on_particle_target;
    use crate::state::textures::particle;

    fn found_g9<'p>(
        payload: &'p DocPayload,
        source: TextureSource,
        name: &str,
    ) -> Option<Texture<'p>> {
        enhanced_texture_at(payload, source, name)
            .filter(|t| decodes_g9(t))
            .map(|t| Texture::Enhanced(Cow::Borrowed(t)))
    }

    pub(crate) fn ytd<'p>(
        payload: &'p DocPayload,
        source: TextureSource,
        name: &str,
    ) -> Option<Texture<'p>> {
        if source != TextureSource::Document {
            return None;
        }
        match payload {
            DocPayload::Resource(or_io::Asset::TextureDict(dict)) => {
                dict.get(name).map(|t| Texture::Owned(Cow::Borrowed(t)))
            }
            DocPayload::Resource(or_io::Asset::TextureDictGen9(_)) => {
                found_g9(payload, source, name)
            }
            _ => None,
        }
    }

    pub(crate) fn ypt<'p>(
        payload: &'p DocPayload,
        source: TextureSource,
        name: &str,
    ) -> Option<Texture<'p>> {
        on_particle_target!(payload, T => particle::at::<T>(payload, source, name),
            else None)
    }

    pub(crate) fn ydr<'p>(
        payload: &'p DocPayload,
        source: TextureSource,
        name: &str,
    ) -> Option<Texture<'p>> {
        if source != TextureSource::Root {
            return None;
        }
        match payload {
            DocPayload::Resource(or_io::Asset::Drawable(drawable)) => drawable_textures(drawable)
                .and_then(|td| td.entries.iter().flatten().find(|t| t.name == name))
                .map(|t| Texture::Owned(Cow::Borrowed(t))),
            DocPayload::Resource(or_io::Asset::DrawableGen9(_)) => found_g9(payload, source, name),
            _ => None,
        }
    }

    pub(crate) fn ydd<'p>(
        payload: &'p DocPayload,
        source: TextureSource,
        name: &str,
    ) -> Option<Texture<'p>> {
        let TextureSource::Entry { hash } = source else {
            return None;
        };
        match payload {
            DocPayload::Resource(or_io::Asset::DrawableDict(dict)) => entry(dict, hash)
                .and_then(|d| drawable_textures(d))
                .and_then(|td| td.entries.iter().flatten().find(|t| t.name == name))
                .map(|t| Texture::Owned(Cow::Borrowed(t))),
            DocPayload::Resource(or_io::Asset::DrawableDictGen9(_)) => {
                found_g9(payload, source, name)
            }
            _ => None,
        }
    }

    pub(crate) fn yft<'p>(
        payload: &'p DocPayload,
        source: TextureSource,
        name: &str,
    ) -> Option<Texture<'p>> {
        fn in_fragment<'p, T: Lookup>(
            frag: &'p or_io::gta5::FragType<T>,
            name: &str,
        ) -> Option<Texture<'p>> {
            let textures = fragment_textures(frag)?;
            let found = textures
                .entries
                .iter()
                .flatten()
                .find(|t| T::texture_name(t) == name);
            found.filter(|t| T::decodes(t)).map(|t| T::wrap(t))
        }
        let TextureSource::Entry {
            hash: FRAGMENT_ENTRY_HASH,
        } = source
        else {
            return None;
        };
        match payload {
            DocPayload::Resource(or_io::Asset::Fragment(frag)) => in_fragment(frag, name),
            DocPayload::Resource(or_io::Asset::FragmentGen9(frag)) => in_fragment(frag, name),
            _ => None,
        }
    }

    pub(crate) fn dds<'p>(
        payload: &'p DocPayload,
        source: TextureSource,
        name: &str,
    ) -> Option<Texture<'p>> {
        match (payload, source) {
            (DocPayload::Dds(t), TextureSource::Document) if t.name == name => {
                Some(Texture::Owned(Cow::Borrowed(t)))
            }
            _ => None,
        }
    }

    /// Reads the texture from the pack's file the first time it is asked for.
    pub(crate) fn ttpf<'p>(
        payload: &'p DocPayload,
        source: TextureSource,
        name: &str,
    ) -> Option<Texture<'p>> {
        let (DocPayload::Ttpf(ttpf), TextureSource::Document) = (payload, source) else {
            return None;
        };
        let texture = ttpf.texture(ttpf.index_of(name)?).ok()?;
        Some(Texture::Owned(Cow::Owned((*texture).clone())))
    }
}

pub(crate) mod named {
    use super::*;
    use crate::state::selection::lookup::ydd_selected_entry_hash;

    fn embedded<'p, T: Lookup>(drawable: &'p RmcDrawable<T>, name: &str) -> Option<Texture<'p>> {
        T::named(drawable_textures(drawable)?, name)
    }

    pub(crate) fn ydr<'p>(
        _gta6: &crate::state::gta6::session::Gta6Session,
        payload: &'p DocPayload,
        _selection: Option<SelectionKey>,
        name: &str,
    ) -> Option<Texture<'p>> {
        match payload {
            DocPayload::Resource(or_io::Asset::Drawable(d)) => embedded(&d.base, name),
            DocPayload::Resource(or_io::Asset::DrawableGen9(d)) => embedded(&d.base, name),
            _ => None,
        }
    }

    pub(crate) fn ydd<'p>(
        _gta6: &crate::state::gta6::session::Gta6Session,
        payload: &'p DocPayload,
        selection: Option<SelectionKey>,
        name: &str,
    ) -> Option<Texture<'p>> {
        let hash = ydd_selected_entry_hash(payload, selection?)?;
        match payload {
            DocPayload::Resource(or_io::Asset::DrawableDict(dict)) => {
                embedded(&entry(dict, hash)?.base, name)
            }
            DocPayload::Resource(or_io::Asset::DrawableDictGen9(dict)) => {
                embedded(&entry(dict, hash)?.base, name)
            }
            _ => None,
        }
    }

    pub(crate) fn yft<'p>(
        _gta6: &crate::state::gta6::session::Gta6Session,
        payload: &'p DocPayload,
        _selection: Option<SelectionKey>,
        name: &str,
    ) -> Option<Texture<'p>> {
        match payload {
            DocPayload::Resource(or_io::Asset::Fragment(frag)) => {
                embedded(&frag.common_drawable.as_deref()?.base, name)
            }
            DocPayload::Resource(or_io::Asset::FragmentGen9(frag)) => {
                embedded(&frag.common_drawable.as_deref()?.base, name)
            }
            _ => None,
        }
    }

    pub(crate) fn ypt<'p>(
        _gta6: &crate::state::gta6::session::Gta6Session,
        payload: &'p DocPayload,
        selection: Option<SelectionKey>,
        name: &str,
    ) -> Option<Texture<'p>> {
        /// The selected model's dictionary first, then every other model's, then the list's own.
        fn in_list<'p, T: Lookup>(
            asset: &'p or_io::gta5::PtxFxList<T>,
            selected: Option<u32>,
            name: &str,
        ) -> Option<Texture<'p>> {
            selected
                .and_then(|hash| or_particle_model::list::model(asset, hash))
                .map(drawable_textures)
                .into_iter()
                .chain(
                    or_particle_model::list::models(asset)
                        .filter(|(hash, _)| Some(*hash) != selected)
                        .map(|(_, model)| drawable_textures(model)),
                )
                .chain(std::iter::once(asset.texture_dict.as_deref()))
                .flatten()
                .find_map(|dict| T::named(dict, name))
        }
        let selected = selection.and_then(SelectionKey::dict_hash);
        match payload {
            DocPayload::Resource(or_io::Asset::Particles(asset)) => in_list(asset, selected, name),
            DocPayload::Resource(or_io::Asset::ParticlesGen9(asset)) => {
                in_list(asset, selected, name)
            }
            _ => None,
        }
    }
}
