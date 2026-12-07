pub(crate) mod audio_links;
pub(crate) mod dialogue;
pub(crate) mod text;

/// Per-instance audio caches owned by [`crate::state::gta6::session::Gta6Session`].
#[derive(Clone, Default)]
pub(crate) struct AudioSession {
    dialogue: dialogue::DialogueCache,
    pool_names: audio_links::PoolNamesCache,
}
