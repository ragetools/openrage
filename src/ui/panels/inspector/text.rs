use super::*;

pub(super) fn draw_gxt2(ui: &mut egui::Ui, state: &AppState, doc_id: crate::state::DocumentId) {
    let table = match state.document(doc_id).map(|d| &d.payload) {
        Some(DocPayload::Gxt2(t)) => t,
        _ => return,
    };

    ui.heading(tr!("Global Text Table"));
    ui.separator();

    grid(ui, "gxt2_summary", |ui| {
        row(ui, tr!("Entries"), &table.len().to_string());
    });

    ui.add_space(crate::ui::theme::SPACING_SNUG);
    ui.label(
        egui::RichText::new(tr!(
            "Keys are stored as case-insensitive string hashes. Edit values \
             and search the full table in the center panel."
        ))
        .small()
        .color(theme::TEXT_SECONDARY),
    );
}

pub(super) fn draw_text(ui: &mut egui::Ui, state: &AppState, doc_id: crate::state::DocumentId) {
    let Some(doc) = state.document(doc_id) else {
        return;
    };
    let DocPayload::Text(text) = &doc.payload else {
        return;
    };
    if super::gta6::move_network::draw_scanned(ui, &state.gta6, doc.path.as_deref()) {
        return;
    }
    if (doc.path.as_deref())
        .is_some_and(|p| crate::state::rpf::rpf9_scan::opened_as_facts(&state.gta6.rpf9, p))
    {
        ui.label(tr!("The Document panel lists what GTA VI's headerless reader reads from this binary body, in lines OpenRage writes."));
        return;
    }

    ui.heading(tr!("Text Document"));
    ui.separator();

    grid(ui, "text_doc_basic", |ui| {
        row(ui, tr!("Name"), &doc.name);
        if doc.path.is_some() {
            // A GTA VI tree row's document is named by its row, not by its body's key.
            let shown = doc.location();
            row(ui, tr!("Path"), &shown);
            if let Some(ext) = std::path::Path::new(&shown)
                .extension()
                .and_then(|e| e.to_str())
                .map(str::to_ascii_uppercase)
            {
                row(ui, tr!("Extension"), &ext);
            }
        }
        row(ui, tr!("Encoding"), text.encoding.label());
        row(ui, tr!("Line endings"), text.line_ending.label());
        row(
            ui,
            tr!("Character count"),
            &text.text.len_chars().to_string(),
        );
        row(ui, tr!("Lines"), &text.text.len_lines().to_string());
        row(
            ui,
            tr!("Bytes (decoded)"),
            &text.text.len_bytes().to_string(),
        );
    });
}

pub(super) fn draw_name_table(
    ui: &mut egui::Ui,
    state: &AppState,
    doc_id: crate::state::DocumentId,
) {
    let Some(doc) = state.document(doc_id) else {
        return;
    };
    let DocPayload::NameTable(text) = &doc.payload else {
        return;
    };

    ui.heading(tr!("Name Table"));
    ui.separator();

    grid(ui, "name_table_basic", |ui| {
        row(ui, tr!("Name"), &doc.name);
        if doc.path.is_some() {
            row(ui, tr!("Path"), &doc.location());
        }
        let names = text
            .text
            .to_string()
            .lines()
            .filter(|l| !l.is_empty())
            .count();
        row(ui, tr!("Names"), &names.to_string());
    });

    ui.add_space(crate::ui::theme::SPACING_SNUG);
    ui.label(
        egui::RichText::new(tr!(
            "One name per line, in the file's order: the sibling .dat holds each \
             as its hash and may address it by index. Edit them in the center panel."
        ))
        .small()
        .color(theme::TEXT_SECONDARY),
    );
}

pub(super) fn draw_meta(
    ui: &mut egui::Ui,
    state: &AppState,
    doc_id: crate::state::DocumentId,
    _selection: Option<SelectionKey>,
) {
    let Some(doc) = state.document(doc_id) else {
        return;
    };
    let DocPayload::Meta(meta) = &doc.payload else {
        return;
    };

    ui.heading(tr!("Meta Document"));
    ui.separator();

    let lib = meta.schema();
    let type_name = meta.type_name();
    let resolved = lib.resolve_any(type_name);
    let internals = shows_internals(state);

    grid(ui, "meta_doc_basic", |ui| {
        row(ui, tr!("Name"), &doc.name);
        if doc.path.is_some() {
            row(ui, tr!("Path"), &doc.location());
        }
        row(ui, tr!("Schema type"), type_name);
        if let Some(r) = &resolved {
            if internals {
                row(ui, tr!("Defined in"), &r.def.source_path);
            }
            row(ui, tr!("Fields"), &r.fields.len().to_string());
            if let Some(base) = &r.def.base {
                row(ui, tr!("Base"), base);
            }
        }
        row(
            ui,
            tr!("Size"),
            &or_job::human_bytes(meta.raw_bytes.len() as u64),
        );
        if internals {
            row(ui, tr!("Revision"), &meta.revision().to_string());
        }
        if let Some(err) = &meta.parse_error {
            row(ui, tr!("Parse error"), err);
        }
    });
    if meta.keeps_a_checksum() {
        ui.label(tr!("The CHKS checksum is kept as it was read and is not recomputed, so the game may refuse the saved file."));
    }
    if meta.gta6_library {
        draw_untyped(ui, meta);
    }
    super::gta6::meta_ids::draw(ui, doc_id, meta);
}

/// What of a GTA VI data XML GTA VI's library does not type, which is kept as text.
fn draw_untyped(ui: &mut egui::Ui, meta: &crate::state::MetaDocument) {
    if let Some(name) = &meta.gta6_untyped {
        ui.label(tr!("GTA VI's library holds no structure {name}, so the whole document is untyped and kept as text.", name = name));
        return;
    }
    let untyped = meta.gta6_untyped_elements;
    if untyped > 0 {
        ui.label(tr_n!(
            "{count} element GTA VI's library does not hold is untyped and kept as text.",
            "{count} elements GTA VI's library does not hold are untyped and kept as text.",
            untyped
        ));
    }
}
