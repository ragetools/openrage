//! A dock arrangement written down, and what makes one safe to read back.
//!
//! ⚠ **A saved layout is a format, and it will outlive several panel sets.**
//! It is versioned by [`LAYOUT_SCHEMA`] and a layout from another version is
//! discarded whole rather than merged, because a half-restored arrangement is
//! harder to recognise than a default one.

use std::collections::BTreeMap;

use egui_dock::DockState;
use serde::{Deserialize, Serialize};

use crate::state::Workspace;

/// Bumped when the shape below, or the workspaces and panels it arranges,
/// change in a way an older file cannot describe.
pub const LAYOUT_SCHEMA: u32 = 3;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SavedLayouts {
    #[serde(default)]
    pub schema: u32,
    /// The workspace on screen when the arrangement was written.
    #[serde(default)]
    pub active: Workspace,
    #[serde(default)]
    pub workspaces: BTreeMap<Workspace, DockState<String>>,
    /// The arrangement of a workspace that is also a task screen, for a project that holds its content: a file written before it lacks it, and the workspace then starts from the row's layout.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub for_a_project: BTreeMap<Workspace, DockState<String>>,
    /// The revision of each workspace's arrangement when it was written; a file written before it lacks it, which reads as 0.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub revisions: BTreeMap<Workspace, u32>,
}

impl SavedLayouts {
    pub fn is_empty(&self) -> bool {
        self.workspaces.is_empty()
    }
}

/// ⚠ **A layout this cannot read must cost only the layout.** It is the one
/// field in `Prefs` whose shape a third party decides — `egui_dock` can
/// change `DockState` on a minor bump — and the rest of the document is the
/// user's game paths, shortcuts and recent files. Deserialising through a
/// `Value` means a layout serde error is an empty arrangement, not a reset
/// machine.
pub fn readable<'de, D>(deserializer: D) -> Result<SavedLayouts, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    match serde_json::from_value::<SavedLayouts>(value) {
        Ok(layouts) => Ok(layouts),
        Err(e) => {
            tracing::warn!(
                error = %e,
                "Saved dock layouts could not be read; starting from the default \
                 arrangement. Every other preference is unaffected."
            );
            Ok(SavedLayouts::default())
        }
    }
}

/// The workspace a start opens in: the one last on screen, unless the
/// layout it was saved with came from another schema.
pub fn restored_workspace(saved: &SavedLayouts) -> Workspace {
    left_on(saved).unwrap_or_default()
}

/// The workspace that was last on screen, when a layout of this schema says so.
pub fn left_on(saved: &SavedLayouts) -> Option<Workspace> {
    (saved.schema == LAYOUT_SCHEMA).then_some(saved.active)
}
