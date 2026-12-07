use super::*;

pub(super) fn draw_ycd(
    ui: &mut egui::Ui,
    state: &mut AppState,
    doc_id: crate::state::DocumentId,
    selection: Option<SelectionKey>,
) {
    use crate::state::selection::lookup::ycd_selected_clip_key;
    use or_anim::clip::{format_name, header, track_name};
    use or_io::gta5::CrClipAny;

    let Some(DocPayload::Resource(or_io::Asset::Clips(dict))) =
        state.document(doc_id).map(|doc| &doc.payload)
    else {
        return;
    };

    let animations = dict
        .anim_dictionary
        .as_deref()
        .map_or(0, |a| a.animations.entries().count());
    // ⚠ Not the dictionary's two flags nor its hash buckets, which the declared grid below lists among its internals.
    let facts: Facts = vec![
        (
            tr!("Clips").into(),
            or_anim::clip::clips(dict).count().to_string(),
        ),
        (tr!("Animations").into(), animations.to_string()),
    ];
    draw_root_summary(ui, state, doc_id, "ycd_root", facts);

    let Some(payload) = state.document(doc_id).map(|doc| &doc.payload) else {
        return;
    };
    let DocPayload::Resource(or_io::Asset::Clips(dict)) = payload else {
        return;
    };
    let Some(key) = selection.and_then(|sel| ycd_selected_clip_key(payload, sel)) else {
        ui.add_space(crate::ui::theme::SPACING_DEFAULT);
        select_in(ui, state, doc_id, tr_key!("a clip"));
        return;
    };
    let Some(clip) = or_anim::clip::clip(dict, key) else {
        return;
    };
    let head = header(clip);

    ui.add_space(crate::ui::theme::SPACING_DEFAULT);
    ui.heading(if head.name.data.is_empty() {
        hash_text(key, None)
    } else {
        head.name.data.clone()
    });
    ui.separator();

    grid(ui, "ycd_clip", |ui| {
        row(
            ui,
            tr!("Key"),
            &hash_text(key, state.install.name_index.name_of(key)),
        );
        row(
            ui,
            tr!("Type"),
            match clip {
                CrClipAny::CrClipAnimation(_) => tr!("single animation"),
                CrClipAny::CrClipAnimations(_) => tr!("animation list"),
                CrClipAny::Base(_) => tr!("unknown"),
            },
        );
        row(
            ui,
            tr!("Duration"),
            &format!("{:.4} s", or_anim::clip::duration(clip)),
        );
        row(
            ui,
            tr!("Looped"),
            &or_anim::clip::is_looped(clip).to_string(),
        );
        row(ui, tr!("Flags"), &format!("{:#04X}", head.flags));
    });

    if let CrClipAny::CrClipAnimation(single) = clip {
        grid(ui, "ycd_clip_window", |ui| {
            row(
                ui,
                tr!("Start time"),
                &format!("{:.4} s", single.start_time),
            );
            row(ui, tr!("End time"), &format!("{:.4} s", single.end_time));
            row(ui, tr!("Rate"), &format!("{:.4}", single.rate));
        });
    }

    if let Some(animation) = or_anim::clip::primary(dict, clip) {
        ui.add_space(crate::ui::theme::SPACING_SNUG);
        ui.label(egui::RichText::new(tr!("Animation")).strong());
        grid(ui, "ycd_anim", |ui| {
            if !animation.name.is_empty() {
                row(ui, tr!("Name"), &animation.name);
            }
            row(ui, tr!("Frames"), &animation.num_frames.to_string());
            row(
                ui,
                tr!("Frames per chunk"),
                &animation.frames_per_chunk.to_string(),
            );
            row(ui, tr!("Duration"), &format!("{:.4} s", animation.duration));
            row(ui, tr!("Blocks"), &animation.blocks.len().to_string());
            row(ui, tr!("DOFs"), &animation.dofs.len().to_string());
            row(
                ui,
                tr!("Bones"),
                &or_anim::clip::bone_ids(animation).len().to_string(),
            );
            row(
                ui,
                tr!("Signature"),
                &format!("{:#010X}", animation.signature),
            );
            row(ui, tr!("Flags"), &format!("{:#06X}", animation.flags));
            if or_anim::clip::is_compact(animation) {
                row(ui, tr!("Compact"), tr!("yes — cannot be decoded"));
            }
        });

        if !animation.dofs.is_empty() {
            ui.add_space(crate::ui::theme::SPACING_SNUG);
            egui::CollapsingHeader::new(tr!(
                "Degrees of freedom ({count})",
                count = animation.dofs.len()
            ))
            .default_open(false)
            .show(ui, |ui| {
                grid(ui, "ycd_dofs", |ui| {
                    for (i, dof) in animation.dofs.iter().take(64).enumerate() {
                        row(
                            ui,
                            &format!("{i}"),
                            &tr!(
                                "bone {id}, {track}, {format}",
                                id = format!("{:#06X}", dof.id),
                                track = track_name(dof.track),
                                format = format_name(dof.r#type)
                            ),
                        );
                    }
                });
                if animation.dofs.len() > 64 {
                    ui.label(
                        egui::RichText::new(tr!(
                            "… and {count} more",
                            count = animation.dofs.len() - 64
                        ))
                        .small()
                        .color(theme::TEXT_SECONDARY),
                    );
                }
            });
        }
    }

    if let Some(tags) = head.tags.as_deref() {
        ui.add_space(crate::ui::theme::SPACING_SNUG);
        egui::CollapsingHeader::new(tr!("Tags ({count})", count = tags.tags.len()))
            .default_open(false)
            .show(ui, |ui| {
                grid(ui, "ycd_tags", |ui| {
                    row(
                        ui,
                        tr!("Has block tags"),
                        &tags.has_block_tags.get().to_string(),
                    );
                    for (i, tag) in tags.tags.iter().flatten().enumerate() {
                        row(
                            ui,
                            &format!("{i}"),
                            &tr_n!(
                                "{key}  phase {start}..{end}  ({count} attribute)",
                                "{key}  phase {start}..{end}  ({count} attributes)",
                                tag.base.attributes.len(),
                                key = format!("{:#010X}", tag.base.name.key),
                                start = format!("{:.3}", tag.start),
                                end = format!("{:.3}", tag.end)
                            ),
                        );
                    }
                });
            });
    }

    if let Some(properties) = head.properties.as_deref() {
        let properties: Vec<_> = properties
            .properties
            .entries()
            .filter_map(|e| Some((e.key, e.data.as_deref()?)))
            .collect();
        ui.add_space(crate::ui::theme::SPACING_SNUG);
        egui::CollapsingHeader::new(tr!("Properties ({count})", count = properties.len()))
            .default_open(false)
            .show(ui, |ui| {
                grid(ui, "ycd_props", |ui| {
                    for (key, property) in &properties {
                        row(
                            ui,
                            &hash_text(*key, None),
                            &tr_n!(
                                "{count} attribute",
                                "{count} attributes",
                                property.attributes.len()
                            ),
                        );
                    }
                });
            });
    }
}
