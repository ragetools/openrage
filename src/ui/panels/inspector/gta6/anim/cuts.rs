//! A `cin@` clip dictionary's table at root 0x60, read from the document's sections the first time
//! it is opened.

use std::sync::Arc;

use or_io::gta6::anim::read_camera_cuts;

use super::*;
use crate::ui::panels::gta6_reads::{Cuts, Gta6Reads};

/// The table of the document `doc_id`, read from `section` once.
fn cuts_of(reads: &Gta6Reads, doc_id: DocumentId, section: &[u8]) -> Cuts {
    let mut held = reads.cuts();
    let read = held
        .entry(doc_id)
        .or_insert_with(|| Arc::new(read_camera_cuts(section).map_err(|e| e.to_string())));
    Arc::clone(read)
}

/// The entries of the table root 0x60 points at, where it points at one.
pub(super) fn draw_camera_cuts(
    ui: &mut egui::Ui,
    reads: &Gta6Reads,
    doc_id: DocumentId,
    resource: &AnimResource,
) {
    let held = (resource.sections.as_deref()).filter(|_| resource.word_at_60 != 0);
    let Some(sections) = held else {
        return;
    };
    egui::CollapsingHeader::new(tr!("Index and time table at root 0x60"))
        .id_salt(("gta6_anim_cuts", doc_id))
        .show(ui, |ui| {
            let cuts = cuts_of(reads, doc_id, &sections.virtual_section);
            let cuts = match cuts.as_ref() {
                Ok(cuts) => cuts,
                Err(why) => {
                    let said = tr!("The table root 0x60 points at does not read: {why}", why = why);
                    ui.colored_label(theme::WARNING, said);
                    return;
                }
            };
            ui.label(tr!("Its entries are named Index, MinTime and MaxTime and listed by index. That they are the cutscene's camera cuts is inferred, and what an entry's own name hashes is not known."));
            let row_height = ui.spacing().interact_size.y;
            egui::ScrollArea::vertical()
                .id_salt(("gta6_anim_cut_rows", doc_id))
                .max_height(row_height * ROWS_IN_VIEW)
                .auto_shrink([false, true])
                .show_rows(ui, row_height, cuts.len(), |ui, range| {
                    for c in &cuts[range] {
                        ui.monospace(format!(
                            "Index {:3}  MinTime {}  MaxTime {}  hash_{:08X}",
                            c.index, c.min_time, c.max_time, c.name
                        ));
                    }
                });
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_app_states_keep_their_own_cuts_for_the_same_document_id() {
        let (one, two) = (AppState::default(), AppState::default());
        let id = DocumentId(1);
        // A section too short to hold the pointer at 0x60 refuses; one whose pointer is null reads empty.
        let refused = cuts_of(&one.gta6.reads, id, &[0u8; 0x10]);
        let read = cuts_of(&two.gta6.reads, id, &[0u8; 0x100]);
        assert!(refused.is_err(), "the short section should refuse");
        assert!(
            matches!(read.as_ref(), Ok(cuts) if cuts.is_empty()),
            "the second AppState saw the first one's table: {read:?}"
        );
    }
}
