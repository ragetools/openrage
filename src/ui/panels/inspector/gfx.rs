use super::*;

enum Action {
    Export,
    Import,
}

pub(super) fn draw_gfx(ui: &mut egui::Ui, state: &mut AppState, doc_id: DocumentId) {
    ui.heading(tr!("Scaleform Movie"));
    ui.separator();
    let movie = match state.gfx_movie(doc_id) {
        Ok(movie) => movie,
        Err(why) => {
            ui.colored_label(theme::WARNING, why);
            return;
        }
    };
    let mut action = None;
    ui.label(if movie.compressed {
        tr_n!(
            "SWF version {version}, zlib-compressed, {count} tag",
            "SWF version {version}, zlib-compressed, {count} tags",
            movie.tags.len(),
            version = movie.version
        )
    } else {
        tr_n!(
            "SWF version {version}, uncompressed, {count} tag",
            "SWF version {version}, uncompressed, {count} tags",
            movie.tags.len(),
            version = movie.version
        )
    });
    ui.horizontal(|ui| {
        if ui
            .button(tr!("{icon} Export SWF", icon = ph::EXPORT))
            .on_hover_text(tr!(
                "Write the movie as a standard SWF for an editor such as JPEXS"
            ))
            .clicked()
        {
            action = Some(Action::Export);
        }
        if ui
            .button(tr!("{icon} Replace from SWF", icon = ph::SWAP))
            .on_hover_text(tr!("Replace the movie with an SWF saved from an editor"))
            .clicked()
        {
            action = Some(Action::Import);
        }
    });

    let textures = movie.texture_refs();
    egui::CollapsingHeader::new(tr!("Texture references ({count})", count = textures.len()))
        .id_salt("gfx_textures")
        .show(ui, |ui| {
            egui::Grid::new("gfx_texture_grid")
                .striped(true)
                .show(ui, |ui| {
                    for heading in [tr!("SWF tag"), tr!("Id"), tr!("File"), tr!("Export name")] {
                        ui.strong(heading);
                    }
                    ui.end_row();
                    for t in &textures {
                        ui.monospace(t.tag.to_string());
                        ui.monospace(t.id.to_string());
                        ui.monospace(&t.file_name);
                        ui.monospace(t.export_name.as_deref().unwrap_or(""));
                        ui.end_row();
                    }
                });
        });
    let imports = movie.imports();
    egui::CollapsingHeader::new(tr!("Imports ({count})", count = imports.len()))
        .id_salt("gfx_imports")
        .show(ui, |ui| {
            egui::Grid::new("gfx_import_grid")
                .striped(true)
                .show(ui, |ui| {
                    for heading in [tr!("SWF tag"), tr!("Id"), tr!("Name"), tr!("From")] {
                        ui.strong(heading);
                    }
                    ui.end_row();
                    for i in &imports {
                        ui.monospace(i.tag.to_string());
                        ui.monospace(i.id.to_string());
                        ui.monospace(&i.name);
                        ui.monospace(&i.url);
                        ui.end_row();
                    }
                });
        });

    ui.separator();
    ui.strong(tr!("Tags"));
    let row_height = ui.text_style_height(&egui::TextStyle::Monospace);
    egui::ScrollArea::vertical().id_salt("gfx_tags").show_rows(
        ui,
        row_height,
        movie.tags.len(),
        |ui, rows| {
            for i in rows {
                let tag = &movie.tags[i];
                let defines = tag
                    .character_id()
                    .map(|id| tr!("  defines {id}", id = id))
                    .unwrap_or_default();
                let bytes = tr_n!("{count} byte", "{count} bytes", tag.body.len());
                ui.monospace(format!(
                    "{i:>5}  {:>4} {:<28} {bytes:>15}{defines}",
                    tag.code,
                    tag.name().unwrap_or("?"),
                ));
            }
        },
    );

    let outcome = match action {
        None => return,
        Some(Action::Export) => export(state, doc_id),
        Some(Action::Import) => import(state, doc_id),
    };
    match outcome {
        Ok(Some(done)) => state.show_toast(done),
        Ok(None) => {}
        Err(why) => state.show_error_toast(why),
    }
}

fn export(state: &mut AppState, doc_id: DocumentId) -> Result<Option<String>, String> {
    let swf = state.gfx_swf(doc_id)?;
    let name = state
        .document(doc_id)
        .and_then(|d| d.path.as_ref())
        .and_then(|p| p.file_stem())
        .map_or_else(
            || tr!("movie").to_string(),
            |s| s.to_string_lossy().into_owned(),
        );
    let Some(path) = crate::platform::file_dialogs::ask(tr!("Export Movie as SWF"), |dialog| {
        dialog
            .set_file_name(format!("{name}.swf"))
            .add_filter("SWF", &["swf"])
            .save_file()
    }) else {
        return Ok(None);
    };
    state.export_gfx_swf(&swf, &path)
}

fn import(state: &mut AppState, doc_id: DocumentId) -> Result<Option<String>, String> {
    let Some(path) = crate::platform::file_dialogs::ask(tr!("Replace Movie from SWF"), |dialog| {
        dialog.add_filter("SWF", &["swf"]).pick_file()
    }) else {
        return Ok(None);
    };
    let swf = std::fs::read(&path).map_err(|e| tr!("Read error: {e}", e = e))?;
    state.gfx_import_swf(doc_id, &swf)?;
    Ok(Some(tr!(
        "Replaced the movie from {path}",
        path = path.display()
    )))
}
