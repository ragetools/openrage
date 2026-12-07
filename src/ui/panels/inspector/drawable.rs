use super::*;

use or_io::decl::Gen8;
use or_io::gta5::gen8::GrcTexture;
use or_io::gta5::{CLightAttr, PhBoundAny, RmcDrawable};

/// A Legacy drawable's embedded texture, as the inspector shows one.
pub(super) fn draw_drawable_texture(ui: &mut egui::Ui, tex: &GrcTexture, internals: bool) {
    ui.add_space(crate::ui::theme::SPACING_DEFAULT);
    ui.label(
        egui::RichText::new(tr!("Drawable Texture"))
            .strong()
            .color(theme::TEXT_PRIMARY),
    );
    texture_grid(ui, "ydr_drawable_tex", tex, internals);
}

pub(super) fn draw_ydr_drawable_texture(
    ui: &mut egui::Ui,
    drawable: &RmcDrawable<Gen8>,
    target: u64,
    internals: bool,
) {
    let Some(group) = drawable.shader_group.as_deref() else {
        empty(ui, tr!("(drawable has no shader group)"));
        return;
    };
    let Some(td) = group.texture_dictionary.as_deref() else {
        empty(ui, tr!("(shader group has no texture dictionary)"));
        return;
    };
    let found = (td.entries.iter().flatten()).find(|t| texture_selection_key(&t.name) == target);
    match found {
        Some(tex) => draw_drawable_texture(ui, tex, internals),
        None => empty(ui, tr!("Selection is no longer valid")),
    }
}

pub(super) fn draw_ydr_lod_geom(
    ui: &mut egui::Ui,
    drawable: &RmcDrawable<Gen8>,
    lod_idx: u8,
    model_idx: u16,
    geom_idx: Option<u32>,
    internals: bool,
) {
    use or_io::codec::mesh::VertexSource;

    let Some(lod) = drawable.lod_group.lods.get(lod_idx as usize) else {
        return;
    };
    let Some(model) = lod.models.get(model_idx as usize) else {
        return;
    };

    ui.add_space(crate::ui::theme::SPACING_DEFAULT);
    ui.label(
        egui::RichText::new(tr!("Model"))
            .strong()
            .color(theme::TEXT_PRIMARY),
    );
    let total_verts: usize = (model.geometries.iter())
        .map(|g| g.vertex_buffer.vertex_count())
        .sum();
    grid(ui, "ydr_model", |ui| {
        row(ui, tr!("LOD"), &lod_idx.to_string());
        row(ui, tr!("Geometries"), &model.geometries.len().to_string());
        row(ui, tr!("Total verts"), &total_verts.to_string());
        row(
            ui,
            tr!("Skinning"),
            if model.matrix_count > 0 {
                tr!("yes")
            } else {
                tr!("no")
            },
        );
    });

    if let Some(g_idx) = geom_idx {
        if let Some(geom) = model.geometries.get(g_idx as usize) {
            ui.add_space(crate::ui::theme::SPACING_TIGHT);
            ui.label(
                egui::RichText::new(tr!("Geometry"))
                    .strong()
                    .color(theme::TEXT_PRIMARY),
            );
            grid(ui, "ydr_geom", |ui| {
                row(
                    ui,
                    tr!("Vertex count"),
                    &geom.vertex_buffer.vertex_count().to_string(),
                );
                row(
                    ui,
                    tr!("Index count"),
                    &geom.index_buffer.indices.len().to_string(),
                );
                row(
                    ui,
                    tr!("Primitive count"),
                    &geom.primitive_count().to_string(),
                );
                if internals {
                    row(
                        ui,
                        tr!("Vertex stride"),
                        &geom.vertex_buffer.vertex_stride().to_string(),
                    );
                }
            });
        }
    }
}

pub(super) fn draw_ydr_shader(ui: &mut egui::Ui, drawable: &RmcDrawable<Gen8>, idx: usize) {
    let Some(group) = drawable.shader_group.as_deref() else {
        return;
    };
    let Some(shader) = group.shaders.get(idx) else {
        empty(ui, tr!("Selected shader is no longer valid"));
        return;
    };
    ui.add_space(crate::ui::theme::SPACING_DEFAULT);
    ui.label(
        egui::RichText::new(tr!("Shader"))
            .strong()
            .color(theme::TEXT_PRIMARY),
    );
    let effect = shader.basis_hash.get();
    grid(ui, "ydr_shader", |ui| {
        row(ui, tr!("Index"), &idx.to_string());
        let display_name = shader_name(effect);
        row(ui, tr!("Name"), &display_name);
        row(ui, tr!("Effect hash"), &format!("0x{:08X}", effect));
        row(
            ui,
            tr!("Material hash"),
            &format!("0x{:08X}", shader.material_hash.get()),
        );
        row(ui, tr!("Draw bucket"), &shader.draw_bucket.to_string());
        row(
            ui,
            tr!("Texture entries"),
            &shader.textures().count().to_string(),
        );
        row(ui, tr!("Total entries"), &shader.entries.len().to_string());
    });
}

pub(super) fn draw_ydr_light(ui: &mut egui::Ui, lights: &[CLightAttr], idx: usize) {
    let Some(light) = lights.get(idx) else {
        empty(ui, tr!("Selected light is no longer valid"));
        return;
    };
    ui.add_space(crate::ui::theme::SPACING_DEFAULT);
    ui.label(
        egui::RichText::new(tr!("Light source"))
            .strong()
            .color(theme::TEXT_PRIMARY),
    );
    grid(ui, "ydr_light", |ui| {
        row(ui, tr!("Index"), &idx.to_string());
        row(
            ui,
            tr!("Type"),
            match light.light_type {
                1 => "Point",
                2 => "Spot",
                4 => "Capsule",
                _ => "Other",
            },
        );
        row(ui, tr!("Intensity"), &format!("{:.3}", light.intensity));
        row(ui, tr!("Falloff"), &format!("{:.3}", light.falloff));
        row(ui, tr!("Bone tag"), &light.bone_tag.to_string());
        row(ui, tr!("Flags"), &format!("0x{:08X}", light.flags));
    });
}

pub(super) fn draw_ydr_bound(ui: &mut egui::Ui, bound: Option<&PhBoundAny>, target_idx: u32) {
    let Some(root) = bound else {
        return;
    };
    let target_idx = u64::from(target_idx);
    let target = if target_idx == 0 {
        root
    } else {
        let mut idx = 0u64;
        find_child_bound(root, target_idx, &mut idx).unwrap_or(root)
    };
    ui.add_space(crate::ui::theme::SPACING_DEFAULT);
    ui.label(
        egui::RichText::new(tr!("Bound (embedded)"))
            .strong()
            .color(theme::TEXT_PRIMARY),
    );
    draw_bound_grid(ui, "ydr_bound", target);
}
