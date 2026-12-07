pub(crate) mod first_entry;
pub(crate) mod gta_vi;
pub(crate) mod install_harvest;
pub(crate) mod install_scan;
pub(crate) mod key_words;
pub(crate) mod learned_names;
pub(crate) mod name_pool;
pub(crate) mod names;
pub(crate) mod object_trees;
pub(crate) mod small;

#[derive(Clone, Default)]
pub(crate) struct InstallSession {
    pub(crate) first_entry: first_entry::FirstEntryState,
    pub(crate) install_scan: install_scan::InstallScanState,
    pub(crate) key_words: key_words::KeyWordsState,
    pub(crate) learned_names: learned_names::LearnedNamesState,
    pub(crate) names: names::NamesState,
}

impl std::fmt::Debug for InstallSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("InstallSession").finish_non_exhaustive()
    }
}
