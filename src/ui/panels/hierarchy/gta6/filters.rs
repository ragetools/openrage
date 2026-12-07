//! A scanned GTA VI dictionary's frame filters and animation records in the outline, a row each
//! under its name as GTA V's frame filter dictionary lists its filters.

use or_io::gta6::headerless::Resource;

use super::*;
use crate::state::gta6::drawable::filters::{listed, named};

/// Whether `resource` is a dictionary holding a frame filter or an animation record.
pub(crate) fn holds_filters(resource: &Resource) -> bool {
    !listed(resource).is_empty()
}

/// A row for each frame filter and animation record of `resource`; a click selects it.
pub(super) fn draw_gta6_filters(
    ui: &mut egui::Ui,
    state: &mut AppState,
    doc_id: DocumentId,
    resource: &Resource,
) {
    let mut clicked = None;
    for (code, entry) in listed(resource) {
        let (name, detail) = named(entry);
        let sel = SelectionKey::dict_entry(code);
        let selected = state.selection.is_selected(doc_id, sel);
        let response = leaf_row(ui, |ui| {
            ui.horizontal(|ui| {
                let response = ui.selectable_label(selected, name);
                ui.add(detail_label(detail));
                response
            })
            .inner
        });
        if response.clicked() {
            clicked = Some(sel);
        }
    }
    if let Some(sel) = clicked {
        state.selection.select(doc_id, sel);
    }
}
