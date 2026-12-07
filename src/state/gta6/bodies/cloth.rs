//! A scanned GTA VI cloth record: whether it opens in the model view, and the points and boxes
//! its type lays out.

use std::sync::Arc;

use glam::{Quat, Vec3};
use or_io::container::rpf::{Rpf9Resource, Rpf9Role, Rpf9Signature};
use or_io::gta6::headerless::{read_cloth, Cloth, ClothKind, Resource};

use crate::state::DocPayload;

/// A scanned cloth body as the model view's document where it reads and has vertices to draw.
pub(crate) fn opened(
    signature: Rpf9Signature,
    resource: &Rpf9Resource,
    bytes: &[u8],
) -> Option<DocPayload> {
    if signature.role() != Some(Rpf9Role::Cloth) {
        return None;
    }
    let (virtual_section, physical) = resource.sections(bytes);
    let cloth = read_cloth(virtual_section, Some(physical))
        .ok()
        .filter(drawn)?;
    Some(DocPayload::Gta6Drawable(Arc::new(Resource::Cloth(cloth))))
}

/// Whether `cloth` has positions that are laid out, and so opens in the model view.
fn drawn(cloth: &Cloth) -> bool {
    !points(cloth).is_empty()
}

/// A type-1 record's elements, a type-2 record's vertices, a type-3 record's strand points, or the
/// corners of a type-4 or type-5 record's boxes.
pub(crate) fn points(cloth: &Cloth) -> Vec<Vec3> {
    let of = |points: &[[f32; 4]]| -> Vec<Vec3> { points.iter().map(at).collect() };
    match &cloth.kind {
        ClothKind::Elements { elements, .. } => of(elements.as_slice()),
        ClothKind::Edges { vertices, .. } => of(vertices.as_slice()),
        ClothKind::Mesh(m) => of(m.points.as_slice()),
        ClothKind::Collider { .. } | ClothKind::Shapes { .. } => {
            boxes(cloth).into_iter().flatten().collect()
        }
    }
}

/// The eight corners of each box a type-4 record's half extents turned by its rotation, or a
/// type-5 record's shapes' stated minimum and maximum, give; corner `i` takes the maximum on the
/// axes of its bits 1, 2 and 4.
pub(crate) fn boxes(cloth: &Cloth) -> Vec<[Vec3; 8]> {
    let corners = |lo: Vec3, hi: Vec3, turn: Quat| -> [Vec3; 8] {
        std::array::from_fn(|i| {
            let pick = |bit: usize, lo: f32, hi: f32| if i & bit == 0 { lo } else { hi };
            turn * Vec3::new(
                pick(1, lo.x, hi.x),
                pick(2, lo.y, hi.y),
                pick(4, lo.z, hi.z),
            )
        })
    };
    match &cloth.kind {
        ClothKind::Collider {
            rotation,
            half_extents,
            ..
        } => {
            let q = Quat::from_array(*rotation);
            let turn = match q.is_finite() && q.length_squared() > 1e-12 {
                true => q.normalize(),
                false => Quat::IDENTITY,
            };
            let half = Vec3::from(*half_extents);
            vec![corners(-half, half, turn)]
        }
        ClothKind::Shapes { shapes, .. } => (shapes.iter())
            .map(|s| corners(s.box_min.into(), s.box_max.into(), Quat::IDENTITY))
            .collect(),
        _ => Vec::new(),
    }
}

pub(crate) fn at(p: &[f32; 4]) -> Vec3 {
    Vec3::new(p[0], p[1], p[2])
}
