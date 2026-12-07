use super::*;

use or_io::gta5::CNavMeshQuadTree;

/// What the polygon menu asked for, applied once the rows are drawn.
enum PolygonEdit {
    Disable(usize),
    Delete(usize),
}

pub(super) fn draw_ynv(ui: &mut egui::Ui, state: &mut AppState, doc_id: DocumentId) {
    let Some(DocPayload::Resource(or_io::Asset::NavMesh(mesh))) =
        state.document(doc_id).map(|d| &d.payload)
    else {
        return;
    };
    let id_root = ui.make_persistent_id(("hierarchy_ynv", doc_id));
    let mut edit = None;
    let mut picked = None;

    collapsing_row(
        ui,
        id_root.with("sectors"),
        false,
        |ui, _| ui.label(tr!("Sectors")),
        |ui| match mesh.quad_tree.as_deref() {
            Some(root) => draw_sector(ui, id_root.with("sector"), root, tr!("Sector").to_string()),
            None => {
                ui.label(egui::RichText::new(tr!("No quadtree")).color(theme::TEXT_SECONDARY));
            }
        },
    );
    let polys: Vec<_> = mesh
        .polys_array
        .as_deref()
        .map(|p| p.iter().collect())
        .unwrap_or_default();
    let cell = (state.document(doc_id).and_then(|d| d.path.as_deref()))
        .and_then(|p| crate::state::gta6::physics::navmesh::scanned_cell(&state.gta6.physics, p));
    // A pick in the viewport opens the section its row is in
    if revealing(state, doc_id)
        .and_then(SelectionKey::nav_polygon)
        .is_some()
    {
        force_open_collapsing(ui.ctx(), id_root.with("polygons"));
    }
    collapsing_row(
        ui,
        id_root.with("polygons"),
        false,
        |ui, _| ui.label(tr!("Polygons ({count})", count = polys.len())),
        |ui| {
            // Worked out only while the section is open. A scanned GTA VI cell names polygons past
            // the view's fifteen bits: it marks and counts them.
            let disabled = (cell.as_deref())
                .and_then(|m| crate::state::gta6::physics::navmesh::disabled_polygons(mesh, m))
                .unwrap_or_else(|| mesh.disabled_polygons());
            let links = cell
                .as_deref()
                .map(crate::state::gta6::physics::navmesh::link_runs);
            for (i, poly) in polys.iter().enumerate() {
                let off = disabled.get(i).copied().unwrap_or(false);
                let special = (links.as_ref())
                    .and_then(|runs| runs.get(i))
                    .map_or(poly.num_special_links(), Vec::len);
                let mut detail = vec![
                    tr_n!("{count} corner", "{count} corners", poly.num_vertices()),
                    tr_n!("{count} special link", "{count} special links", special),
                ];
                if off {
                    detail.push(tr!("disabled").to_string());
                }
                let detail = detail.join(" · ");
                let row = SelectionKey::NavPolygon(i);
                let selected = state.selection.is_selected(doc_id, row);
                leaf_row(ui, |ui| {
                    let label = ui.selectable_label(selected, tr!("Polygon {index}", index = i));
                    pulse_scroll_into_view(state, doc_id, row, &label);
                    if label.clicked() {
                        picked = Some(row);
                    }
                    label.context_menu(|ui| {
                        let disable =
                            ui.add_enabled(!off, egui::Button::new(tr!("Disable polygon")));
                        if disable
                            .on_hover_text(tr!("Every edge into and out of it leads nowhere"))
                            .on_disabled_hover_text(tr!("No edge leads into or out of it"))
                            .clicked()
                        {
                            edit = Some(PolygonEdit::Disable(i));
                            ui.close();
                        }
                        let delete = ui.button(tr!("Delete polygon"));
                        if delete
                            .on_hover_text(tr!("Refused, naming what it would break"))
                            .clicked()
                        {
                            edit = Some(PolygonEdit::Delete(i));
                            ui.close();
                        }
                    });
                    ui.add(detail_label(detail));
                });
            }
        },
    );
    if let Some(row) = picked {
        state.selection.select(doc_id, row);
    }
    let outcome = match edit {
        Some(PolygonEdit::Disable(i)) => state.disable_navmesh_polygon(doc_id, i),
        Some(PolygonEdit::Delete(i)) => state.delete_navmesh_polygon(doc_id, i),
        None => return,
    };
    match outcome {
        Ok(said) => state.show_toast(said),
        Err(said) => state.show_error_toast(said),
    }
}

/// A quadtree node, named by its path of child indices from the root.
fn draw_sector(ui: &mut egui::Ui, id: egui::Id, node: &CNavMeshQuadTree, name: String) {
    if node.children.iter().all(Option::is_none) {
        let detail = node.leaf_data.as_deref().map_or_else(
            || tr!("empty").to_string(),
            |leaf| {
                let polygons = tr_n!("{count} polygon", "{count} polygons", leaf.polys.len());
                let points = tr_n!(
                    "{count} cover point",
                    "{count} cover points",
                    leaf.cover_points.len()
                );
                format!("{polygons} · {points}")
            },
        );
        leaf_row(ui, |ui| {
            ui.label(name);
            ui.add(detail_label(detail));
        });
        return;
    }
    collapsing_row(
        ui,
        id,
        false,
        |ui, _| ui.label(&name),
        |ui| {
            for (i, child) in node.children.iter().enumerate() {
                if let Some(child) = child.as_deref() {
                    draw_sector(ui, id.with(i), child, format!("{name}.{i}"));
                }
            }
        },
    );
}
