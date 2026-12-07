use super::*;

pub(super) fn draw_rpf(
    ui: &mut egui::Ui,
    state: &AppState,
    doc_id: crate::state::DocumentId,
    selection: Option<SelectionKey>,
) {
    let Some((noun, rpf)) = state.document(doc_id).and_then(|d| match &d.payload {
        DocPayload::Rpf(r) => Some((d.kind().info().noun, r)),
        _ => None,
    }) else {
        return;
    };
    let session = &rpf.session;

    ui.heading(noun);
    ui.separator();

    grid(ui, "rpf_archive", |ui| {
        row(ui, tr!("Files"), &session.file_count().to_string());
        row(
            ui,
            tr!("Folders"),
            &session.directory_count().saturating_sub(1).to_string(),
        );
        let dirty = state.document(doc_id).is_some_and(|d| d.dirty);
        row(
            ui,
            tr!("Unsaved changes"),
            if dirty { tr!("yes") } else { tr!("no") },
        );
    });

    let node_id = selection.and_then(SelectionKey::archive_node);

    let Some(node_id) = node_id else {
        return;
    };
    let Some(node) = session.node(node_id) else {
        return;
    };

    ui.add_space(crate::ui::theme::SPACING_DEFAULT);
    let unopened = matches!(
        node.backing,
        crate::state::RpfNodeBacking::Archive { scanned: false, .. }
            | crate::state::RpfNodeBacking::DiskFolder { scanned: false, .. }
    );
    // What the file is, in the app's words; how an archive stores it is for Show internals.
    let kind_label = match (&node.backing, node.kind) {
        (crate::state::RpfNodeBacking::Archive { .. }, _) => tr!("Archive"),
        (_, crate::state::RpfSessionNodeKind::Directory) => tr!("Folder"),
        _ => DocumentKind::from_path(std::path::Path::new(&node.name))
            .map_or(tr!("File"), |kind| kind.info().noun),
    };
    ui.label(
        egui::RichText::new(kind_label)
            .strong()
            .color(theme::TEXT_PRIMARY),
    );
    ui.separator();

    let internals = shows_internals(state);
    grid(ui, "rpf_entry", |ui| {
        row(ui, tr!("Name"), &node.name);
        let path = session.path_of(node_id).unwrap_or_default();
        row(ui, tr!("Path"), &format!("/{}", path));
        if let Some(size) = session.archive_size(node_id) {
            row(ui, tr!("Size"), &or_job::human_bytes(size));
        }
        if unopened {
            row(ui, tr!("Holds"), tr!("not read until it is opened"));
            return;
        }
        if node.is_dir() {
            row(
                ui,
                tr!("Holds"),
                &tr_n!("{count} item", "{count} items", node.children.len()),
            );
            return;
        }
        match crate::state::files_view::measured_bytes(session, node_id) {
            Some(size) => row(ui, tr!("Size"), &or_job::human_bytes(size)),
            None => ui
                .ctx()
                .request_repaint_after(std::time::Duration::from_millis(30)),
        }
        if internals
            && matches!(
                node.backing,
                crate::state::RpfNodeBacking::ArchiveFile { .. }
            )
        {
            let stored = match node.kind {
                crate::state::RpfSessionNodeKind::ResourceFile => tr!("A resource"),
                _ => tr!("Plain bytes"),
            };
            row(ui, tr!("Stored as"), stored);
        }
    });
    super::rpf9_entry::draw(ui, session, &node.backing);
}
