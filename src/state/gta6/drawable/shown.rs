//! What the model view shows of the active GTA VI document: the drawable and the models of its
//! level, or the parts drawn in its place, each where it stands.

use std::sync::Arc;

use or_io::gta6::headerless::{Drawable, Model};
use or_renderer::gta6::instances::IN_PLACE;
use or_renderer::gta6::meshlets::level_of;
use or_renderer::gta6::overrides::Part;

use crate::state::gta6::bodies::resource::drawable_of;
use crate::state::{AppState, DocPayload};

/// The parts drawn in place of `doc`'s own mesh: those kept for a weapon, while the row's box is ticked.
pub(crate) fn parts_drawn(
    state: &AppState,
    doc: &crate::state::Document,
) -> Option<Arc<Vec<Part>>> {
    // A character the Characters panel assembled is drawn as its parts on the document it opened.
    if let Some(parts) = crate::state::gta6::characters::parts_of(state, doc.id) {
        return Some(parts);
    }
    (state.preview_scene.assemble_parts)
        .then(|| {
            crate::state::gta6::drawable::weapon_parts::of(
                &state.gta6.drawable,
                doc.path.as_deref()?,
            )
        })
        .flatten()
}

/// The active GTA VI drawable, and the models of its level the view draws.
pub(crate) fn drawn_level(state: &AppState) -> Option<(&Drawable, &[Model])> {
    let doc = state.active_document()?;
    let DocPayload::Gta6Drawable(resource) = &doc.payload else {
        return None;
    };
    let drawable = drawable_of(resource, state.selection.selected(doc.id))?;
    let held = |level: usize| {
        (drawable.levels.get(level))
            .and_then(Option::as_ref)
            .filter(|models| !models.is_empty())
    };
    let models = held(state.preview_scene.lod).or_else(|| held(0))?;
    Some((drawable, models.as_slice()))
}

/// What [`each_shown`] hands each drawable to: the drawable, the models of its level, its place.
pub(crate) type Shown<'a> = dyn FnMut(&Drawable, &[Model], [f32; 12]) + 'a;

/// Each drawable the view draws of the active GTA VI document, with the models of its level and
/// where it is placed, a row-major 3x4 matrix: the parts drawn in place of a weapon's own mesh,
/// each on its point, else the document's own drawable where it stands followed by any `beside`
/// parts.
pub(crate) fn each_shown(state: &AppState, beside: Option<&[Part]>, each: &mut Shown<'_>) {
    let parts = (state.active_document()).and_then(|doc| parts_drawn(state, doc));
    let emit = |parts: &[Part], each: &mut Shown<'_>| {
        for part in parts {
            let shown = drawable_of(&part.resource, None).and_then(|drawable| {
                Some((drawable, level_of(drawable, state.preview_scene.lod)?))
            });
            if let Some((drawable, models)) = shown {
                let rows = part.place.transpose().to_cols_array();
                let mut placement = [0.0; 12];
                placement.copy_from_slice(&rows[..12]);
                each(drawable, models, placement);
            }
        }
    };
    match parts {
        Some(parts) => emit(&parts, each),
        None => {
            let Some((drawable, models)) = drawn_level(state) else {
                return;
            };
            each(drawable, models, IN_PLACE[0]);
            if let Some(parts) = beside {
                emit(parts, each);
            }
        }
    }
}
