//! What the keyboard in use types, as the presses of this run have shown it.

use std::collections::BTreeMap;

/// What each key pressed since the app started types with no modifier held, by where the key sits.
// ⚠ Never kept in `prefs.json`: it is what the keyboard in use today types, which no file knows.
#[derive(Debug, Clone, Default)]
pub struct KeysSeen(pub(crate) BTreeMap<egui::Key, String>);
