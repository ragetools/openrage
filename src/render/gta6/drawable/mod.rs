//! A scanned GTA VI body in the model view: a drawable's geometries whose positions read, at the
//! level of detail the preview picks, each with its material's base-colour texture and skinned
//! where a GTA VI clip poses a skeleton; or a bound's triangles and primitive children, each child
//! placed by its matrix.

use std::sync::Arc;

use glam::{Mat3, Mat4, Vec3, Vec4};
use or_io::gta5::data::materials_palette::MaterialPalette;
use or_io::gta5::{
    PhBound, PhBoundAny, PhBoundBox, PhBoundCapsule, PhBoundCylinder, PhBoundDisc, PhBoundSphere,
    Vec4V,
};
use or_io::gta6::headerless::{
    material_key, Bound, BoundChild, ChildBound, Drawable, Primitive, Resource, Skeleton,
};
use or_renderer::gta6::paint::model_name;
use or_renderer::MeshVertex;

use crate::render::bound_meshes::{
    append_polygon_box, append_polygon_capsule, append_polygon_cylinder, append_polygon_sphere,
    append_polygon_triangle, build_bound_meshes,
};
use crate::state::capabilities::GeometryRequest;
use crate::state::debug_channel::DebugChannel;
use crate::state::gta6::bodies::resource::{drawable_of, texture_name};
use crate::state::gta6::drawable::meshes::{
    base_colours, drawn_level, level_drawn, meshes_at, skinned_parts, upload,
};
use crate::state::meshes::{face_normals, MeshUpload};
use crate::state::{AppState, DocPayload, DocumentId};
use or_renderer::gta6::overrides::Part;

mod bound_shapes;
mod wheels;
use bound_shapes::*;
pub(crate) use bound_shapes::{bound_meshes, child_meshes, primitive_meshes_of};
pub(crate) use wheels::{wheel_parts, wheels, Wheel};

/// The meshes of the active GTA VI body: its drawable's chosen level of detail, or its bound's triangles.
pub(crate) fn meshes(req: &GeometryRequest<'_>) -> Vec<MeshUpload> {
    let DocPayload::Gta6Drawable(resource) = &req.doc.payload else {
        return Vec::new();
    };
    let posed = crate::state::gta6::anim::anim_play::gta6_posed(req.state);
    let own = posed
        .as_ref()
        .and_then(|_| own_skeleton(&req.state.gta6, req.doc, req.selection));
    let posing = (posed.as_ref()).map(|p| (p.skeleton, own.as_ref()));
    let (lod, channel) = (
        req.state.preview_scene.lod,
        req.state.preview_scene.debug_channel,
    );
    let srgb = |key: u64| srgb_key(req.state, req.doc.id, key);
    match (drawable_of(resource, req.selection), &**resource) {
        (Some(drawable), _) => {
            let parts = parts_drawn(req.state, req.doc);
            // Every part of a character is skinned to the ped skeleton the clip poses.
            let character = (posed.as_ref()).zip(crate::state::gta6::characters::skeletons_of(
                req.state, req.doc.id,
            ));
            let mut out = match (&parts, character) {
                (Some(parts), Some((posed, skeletons))) => skinned_parts(
                    &req.state.gta6,
                    parts,
                    skeletons,
                    posed.skeleton,
                    lod,
                    channel,
                    &srgb,
                ),
                // A clip poses the weapon's own mesh: no part is skinned to its skeleton.
                (Some(parts), None) if posing.is_none() => (parts.iter())
                    .flat_map(|part| part_meshes(&req.state.gta6, part, lod, channel, &srgb))
                    .collect(),
                _ => {
                    let mut own = meshes_at(&req.state.gta6, drawable, lod, posing, channel, &srgb);
                    let beside = req.beside.into_iter().flatten();
                    own.extend(
                        beside.flat_map(|part| {
                            part_meshes(&req.state.gta6, part, lod, channel, &srgb)
                        }),
                    );
                    own
                }
            };
            out.extend(surface_meshes(drawable));
            out
        }
        (None, Resource::Bound(bound)) => bound_meshes(bound),
        (None, Resource::Cloth(cloth)) => super::cloth::meshes(cloth),
        _ => Vec::new(),
    }
}

/// The base-colour texture of `doc`'s own GTA VI mesh: a weapon's stand-in holds its one tone there,
/// the colour the game shows it in from afar.
pub(crate) fn own_tone(state: &AppState, doc: &crate::state::Document) -> Option<String> {
    let DocPayload::Gta6Drawable(resource) = &doc.payload else {
        return None;
    };
    let drawable = drawable_of(resource, None)?;
    let srgb = |key: u64| srgb_key(state, doc.id, key);
    (meshes_at(
        &state.gta6,
        drawable,
        state.preview_scene.lod,
        None,
        None,
        &srgb,
    )
    .into_iter())
    .find_map(|mesh| mesh.texture_name.filter(|_| !mesh.bump))
}

/// The name of `doc`'s own GTA VI model as the game's documents state it.
pub(crate) fn own_model_name(doc: &crate::state::Document) -> Option<String> {
    let DocPayload::Gta6Drawable(resource) = &doc.payload else {
        return None;
    };
    Some(model_name(&drawable_of(resource, None)?.name).to_string())
}

/// `doc`'s own meshes with each vertex in the colour `surfaces` gives its surface id, which is the
/// fourth byte of the vertex's first colour: how a vehicle's body, trim and glass are told apart.
pub(crate) fn surfaced(
    state: &AppState,
    doc: &crate::state::Document,
    surfaces: &[[u8; 3]],
) -> Option<Vec<MeshUpload>> {
    let DocPayload::Gta6Drawable(resource) = &doc.payload else {
        return None;
    };
    let drawable = drawable_of(resource, None)?;
    let lod = state.preview_scene.lod;
    let srgb = |key: u64| srgb_key(state, doc.id, key);
    let mut meshes = meshes_at(&state.gta6, drawable, lod, None, None, &srgb);
    for (mesh, ids) in meshes.iter_mut().zip(layer_colours(drawable, lod)) {
        let Some(ids) = ids else {
            continue;
        };
        for (vertex, id) in mesh.vertices.iter_mut().zip(ids) {
            let id = (id[3] * 255.0).round() as usize;
            if let Some([r, g, b]) = surfaces.get(id) {
                vertex.colour = [linear(*r), linear(*g), linear(*b), 1.0];
            }
        }
        mesh.texture_name = None;
        mesh.bump = false;
    }
    Some(meshes)
}

/// The eight layers of a weapon part's material, each as its sRGB colour, and whether a vertex of
/// the part names its layer; where none does, a map of the part does, which is not read here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Layers {
    pub colours: [[u8; 3]; 8],
    pub per_vertex: bool,
}

/// The channel of a weapon part's vertex declaration whose second byte names the vertex's layer.
///
/// ⚠ Measured on the parts of two weapons: the byte holds 2, 6, 10 and on by fours, which are layers 0, 1, 2 and on.
const LAYER_CHANNEL: u8 = 24;

/// The layer a vertex's layer colour names: sixty-three times its second byte's share of 255, cut to a whole number, and 7 at the most.
fn layer_of(colour: [f32; 4]) -> usize {
    ((63.0 * colour[1]) as usize).min(7)
}

/// The layer colour of each vertex of each geometry [`meshes_at`] gives a mesh for, in its order; `None` for a geometry that states none.
fn layer_colours(drawable: &Drawable, lod: usize) -> Vec<Option<&Vec<[f32; 4]>>> {
    (drawn_level(drawable, lod))
        .flat_map(|model| model.geometries.iter().flatten())
        .filter(|g| g.positions.is_ok())
        .map(|g| {
            let count = g.positions.as_ref().map_or(0, Vec::len);
            (g.vertices.colours.iter())
                .find(|(channel, values)| *channel == LAYER_CHANNEL && values.len() == count)
                .map(|(_, values)| values)
        })
        .collect()
}

fn linear(srgb: u8) -> f32 {
    (f32::from(srgb) / 255.0).powf(2.2)
}

/// The weapon parts drawn in place of `doc`'s own mesh, each vertex in the colour of the layer of
/// its part's material that it names; `None` where no part is drawn. A part `layers` has no row
/// for is drawn as [`part_meshes`] draws it.
pub(crate) fn layered_parts(
    state: &AppState,
    doc: &crate::state::Document,
    layers: &dyn Fn(&str) -> Option<Layers>,
) -> Option<Vec<MeshUpload>> {
    let parts = parts_drawn(state, doc)?;
    let lod = state.preview_scene.lod;
    let srgb = |key: u64| srgb_key(state, doc.id, key);
    let meshes = parts.iter().flat_map(|part| {
        let drawable = drawable_of(&part.resource, None);
        let stated = drawable.and_then(|d| layers(model_name(&d.name)));
        let (Some(drawable), Some(stated)) = (drawable, stated) else {
            return part_meshes(&state.gta6, part, lod, None, &srgb);
        };
        let mut meshes = part_meshes(&state.gta6, part, lod, None, &srgb);
        let stated_layers = layer_colours(drawable, lod);
        for (mesh, colours) in meshes.iter_mut().zip(stated_layers) {
            let named = colours.filter(|_| stated.per_vertex);
            for (at, vertex) in mesh.vertices.iter_mut().enumerate() {
                let layer = named
                    .and_then(|values| values.get(at))
                    .map_or(0, |v| layer_of(*v));
                let [r, g, b] = stated.colours[layer];
                vertex.colour = [linear(r), linear(g), linear(b), 1.0];
            }
            mesh.texture_name = None;
            mesh.bump = false;
        }
        meshes
    });
    Some(meshes.collect())
}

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

/// A part's meshes at `lod`, in the weapon's frame.
fn part_meshes(
    gta6: &crate::state::gta6::session::Gta6Session,
    part: &Part,
    lod: usize,
    channel: Option<DebugChannel>,
    srgb: &dyn Fn(u64) -> Option<bool>,
) -> Vec<MeshUpload> {
    placed_at(gta6, &part.resource, part.place, lod, channel, srgb)
}

/// The meshes of `resource` at `lod`, each vertex taken through `place`.
fn placed_at(
    gta6: &crate::state::gta6::session::Gta6Session,
    resource: &Resource,
    place: Mat4,
    lod: usize,
    channel: Option<DebugChannel>,
    srgb: &dyn Fn(u64) -> Option<bool>,
) -> Vec<MeshUpload> {
    let Some(drawable) = drawable_of(resource, None) else {
        return Vec::new();
    };
    let normals = Mat3::from_mat4(place).inverse().transpose();
    let mut meshes = meshes_at(gta6, drawable, lod, None, channel, srgb);
    for v in meshes.iter_mut().flat_map(|mesh| &mut mesh.vertices) {
        v.position = (place.transform_point3(Vec3::from(v.position))).to_array();
        v.normal = (normals * Vec3::from(v.normal))
            .normalize_or_zero()
            .to_array();
    }
    meshes
}

/// The levels of `doc`'s GTA VI drawable that hold models, each with the distance it is drawn to.
pub(crate) fn levels(state: &AppState, doc: DocumentId) -> Vec<(usize, f32)> {
    let Some(DocPayload::Gta6Drawable(resource)) = state.document(doc).map(|d| &d.payload) else {
        return Vec::new();
    };
    let Some(drawable) = drawable_of(resource, state.selection.selected(doc)) else {
        return Vec::new();
    };
    (drawable
        .levels
        .iter()
        .zip(drawable.lod_distances)
        .enumerate())
    .filter(|(_, (models, _))| models.as_ref().is_some_and(|m| !m.is_empty()))
    .map(|(level, (_, distance))| (level, distance))
    .collect()
}

/// The bound Collision draws for the active GTA VI body: its drawable's own composite, else its fragment's.
pub(crate) fn embedded_bound(state: &AppState) -> Option<&Bound> {
    let doc = state.active_document()?;
    let DocPayload::Gta6Drawable(resource) = &doc.payload else {
        return None;
    };
    let own =
        drawable_of(resource, state.selection.selected(doc.id)).and_then(|d| d.bound.as_ref());
    match &**resource {
        Resource::DrawableWithBound(r) => own.or(r.bound.as_ref()),
        _ => own,
    }
}

/// The meshes Collision draws for the active GTA VI body: a fragment's children each at its
/// bone, else the composite its drawable embeds.
pub(crate) fn collision_meshes(state: &AppState) -> Vec<MeshUpload> {
    let fragment = state.active_document().and_then(|doc| match &doc.payload {
        DocPayload::Gta6Drawable(r) => match &**r {
            Resource::DrawableWithBound(f) if !f.fragment.children.is_empty() => Some(f),
            _ => None,
        },
        _ => None,
    });
    let Some(f) = fragment else {
        return embedded_bound(state).map(bound_meshes).unwrap_or_default();
    };
    let listed = |k: u16| f.bound.as_ref()?.children.get(usize::from(k));
    (f.fragment.children.iter())
        .flat_map(|c| match c.composite.and_then(listed) {
            Some(listed) if c.bound.is_none() => {
                placed_meshes(&c.matrix, listed.bound.as_ref(), listed.material_id)
            }
            _ => placed_meshes(&c.matrix, c.bound.as_ref(), None),
        })
        .collect()
}

/// The colour the surfaces a drawable's record at 0xD0 holds are drawn in, over its level.
const SURFACE: [f32; 4] = [0.3, 0.8, 0.95, 1.0];

/// A mesh of each surface the record at 0xD0 of `drawable` holds, in its frame and of every level.
fn surface_meshes(drawable: &Drawable) -> Vec<MeshUpload> {
    let Some(Ok(surfaces)) = drawable.embedded.as_deref() else {
        return Vec::new();
    };
    (surfaces.iter().filter(|s| !s.triangles.is_empty()))
        .map(|s| {
            let mut vertices = Vec::with_capacity(3 * s.triangles.len());
            for t in &s.triangles {
                let [a, b, c] = t.map(Vec3::from);
                let n = (b - a).cross(c - a).normalize_or_zero().to_array();
                vertices.extend(
                    t.iter()
                        .map(|p| MeshVertex::new_coloured(*p, n, [0.0; 2], SURFACE)),
                );
            }
            MeshUpload {
                bump: false,
                indices: (0..vertices.len() as u32).collect(),
                vertices,
                texture_name: None,
                skinning: None,
                palette_bones: Vec::new(),
                channels: Vec::new(),
                source: None,
            }
        })
        .collect()
}

/// A geometry's model, its index in the model and its mesh.
pub(crate) type DrawnGeometry = (usize, usize, MeshUpload);

/// The level the model view draws of `doc`'s GTA VI drawable, and each of its geometries whose
/// positions read, at bind, with its model and its index in the model.
pub(crate) fn drawn_geometries(
    state: &AppState,
    doc: DocumentId,
) -> Option<(usize, Vec<DrawnGeometry>)> {
    let DocPayload::Gta6Drawable(resource) = &state.document(doc)?.payload else {
        return None;
    };
    let drawable = drawable_of(resource, state.selection.selected(doc))?;
    let lod = level_drawn(drawable, state.preview_scene.lod);
    // A weapon drawn as its parts shows none of its own geometries to pick.
    if parts_drawn(state, state.document(doc)?).is_some() {
        return Some((lod, Vec::new()));
    }
    let bases = base_colours(drawable, &|key| srgb_key(state, doc, key));
    let mut out = Vec::new();
    for (m, model) in drawable.levels[lod].iter().flatten().enumerate() {
        for (g, geometry) in model.geometries.iter().enumerate() {
            if let Some(mesh) = geometry
                .as_ref()
                .ok()
                .and_then(|g| upload(&state.gta6, &bases, g, None))
            {
                out.push((m, g, mesh));
            }
        }
    }
    Some((lod, out))
}

/// The skeleton of a scanned drawable or fragment, or of the dictionary entry `selection` is in,
/// read when it opened.
fn own_skeleton(
    gta6: &crate::state::gta6::session::Gta6Session,
    doc: &crate::state::Document,
    selection: Option<crate::state::SelectionKey>,
) -> Option<Skeleton> {
    crate::state::gta6::anim::entry_skeletons::shown(gta6, doc, selection)
}

/// Each geometry of the drawn level of `doc` that does not join `skeleton`: its model, its index and why.
pub(crate) fn unjoined(
    gta6: &crate::state::gta6::session::Gta6Session,
    doc: &crate::state::Document,
    selection: Option<crate::state::SelectionKey>,
    lod: usize,
    skeleton: &Skeleton,
) -> Vec<(usize, usize, or_anim::gta6::Unjoined)> {
    let DocPayload::Gta6Drawable(resource) = &doc.payload else {
        return Vec::new();
    };
    let Some(drawable) = drawable_of(resource, selection) else {
        return Vec::new();
    };
    let own = own_skeleton(gta6, doc, selection);
    let mut out = Vec::new();
    for (m, model) in drawn_level(drawable, lod).enumerate() {
        for (g, geometry) in model.geometries.iter().enumerate() {
            let Ok(geometry) = geometry else { continue };
            let Ok(positions) = &geometry.positions else {
                continue;
            };
            let (own, extra) = (own.as_ref(), &drawable.extra_skeletons);
            if let Err(why) = or_anim::gta6::skin_with_extra(
                &geometry.vertices,
                positions,
                &[],
                model,
                own,
                extra,
                skeleton,
            ) {
                out.push((m, g, why));
            }
        }
    }
    out
}

/// Whether the pack that holds `key`, a key of `doc`'s drawable, open or in the install's pack
/// index, states an sRGB format for it, as colour data has: `false` too for a key no pack of its
/// install holds, and `None` for one a pack not indexed or opened yet may hold.
pub(crate) fn srgb_key(state: &AppState, doc: DocumentId, key: u64) -> Option<bool> {
    let name = texture_name(&state.gta6, key);
    let entry = crate::state::gta6::textures::bindings::open_pack_entry(state, &name);
    let code = (entry.map(|e| e.format_code)).or_else(|| state.indexed_texture_format(key));
    let srgb =
        |code: u16| or_io::codec::texture::DxgiFormat::from_raw((code >> 3).into()).is_srgb();
    (code.map(srgb)).or_else(|| state.held_by_no_pack(doc, &name).map(|_| false))
}

/// A child's matrix: its first three rows the axes its vertices are placed along, the fourth its origin.
fn placement(matrix: &[[f32; 4]; 4]) -> Mat4 {
    let axis = |r: [f32; 4]| Vec4::new(r[0], r[1], r[2], 0.0);
    let [x, y, z, w] = *matrix;
    Mat4::from_cols(axis(x), axis(y), axis(z), Vec4::new(w[0], w[1], w[2], 1.0))
}

/// The sphere about the drawable's or the bound's box, which a camera frames.
pub(crate) fn bounds(req: &GeometryRequest<'_>) -> Option<(Vec3, f32)> {
    let DocPayload::Gta6Drawable(resource) = &req.doc.payload else {
        return None;
    };
    let (min, max) = match (drawable_of(resource, req.selection), &**resource) {
        // What is drawn: a ped's part states its box where it sits on the ped, its positions
        // elsewhere, and is drawn where they are.
        (Some(d), _) => {
            let level = drawn_level(d, req.state.preview_scene.lod);
            let geometries = (level.flat_map(|model| model.geometries.iter())).flatten();
            let read = geometries.filter_map(|geometry| geometry.positions.as_ref().ok());
            super::shaded::bounds_of(read.flatten()).map_or((d.box_min, d.box_max), |(min, max)| {
                (min.to_array(), max.to_array())
            })
        }
        (None, Resource::Bound(b)) => (b.box_min, b.box_max),
        (None, Resource::Cloth(c)) => return super::cloth::bounds(c),
        _ => return None,
    };
    let (mut min, mut max) = (Vec3::from(min), Vec3::from(max));
    // The parts a run draws beside the document's drawable as one figure are framed with it.
    for part in req.beside.into_iter().flatten() {
        let Some(d) = drawable_of(&part.resource, None) else {
            continue;
        };
        let level = drawn_level(d, req.state.preview_scene.lod);
        let geometries = (level.flat_map(|model| model.geometries.iter())).flatten();
        let read = geometries.filter_map(|geometry| geometry.positions.as_ref().ok());
        if let Some((lo, hi)) = super::shaded::bounds_of(read.flatten()) {
            for corner in 0..8 {
                let pick = |bit: usize, a: f32, b: f32| if corner & bit == 0 { a } else { b };
                let at = Vec3::new(
                    pick(1, lo.x, hi.x),
                    pick(2, lo.y, hi.y),
                    pick(4, lo.z, hi.z),
                );
                let at = part.place.transform_point3(at);
                (min, max) = (min.min(at), max.max(at));
            }
        }
    }
    let radius = (max - min).length() / 2.0;
    (radius.is_finite() && radius > 0.0).then(|| ((min + max) / 2.0, radius))
}

/// The sphere about the drawn geometries numbered `picked`, counted across the drawn level's models in order.
pub(crate) fn geometries_bounds(
    state: &AppState,
    doc: DocumentId,
    picked: &[usize],
) -> Option<(Vec3, f32)> {
    let DocPayload::Gta6Drawable(resource) = &state.document(doc)?.payload else {
        return None;
    };
    let drawable = drawable_of(resource, state.selection.selected(doc))?;
    let geometries = drawn_level(drawable, state.preview_scene.lod).flat_map(|m| &m.geometries);
    let chosen = (geometries.enumerate()).filter(|(n, _)| picked.contains(n));
    let read = chosen.filter_map(|(_, g)| g.as_ref().ok()?.positions.as_ref().ok());
    let (min, max) = super::shaded::bounds_of(read.flatten())?;
    // A flat surface still needs a camera distance.
    let radius = ((max - min).length() / 2.0).max(0.05);
    radius.is_finite().then(|| ((min + max) / 2.0, radius))
}
