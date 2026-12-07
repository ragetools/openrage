use or_io::gta5::{DrawableTarget, GtaDrawable, PgDictionary};

use crate::state::debug_channel::DebugChannel;
use or_renderer::MeshVertex;

use crate::state::capabilities::{self, GeometryRequest};
use crate::state::meshes::{drawable_meshes, face_normals, fragment_meshes, MeshUpload};
use crate::state::selection::lookup::{
    ydd_selected_entry_index, yld_selected_cloth, ypt_drawable_for_selection,
};
use crate::state::{AppState, DocPayload, MeshSource, SelectionKey};

#[cfg(test)]
pub fn build_meshes_for_active_document(state: &AppState) -> Vec<MeshUpload> {
    build_meshes_for_active_document_with(state, None)
}

pub(crate) fn build_meshes_for_active_document_with(
    state: &AppState,
    beside: Option<&[or_renderer::gta6::overrides::Part]>,
) -> Vec<MeshUpload> {
    if state.active_workspace == crate::state::Workspace::Animation {
        // A GTA VI animation draws the drawable picked for it, posed where it binds.
        if state.active_document().map(|d| d.kind()) == Some(crate::state::DocumentKind::Gta6Anim) {
            let model = crate::state::gta6::anim::anim_play::gta6_model_drawn(state);
            let Some(doc) = model.and_then(|(m, _)| state.document(m)) else {
                return Vec::new();
            };
            let request = GeometryRequest {
                state,
                doc,
                selection: state.selection.selected(doc.id),
                entry: None,
                beside,
            };
            return crate::render::gta6::drawable::meshes(&request);
        }
        return build_meshes_for_preview_scene(state);
    }
    let Some(doc) = state.active_document() else {
        return Vec::new();
    };
    let request = GeometryRequest {
        state,
        doc,
        selection: state.selection.selected(doc.id),
        entry: None,
        beside,
    };
    capabilities::for_payload(&doc.payload)
        .and_then(|row| row.meshes)
        .map(|build| build(&request))
        .unwrap_or_default()
}

pub(crate) mod rows {
    use super::*;

    pub(crate) fn ydr(req: &GeometryRequest<'_>) -> Vec<MeshUpload> {
        let (lod, channel) = (
            req.state.preview_scene.lod,
            req.state.preview_scene.debug_channel,
        );
        match &req.doc.payload {
            DocPayload::Resource(or_io::Asset::Drawable(d)) => {
                drawable_meshes(&d.base, lod, channel)
            }
            DocPayload::Resource(or_io::Asset::DrawableGen9(d)) => {
                drawable_meshes(&d.base, lod, channel)
            }
            _ => Vec::new(),
        }
    }

    pub(crate) fn ydd(req: &GeometryRequest<'_>) -> Vec<MeshUpload> {
        let Some(index) = req
            .selection
            .and_then(|sel| ydd_selected_entry_index(&req.doc.payload, sel))
        else {
            return Vec::new();
        };
        dictionary_meshes(req, Some(index))
    }

    pub(crate) fn yft(req: &GeometryRequest<'_>) -> Vec<MeshUpload> {
        let (lod, channel) = (
            req.state.preview_scene.lod,
            req.state.preview_scene.debug_channel,
        );
        match &req.doc.payload {
            DocPayload::Resource(or_io::Asset::Fragment(frag)) => {
                fragment_meshes(frag, lod, channel)
            }
            DocPayload::Resource(or_io::Asset::FragmentGen9(frag)) => {
                fragment_meshes(frag, lod, channel)
            }
            _ => Vec::new(),
        }
    }

    pub(crate) fn ybn(req: &GeometryRequest<'_>) -> Vec<MeshUpload> {
        match &req.doc.payload {
            DocPayload::Resource(or_io::Asset::Bounds(bound)) => {
                crate::render::bound_meshes::build_bound_meshes(
                    bound,
                    req.state.install.materials_palette.palette_ref(),
                )
            }
            _ => Vec::new(),
        }
    }

    pub(crate) fn yld(req: &GeometryRequest<'_>) -> Vec<MeshUpload> {
        let Some(cloth) = req
            .selection
            .and_then(|sel| yld_selected_cloth(&req.doc.payload, sel))
        else {
            return Vec::new();
        };
        let mut meshes = build_cloth_meshes(cloth);
        if let Some(bound) = cloth.bound_composite.as_ref() {
            meshes.extend(crate::render::bound_meshes::build_composite_meshes(
                bound,
                req.state.install.materials_palette.palette_ref(),
            ));
        }
        meshes
    }

    pub(crate) fn ypt(req: &GeometryRequest<'_>) -> Vec<MeshUpload> {
        build_ypt_meshes(
            &req.doc.payload,
            req.selection,
            req.state.preview_scene.lod,
            req.state.preview_scene.debug_channel,
        )
    }

    pub(crate) fn ydd_scene(req: &GeometryRequest<'_>) -> Vec<MeshUpload> {
        dictionary_meshes(req, req.entry)
    }

    /// The entry `index` of a drawable dictionary, or every entry when `None`.
    fn dictionary_meshes(req: &GeometryRequest<'_>, index: Option<usize>) -> Vec<MeshUpload> {
        fn chosen<T: DrawableTarget>(
            dict: &PgDictionary<GtaDrawable<T>>,
            index: Option<usize>,
            (lod, channel): (usize, Option<DebugChannel>),
        ) -> Vec<MeshUpload> {
            let entries: Vec<&GtaDrawable<T>> = match index {
                Some(index) => dict
                    .entries
                    .get(index)
                    .and_then(Option::as_deref)
                    .into_iter()
                    .collect(),
                None => dict.entries.iter().flatten().map(|d| &**d).collect(),
            };
            entries
                .into_iter()
                .flat_map(|d| drawable_meshes(&d.base, lod, channel))
                .collect()
        }
        let drawn = (
            req.state.preview_scene.lod,
            req.state.preview_scene.debug_channel,
        );
        match &req.doc.payload {
            DocPayload::Resource(or_io::Asset::DrawableDict(dict)) => chosen(dict, index, drawn),
            DocPayload::Resource(or_io::Asset::DrawableDictGen9(dict)) => {
                chosen(dict, index, drawn)
            }
            _ => Vec::new(),
        }
    }

    pub(crate) fn yld_scene(req: &GeometryRequest<'_>) -> Vec<MeshUpload> {
        let DocPayload::Resource(or_io::Asset::ClothDict(dict)) = &req.doc.payload else {
            return Vec::new();
        };
        match req
            .entry
            .and_then(|i| dict.entries.get(i))
            .and_then(|c| c.as_deref())
        {
            Some(cloth) => build_cloth_meshes(cloth),
            None => Vec::new(),
        }
    }

    /// Every polygon as a fan in one neutral colour: no polygon flag bit the corpus sets has a known meaning to colour by.
    pub(crate) fn ynv(req: &GeometryRequest<'_>) -> Vec<MeshUpload> {
        const FILL: [f32; 4] = [0.36, 0.52, 0.26, 1.0];
        let DocPayload::Resource(or_io::Asset::NavMesh(mesh)) = &req.doc.payload else {
            return Vec::new();
        };
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        for corners in crate::render::navmesh::polygons(mesh) {
            if corners.len() < 3 {
                continue;
            }
            let mut normal = glam::Vec3::ZERO;
            for (i, a) in corners.iter().enumerate() {
                normal += a.cross(corners[(i + 1) % corners.len()]);
            }
            // ⚠ Walkable faces up whatever the winding, so the studio shade lights the top.
            let normal = if normal.z < 0.0 { -normal } else { normal }.normalize_or(glam::Vec3::Z);
            let base = vertices.len() as u32;
            vertices.extend(corners.iter().map(|c| {
                MeshVertex::new_coloured(c.to_array(), normal.to_array(), [0.0, 0.0], FILL)
            }));
            for k in 1..corners.len() as u32 - 1 {
                indices.extend([base, base + k, base + k + 1]);
            }
        }
        vec![MeshUpload {
            bump: false,
            vertices,
            indices,
            texture_name: None,
            skinning: None,
            palette_bones: Vec::new(),
            source: None,
            channels: Vec::new(),
        }]
    }
}

fn build_meshes_for_preview_scene(state: &AppState) -> Vec<MeshUpload> {
    let scene = &state.preview_scene;
    let mut out = Vec::new();

    for source in &scene.mesh_sources {
        let Some(doc) = state.document(source.document) else {
            continue;
        };
        extend_from_mesh_source(&mut out, state, doc, source.entry);
    }

    if out.is_empty() && scene.draw_skeleton_model {
        if let Some(skeleton_source) = scene.skeleton_source {
            if let Some(doc) = state.document(skeleton_source.document()) {
                let entry = match skeleton_source {
                    crate::state::SkeletonSource::DictionaryEntry(_, index) => Some(index),
                    _ => None,
                };
                extend_from_mesh_source(&mut out, state, doc, entry);
            }
        }
    }

    out
}

fn extend_from_mesh_source(
    out: &mut Vec<MeshUpload>,
    state: &AppState,
    doc: &crate::state::Document,
    entry: Option<usize>,
) {
    let request = GeometryRequest {
        state,
        doc,
        selection: None,
        entry,
        beside: None,
    };
    if let Some(build) = capabilities::for_payload(&doc.payload).and_then(|row| row.scene_meshes) {
        let source = Some(MeshSource {
            document: doc.id,
            entry,
        });
        out.extend(
            build(&request)
                .into_iter()
                .map(|upload| MeshUpload { source, ..upload }),
        );
    }
}

pub(super) const CLOTH_SURFACE: [f32; 4] = [0.35, 0.72, 0.78, 1.0];

fn build_cloth_meshes(cloth: &or_io::gta5::CharacterCloth) -> Vec<MeshUpload> {
    let Some(controller) = cloth.cloth_controller.as_ref() else {
        return Vec::new();
    };
    let Some(verlet) = crate::state::cloth_helpers::primary_cloth(controller) else {
        return Vec::new();
    };
    let positions = &verlet.cloth_data.vertex_positions;
    if positions.is_empty() || controller.tri_indices.is_empty() {
        return Vec::new();
    }

    let pos: Vec<[f32; 3]> = positions.iter().map(|v| [v.x, v.y, v.z]).collect();
    let mut normals = Vec::new();
    face_normals(&pos, &controller.tri_indices, &mut normals);

    let vertices: Vec<MeshVertex> = pos
        .iter()
        .zip(normals.iter())
        .map(|(p, n)| MeshVertex::new_coloured(*p, *n, [0.0, 0.0], CLOTH_SURFACE))
        .collect();
    let indices: Vec<u32> = controller.tri_indices.iter().map(|&i| i as u32).collect();

    vec![MeshUpload {
        bump: false,
        channels: Vec::new(),
        vertices,
        indices,
        texture_name: None,
        skinning: None,
        palette_bones: Vec::new(),
        source: None,
    }]
}

fn build_ypt_meshes(
    payload: &DocPayload,
    selection: Option<SelectionKey>,
    lod: usize,
    selected_channel: Option<DebugChannel>,
) -> Vec<MeshUpload> {
    let Some(sel) = selection else {
        return Vec::new();
    };
    if sel.dict_hash().is_none() {
        return Vec::new();
    }
    match payload {
        DocPayload::Resource(or_io::Asset::Particles(list)) => {
            ypt_drawable_for_selection(list, sel).map_or_else(Vec::new, |mesh| {
                drawable_meshes(mesh, lod, selected_channel)
            })
        }
        DocPayload::Resource(or_io::Asset::ParticlesGen9(list)) => {
            ypt_drawable_for_selection(list, sel).map_or_else(Vec::new, |mesh| {
                drawable_meshes(mesh, lod, selected_channel)
            })
        }
        _ => Vec::new(),
    }
}

pub fn build_meshes_from_ypt_drawable(
    asset: &or_io::gta5::PtxFxList,
    drawable_hash: u32,
) -> Vec<MeshUpload> {
    or_particle_model::list::model(asset, drawable_hash)
        .map_or_else(Vec::new, |mesh| drawable_meshes(mesh, 0, None))
}
