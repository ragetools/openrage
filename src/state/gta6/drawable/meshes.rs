//! A scanned GTA VI drawable's meshes at a level of detail: each geometry whose positions read,
//! with its material's base-colour texture, and skinned where a GTA VI clip poses a skeleton.

use glam::{Vec3, Vec4};
use or_io::gta6::headerless::{Drawable, Geometry, Model, ParameterValue, Skeleton, Vertices};
use or_renderer::gta6::overrides::Part;
use or_renderer::MeshVertex;

use crate::state::debug_channel::DebugChannel;
use crate::state::gta6::bodies::resource::{drawable_of, texture_name};
use crate::state::meshes::{face_normals, MeshUpload};

/// The skeleton a GTA VI clip poses, and the drawable's own, which its meshes are skinned to.
type Posing<'a> = (&'a Skeleton, Option<&'a Skeleton>);

/// The meshes of `parts` at `lod`, each skinned to `body` through its own skeleton, the one of
/// `skeletons` at its place, by bone name; a geometry that does not join is drawn at bind.
// ⚠ A part's `place` is not applied: a character's parts stand where the skeleton puts them.
pub(crate) fn skinned_parts(
    gta6: &crate::state::gta6::session::Gta6Session,
    parts: &[Part],
    skeletons: &[Option<Skeleton>],
    body: &Skeleton,
    lod: usize,
    channel: Option<DebugChannel>,
    srgb: &dyn Fn(u64) -> Option<bool>,
) -> Vec<MeshUpload> {
    let mut out = Vec::new();
    for (k, part) in parts.iter().enumerate() {
        let Some(drawable) = drawable_of(&part.resource, None) else {
            continue;
        };
        let own = skeletons.get(k).and_then(Option::as_ref);
        out.extend(meshes_at(
            gta6,
            drawable,
            lod,
            Some((body, own)),
            channel,
            srgb,
        ));
    }
    out
}

/// The level of detail `lod`, or the first where that one has no models.
pub(crate) fn level_drawn(drawable: &Drawable, lod: usize) -> usize {
    let models = drawable.levels.get(lod).and_then(Option::as_ref);
    match models.is_some_and(|models| !models.is_empty()) {
        true => lod,
        false => 0,
    }
}

/// The models of the level of detail `lod`, or of the first level where that one has none,
/// filtered to those drawn in the main view.
pub(crate) fn drawn_level(drawable: &Drawable, lod: usize) -> impl Iterator<Item = &Model> {
    let models = drawable.levels[level_drawn(drawable, lod)]
        .as_deref()
        .unwrap_or(&[]);
    or_io::gta6::headerless::main_view_models(models)
}

pub(crate) fn meshes_at(
    gta6: &crate::state::gta6::session::Gta6Session,
    drawable: &Drawable,
    lod: usize,
    posing: Option<Posing<'_>>,
    channel: Option<DebugChannel>,
    srgb: &dyn Fn(u64) -> Option<bool>,
) -> Vec<MeshUpload> {
    let bases = base_colours(drawable, srgb);
    let mut out = Vec::new();
    for model in drawn_level(drawable, lod) {
        for g in model.geometries.iter().flatten() {
            let Some(mut mesh) = upload(gta6, &bases, g, channel) else {
                continue;
            };
            if let Some((skeleton, own)) = posing {
                let positions: Vec<[f32; 3]> = mesh.vertices.iter().map(|v| v.position).collect();
                let normals: Vec<[f32; 3]> = mesh.vertices.iter().map(|v| v.normal).collect();
                // One that does not join is drawn at bind; the animation's inspector names it.
                let extra = &drawable.extra_skeletons;
                mesh.skinning = or_anim::gta6::skin_with_extra(
                    &g.vertices,
                    &positions,
                    &normals,
                    model,
                    own,
                    extra,
                    skeleton,
                )
                .ok();
            }
            out.push(mesh);
        }
    }
    out
}

/// The hash a material's base-colour texture record states.
const DIFFUSE_TEX: u32 = or_io::gta6::hash::name_hash32(b"DiffuseTex");

/// The hash a material's normal map's texture record states.
const BUMP_TEX: u32 = or_io::gta6::hash::name_hash32(b"BumpTex");

/// A shader's texture key, and whether it is the normal map of a material that has no colour map.
type DrawnTexture = Option<(u64, bool)>;

/// Each shader's base-colour key: its `DiffuseTex` record's when bound, else the first key `srgb`
/// holds, else the first key it knows nothing of, which asks for its pack; and where none of the
/// three is, its `BumpTex` record's, as the normal map that shades it. ⚠ A key a pack states
/// as linear is a data or normal map: drawn as a colour it tints the whole mesh green and blue.
pub(crate) fn base_colours(
    drawable: &Drawable,
    srgb: &dyn Fn(u64) -> Option<bool>,
) -> Vec<DrawnTexture> {
    (drawable.shaders.iter())
        .map(|s| {
            let key = |slot: u8| s.texture_keys.get(usize::from(slot)).copied().flatten();
            let record = |hash: u32| {
                (s.parameters.iter()).find_map(|p| match p.value {
                    ParameterValue::Texture { slot } if p.hash == hash => key(slot),
                    _ => None,
                })
            };
            let keys = || s.texture_keys.iter().flatten().copied();
            let colour = record(DIFFUSE_TEX)
                .or_else(|| keys().find(|k| srgb(*k) == Some(true)))
                .or_else(|| keys().find(|k| srgb(*k).is_none()));
            (colour.map(|key| (key, false))).or_else(|| record(BUMP_TEX).map(|key| (key, true)))
        })
        .collect()
}

/// The channels of `v` that hold a value for each of `count` vertices, as the Channel view names
/// them, each with its value for each vertex.
fn channels_of(v: &Vertices, count: usize) -> Vec<(DebugChannel, Vec<[f32; 4]>)> {
    let lanes = |c: &[[f32; 3]]| c.iter().map(|[x, y, z]| [*x, *y, *z, 0.0]).collect();
    let uv = |c: &[[f32; 2]]| c.iter().map(|[u, v]| [*u, *v, 0.0, 0.0]).collect();
    let mut out: Vec<(DebugChannel, Vec<[f32; 4]>)> =
        vec![(DebugChannel::Normal, lanes(&v.normals))];
    out.extend(
        (v.colours.iter()).map(|(c, values)| (DebugChannel::Colour(c - 24), values.clone())),
    );
    out.extend((v.uvs.iter()).map(|(c, values)| (DebugChannel::Texcoord(c - 28), uv(values))));
    out.push((DebugChannel::Tangent(0), v.tangents.clone()));
    out.extend(
        (v.uv_tangents.iter()).map(|(c, values)| (DebugChannel::Tangent(c - 8), values.clone())),
    );
    out.push((DebugChannel::Reference, over_extent(&v.reference)));
    out.retain(|(_, values)| values.len() == count);
    out
}

/// Each reference position from a quarter to one along each axis of the box of those the geometry
/// holds, its source's offset being unknown; black where a vertex holds none.
fn over_extent(reference: &[Option<[f32; 3]>]) -> Vec<[f32; 4]> {
    let held = reference.iter().flatten().map(|p| Vec3::from(*p));
    let (low, high) = held.fold((Vec3::MAX, Vec3::MIN), |(lo, hi), p| (lo.min(p), hi.max(p)));
    let span = (high - low).max(Vec3::splat(f32::EPSILON));
    (reference.iter())
        .map(|p| match p {
            Some(p) => (Vec3::splat(0.25) + 0.75 * (Vec3::from(*p) - low) / span).extend(1.0),
            None => Vec4::W,
        })
        .map(|c| c.to_array())
        .collect()
}

pub(crate) fn upload(
    gta6: &crate::state::gta6::session::Gta6Session,
    bases: &[DrawnTexture],
    geometry: &Geometry,
    channel: Option<DebugChannel>,
) -> Option<MeshUpload> {
    let texture = bases.get(usize::from(geometry.shader)).copied().flatten();
    let positions = geometry.positions.as_ref().ok()?;
    let channels = channels_of(&geometry.vertices, positions.len());
    let shown = (channels.iter()).find(|(c, _)| Some(*c) == channel);
    let shown = shown.map(|(c, values)| (*c, values));
    // Every corner is a u16 vertex-list entry, so the narrowing loses nothing.
    let corners: Vec<u16> = geometry
        .triangles
        .iter()
        .flatten()
        .map(|&i| i as u16)
        .collect();
    let mut normals = geometry.vertices.normals.clone();
    if normals.len() != positions.len() {
        face_normals(positions, &corners, &mut normals);
    }
    let uvs = geometry
        .vertices
        .uvs
        .iter()
        .find(|(channel, _)| *channel == 28)
        .map(|(_, uvs)| uvs.as_slice());
    let vertices = positions
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let uv = uvs.and_then(|uvs| uvs.get(i)).copied().unwrap_or_default();
            match shown {
                Some((c, values)) => {
                    MeshVertex::new_coloured(*p, normals[i], uv, c.visualise(values[i]))
                }
                None => MeshVertex::new(*p, normals[i], uv),
            }
        })
        .collect();
    Some(MeshUpload {
        vertices,
        indices: corners.into_iter().map(u32::from).collect(),
        texture_name: texture.map(|(key, _)| texture_name(gta6, key)),
        bump: texture.is_some_and(|(_, bump)| bump),
        skinning: None,
        palette_bones: Vec::new(),
        channels: channels.into_iter().map(|(c, _)| c).collect(),
        source: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Mat4;
    use or_io::gta6::headerless::{Palette, Resource};

    fn geometry(positions: Vec<[f32; 3]>, vertices: Vertices) -> Geometry {
        Geometry {
            shader: 0,
            vertex_count: positions.len() as u32,
            channels: Vec::new(),
            triangles: vec![[0, 1, 2]],
            positions: Ok(positions),
            vertices,
            vertex_data: Vec::new(),
            index_data: Vec::new(),
        }
    }

    fn drawable(geometries: Vec<Geometry>) -> Drawable {
        Drawable {
            name: "box#dr".to_string(),
            box_min: [0.0; 3],
            box_max: [1.0, 1.0, 0.0],
            shaders: Vec::new(),
            levels: [
                Some(vec![Model {
                    geometries: geometries.into_iter().map(Ok).collect(),
                    palette: Ok(Palette::Own),
                    matrix_index: 0,
                    render_mask: 1,
                }]),
                None,
                None,
                None,
            ],
            lod_distances: [9998.0; 4],
            bound: None,
            embedded: None,
            extra_skeletons: Vec::new(),
        }
    }

    #[test]
    fn a_geometry_whose_palette_joins_the_posed_skeleton_moves_with_it_and_one_that_does_not_stays()
    {
        use or_io::gta6::hash::name_hash32;
        use or_io::gta6::headerless::Bone;
        let bone = |name: &str, [x, y, z]: [f32; 3]| Bone {
            name: name.to_string(),
            hash: name_hash32(name.as_bytes()),
            parent: None,
            parent_hash: 0,
            rotation: [0.0, 0.0, 0.0, 1.0],
            translation: [x, y, z],
            scale: [1.0; 3],
            inverse_bind: [
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [0.0, 0.0, 1.0],
                [-x, -y, -z],
            ],
        };
        let skeleton = Skeleton {
            bones: vec![
                bone("SKEL_ROOT", [0.0, 0.0, 1.0]),
                bone("SKEL_Head", [0.2, -0.1, 1.6]),
            ],
        };
        let triangle = vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        let lanes = Vertices {
            weights: vec![(16, vec![[1.0, 0.0, 0.0, 0.0]; 3])],
            joints: vec![(20, vec![[0; 4]; 3])],
            ..Vertices::default()
        };
        let with_palette = |hash: &[u8]| {
            let mut d = drawable(vec![geometry(triangle.clone(), lanes.clone())]);
            d.levels[0].as_mut().unwrap()[0].palette = Ok(Palette::Hashes(vec![name_hash32(hash)]));
            d
        };

        let gta6 = crate::state::gta6::session::Gta6Session::default();
        let mut meshes = meshes_at(
            &gta6,
            &with_palette(b"SKEL_Head"),
            0,
            Some((&skeleton, None)),
            None,
            &|_| None,
        );
        let skinning = meshes[0].skinning.as_ref().expect("the geometry joins");
        assert_eq!(
            skinning.bones_used,
            [1],
            "palette entry 0 is the head, bone 1"
        );
        let step = Vec3::new(0.5, 0.25, -0.75);
        let skin = [Mat4::IDENTITY, Mat4::from_translation(step)];
        assert!(meshes[0].apply_pose(&skin, &mut Vec::new(), &mut Vec::new()));
        let moved = Vec3::from(meshes[0].vertices[1].position);
        assert!(
            moved.distance(Vec3::from(triangle[1]) + step) < 1e-5,
            "{moved}"
        );

        let unposed = meshes_at(&gta6, &with_palette(b"SKEL_Head"), 0, None, None, &|_| None);
        assert!(unposed[0].skinning.is_none(), "no clip poses a skeleton");
        let missing = meshes_at(
            &gta6,
            &with_palette(b"SKEL_Missing"),
            0,
            Some((&skeleton, None)),
            None,
            &|_| None,
        );
        assert!(missing[0].skinning.is_none(), "drawn at bind");
        assert_eq!(missing[0].vertices[1].position, triangle[1]);
    }

    #[test]
    fn each_part_joins_the_body_skeleton_through_its_own_by_bone_name() {
        use or_io::gta6::hash::name_hash32;
        use or_io::gta6::headerless::Bone;
        let bone = |name: &str| Bone {
            name: name.to_string(),
            hash: name_hash32(name.as_bytes()),
            parent: None,
            parent_hash: 0,
            rotation: [0.0, 0.0, 0.0, 1.0],
            translation: [0.0; 3],
            scale: [1.0; 3],
            inverse_bind: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [0.0; 3]],
        };
        let skeleton = |names: &[&str]| Skeleton {
            bones: names.iter().map(|n| bone(n)).collect(),
        };
        let body = skeleton(&["SKEL_ROOT", "SKEL_Spine0", "SKEL_Head"]);
        let lanes = Vertices {
            weights: vec![(16, vec![[1.0, 0.0, 0.0, 0.0]; 3])],
            joints: vec![(20, vec![[0; 4]; 3])],
            ..Vertices::default()
        };
        let triangle = vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        let part = || Part {
            place: Mat4::IDENTITY,
            resource: Resource::Drawable(drawable(vec![geometry(triangle.clone(), lanes.clone())])),
        };
        // Each part's vertices name bone 0 of its own skeleton, which the body holds elsewhere.
        let own = [
            Some(skeleton(&["SKEL_Head"])),
            Some(skeleton(&["SKEL_Spine0", "SKEL_Head"])),
        ];
        let gta6 = crate::state::gta6::session::Gta6Session::default();
        let meshes = skinned_parts(&gta6, &[part(), part()], &own, &body, 0, None, &|_| None);
        let used: Vec<Vec<u16>> = (meshes.iter())
            .map(|m| m.skinning.as_ref().expect("joins").bones_used.clone())
            .collect();
        assert_eq!(used, [vec![2], vec![1]]);
    }

    #[test]
    fn a_geometry_whose_positions_were_refused_draws_nothing() {
        let gta6 = crate::state::gta6::session::Gta6Session::default();
        let mut refused = geometry(vec![[0.0; 3]; 3], Vertices::default());
        refused.positions = Err(or_io::gta6::headerless::HeaderlessError::Positions {
            why: "the decoded vertices do not reach the geometry's box",
        });
        assert!(meshes_at(&gta6, &drawable(vec![refused]), 0, None, None, &|_| None).is_empty());
    }
}
