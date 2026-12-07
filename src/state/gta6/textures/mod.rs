pub(crate) mod bindings;
pub(crate) mod dictionary_index;
pub(crate) mod dictionary_write;
pub(crate) mod embedded_edit;
pub(crate) mod texture_index;
pub(crate) mod texture_names_file;
pub(crate) mod texture_naming;

/// Per-instance texture caches owned by [`crate::state::gta6::session::Gta6Session`].
#[derive(Clone, Default)]
pub(crate) struct TexturesSession {
    sized: bindings::SizedCache,
    embedded_edit: embedded_edit::EmbeddedEditCache,
}
