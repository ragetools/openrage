//! A scanned GTA VI dictionary's frame filters and animation records, and the status line of the
//! one picked.

use or_io::gta6::headerless::{Entry, Resource};

use crate::state::selection::SelectionKey;

/// Each frame filter and animation record of `resource`, by code, in the dictionary's order.
pub(crate) fn listed(resource: &Resource) -> Vec<(u32, &Entry)> {
    let Resource::Dictionary(dict) = resource else {
        return Vec::new();
    };
    (dict.entries.iter())
        .filter_map(|(code, e)| match e {
            Ok(entry @ (Entry::FrameFilter { .. } | Entry::AnimationRecord { .. })) => {
                Some((*code, entry))
            }
            _ => None,
        })
        .collect()
}

/// An entry's name, and how many tracks or bones it weights or sets.
pub(crate) fn named(entry: &Entry) -> (&str, String) {
    match entry {
        Entry::FrameFilter { name, tracks } => (
            name.as_str(),
            tr_n!("{count} track", "{count} tracks", tracks.len()),
        ),
        Entry::AnimationRecord { name, bones } => (
            name.as_str(),
            tr_n!("{count} bone", "{count} bones", bones.len()),
        ),
        _ => ("", String::new()),
    }
}

/// The status line of the frame filter or animation record `selection` picks, else what the
/// dictionary holds of them; `None` for a dictionary of neither, or of drawables with none picked.
pub(crate) fn summary(resource: &Resource, selection: SelectionKey) -> Option<String> {
    let listed = listed(resource);
    if listed.is_empty() {
        return None;
    }
    let picked = selection
        .dict_hash()
        .and_then(|code| listed.iter().position(|(c, _)| *c == code));
    let Some(at) = picked else {
        if crate::state::gta6::bodies::resource::dictionary_drawables(resource)
            .next()
            .is_some()
        {
            return None;
        }
        let filters = (listed.iter())
            .filter(|(_, e)| matches!(e, Entry::FrameFilter { .. }))
            .count();
        return Some(tr!(
            "{filters} frame filters, {records} animation records",
            filters = filters,
            records = listed.len() - filters
        ));
    };
    let (name, detail) = named(listed[at].1);
    let said = match listed[at].1 {
        Entry::FrameFilter { .. } => tr!(
            "Frame filter: {name} ({at} of {total}), {detail}",
            name = name,
            at = at + 1,
            total = listed.len(),
            detail = detail
        ),
        _ => tr!(
            "Animation record: {name} ({at} of {total}), {detail}",
            name = name,
            at = at + 1,
            total = listed.len(),
            detail = detail
        ),
    };
    Some(said)
}
