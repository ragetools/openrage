//! A clothing project staged with garments.

use crate::state::front_door::{NewProject, Template};
use crate::state::{AppState, Prefs};
use std::path::{Path, PathBuf};

pub(crate) const C: &str = "mp_m_freemode_01_mp_m_t";

pub(crate) fn write(path: &Path, body: &[u8]) -> PathBuf {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, body).unwrap();
    path.to_path_buf()
}

/// A state with nothing open, as `from_prefs` makes one.
pub(crate) fn bare() -> AppState {
    let mut state = AppState::from_prefs(Prefs::default());
    state.documents.clear();
    state.active_document = None;
    state
}

/// A clothing project made the way the template makes it, opened in a state.
pub(crate) fn opened(dir: &Path) -> (AppState, PathBuf) {
    let mut draft = NewProject::new(Template::Clothing, dir.to_path_buf());
    draft.set_name("tshirts".into());
    let created = draft.create().expect("the template makes a project");
    let mut state = bare();
    state.load_project_from(created.file.clone());
    (state, created.file)
}

/// The garments of the content shown, as the last scan read them.
pub(crate) fn garments(state: &AppState) -> usize {
    state
        .wardrobe_pack()
        .and_then(|p| p.read.as_ref().ok())
        .map_or(0, |read| read.wardrobe.garments.len())
}
