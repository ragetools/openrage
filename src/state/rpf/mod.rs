//! RPF archive sessions, tree actions, and GTA VI RPF9 scanning.

pub(crate) mod archive_open;
pub(crate) mod expansion;
pub(crate) mod moves;
pub(crate) mod node;
pub(crate) mod records;
pub(crate) mod rpf9_counted_names;
pub(crate) mod rpf9_kept;
pub(crate) mod rpf9_list;
pub mod rpf9_scan;
pub(crate) mod session;
pub(crate) mod tree;
pub(crate) mod undo;

/// Per-`AppState` session state for GTA VI RPF9 scanning, key loading, and archive tree operations.
#[derive(Clone, Default)]
pub(crate) struct Rpf9Session {
    counted_names: rpf9_counted_names::CountedNamesCache,
    origins: rpf9_scan::OriginsCache,
    skeletons: rpf9_scan::SkeletonsCache,
    ciphered: rpf9_scan::ciphered::CipheredCache,
    keys_held: rpf9_scan::rpf9_table::gta6_keys_held::KeysHeldCache,
    table: rpf9_scan::rpf9_table::Rpf9TableCache,
    archive_save: rpf9_scan::rpf9_table::gta6_archive_save::ArchiveSaveCache,
    tree_verbs: archive_open::tree_verbs::TreeVerbsCache,
    plan_job: archive_open::tree_verbs::plan_job::PlanJobCache,
    tree_open: archive_open::tree_open::TreeOpenCache,
    tree_bind: archive_open::tree_open::bind::TreeBindCache,
}

impl std::fmt::Debug for Rpf9Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Rpf9Session").finish_non_exhaustive()
    }
}
