//! What a format declares of the types it reaches: the fields each owned type shows, and those
//! declared a hash.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use or_editor::Summary;

use crate::state::jobs::lock;

/// What a format declares of the types it reaches, by type name.
pub(crate) struct Declared {
    /// The fields each owned type shows.
    shown: HashMap<String, Vec<&'static str>>,
    /// The fields declared a `Hash32`.
    hashes: HashMap<String, &'static [&'static str]>,
}

/// What the format of `extension`, at the target RSC7 `version` names, declares of each type it reaches.
pub(crate) fn declared_for(extension: &str, version: u32) -> Option<Arc<Declared>> {
    type Cache = Mutex<HashMap<(&'static str, or_io::Generation), Arc<Declared>>>;
    static CACHE: OnceLock<Cache> = OnceLock::new();
    let format = or_io::gta5::formats::format(extension)?;
    let target = format.target_of_version(version).ok()?;
    let mut cache = lock(CACHE.get_or_init(Default::default));
    if let Some(shown) = cache.get(&(format.ext, target)) {
        return Some(shown.clone());
    }
    let reach = format.reach(target).ok()?;
    let shown = (reach.types())
        .filter_map(|ty| {
            let public = reach.owned_public(&ty.name)?;
            Some((
                ty.name.clone(),
                public.iter().map(|(name, _)| *name).collect(),
            ))
        })
        .collect();
    let hashes = (reach.types())
        .map(|ty| (ty.name.clone(), reach.hash_fields(&ty.name)))
        .collect();
    let declared = Arc::new(Declared { shown, hashes });
    cache.insert((format.ext, target), declared.clone());
    Some(declared)
}

/// The declared fields of the `type_name` at `at` in `image`, `declared` being what [`declared_for`] says of its format.
pub(crate) fn summary_in(
    pack: &or_io::desc::Pack,
    declared: Option<&Declared>,
    image: or_io::desc::Image<'_>,
    type_name: &str,
    at: usize,
) -> Option<Summary> {
    // A type with no owned declaration shows every field.
    let shows = |ty: &str, field: &str| {
        (declared.and_then(|d| d.shown.get(ty))).is_none_or(|fields| fields.contains(&field))
    };
    let is_a_hash = |ty: &str, field: &str| {
        (declared.and_then(|d| d.hashes.get(ty))).is_some_and(|fields| fields.contains(&field))
    };
    Summary::of_shown(pack, type_name, image, at, &shows, &is_a_hash)
}
