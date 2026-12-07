pub(crate) mod anim_edit;
pub(crate) mod anim_in_audio_save;
pub(crate) mod anim_keys;
pub(crate) mod anim_play;
pub(crate) mod bone_edit;
pub(crate) mod clip_finding;
pub(crate) mod entry_skeletons;
pub(crate) mod expression_edit;
pub(crate) mod face;
pub(crate) mod filter_edit;
pub(crate) mod filter_entries;
pub(crate) mod set_finding;

/// Per-instance animation caches owned by [`crate::state::gta6::session::Gta6Session`].
#[derive(Clone, Default)]
pub(crate) struct AnimSession {
    clips: clip_finding::ClipsCache,
    entry_skeletons: entry_skeletons::EntrySkeletonsCache,
    sets: set_finding::SetsCache,
    face: face::FaceCache,
}
