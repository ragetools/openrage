//! What the runtime's intrinsics do, and the types they read and compute their cells at.

use super::*;

/// What an intrinsic does, read off the runtime the listings come with.
pub(super) enum Does {
    /// Works on its operands alone.
    Works,
    Reads,
    Allocates,
    Calls,
}

pub(super) fn does(name: &str) -> Does {
    let base = name.split('<').next().unwrap_or(name);
    let converts = base.split_once("_to_").is_some_and(|(from, to)| {
        Scalar::from_name(from).is_some() && Scalar::from_name(to).is_some()
    });
    const WORKS: [&str; 8] = [
        "abs_",
        "min_",
        "max_",
        "clamp_",
        "sign_",
        "lerp_",
        "round_half_up_",
        "packed_vector_",
    ];
    const FLOATS: [&str; 11] = [
        "sqrtf", "sinf", "cosf", "tanf", "asinf", "acosf", "atanf", "atan2f", "powf", "floorf",
        "ceilf",
    ];
    if converts || WORKS.iter().any(|p| base.starts_with(p)) || FLOATS.contains(&base) {
        Does::Works
    } else if base.starts_with("array_get_")
        || base.starts_with("bytes_equal_")
        || matches!(base, "array_length" | "array_element_address" | "try_cast")
    {
        Does::Reads
    } else if matches!(base, "box" | "box_at" | "stack_alloc_zeroed") {
        Does::Allocates
    } else {
        Does::Calls
    }
}

/// The type the runtime reads cell `index` of an intrinsic's arguments as, where it reads less than the cell.
pub(super) fn read_as(name: &str, index: usize) -> Option<Scalar> {
    const FLOATS: [&str; 11] = [
        "sqrtf", "sinf", "cosf", "tanf", "asinf", "acosf", "atanf", "atan2f", "powf", "floorf",
        "ceilf",
    ];
    const STEMS: [&str; 7] = [
        "abs",
        "min",
        "max",
        "clamp",
        "lerp",
        "sign",
        "round_half_up",
    ];
    let base = name.split('<').next().unwrap_or(name);
    if let Some((from, to)) = base.split_once("_to_") {
        if let (Some(from), Some(_)) = (Scalar::from_name(from), Scalar::from_name(to)) {
            return (index == 0).then_some(from);
        }
    }
    if FLOATS.contains(&base) {
        return Some(Scalar::F32);
    }
    if let Some((stem, ty)) = base.rsplit_once('_') {
        if let (true, Some(ty)) = (STEMS.contains(&stem), Scalar::from_name(ty)) {
            return Some(ty);
        }
    }
    match (base, index) {
        (array, 1) if array.starts_with("array_") => Some(Scalar::I32),
        ("packed_vector_from_xyz", 0..=2)
        | ("packed_vector_splat", 0)
        | ("packed_vector_scale", 2) => Some(Scalar::F32),
        _ => None,
    }
}

/// The type the runtime computes an intrinsic's one cell at, where it is narrower than the cell.
pub(super) fn yields_as(name: &str) -> Option<Scalar> {
    const FLOATS: [&str; 11] = [
        "sqrtf", "sinf", "cosf", "tanf", "asinf", "acosf", "atanf", "atan2f", "powf", "floorf",
        "ceilf",
    ];
    const STEMS: [&str; 7] = [
        "abs",
        "min",
        "max",
        "clamp",
        "lerp",
        "sign",
        "round_half_up",
    ];
    let base = name.split('<').next().unwrap_or(name);
    if let Some((from, to)) = base.split_once("_to_") {
        if let (Some(_), Some(to)) = (Scalar::from_name(from), Scalar::from_name(to)) {
            return Some(to);
        }
    }
    if FLOATS.contains(&base) || base.starts_with("packed_vector_dot") {
        return Some(Scalar::F32);
    }
    if let Some((stem, ty)) = base.rsplit_once('_') {
        if let (true, Some(ty)) = (STEMS.contains(&stem), Scalar::from_name(ty)) {
            return Some(if stem == "sign" { Scalar::I32 } else { ty });
        }
    }
    if base == "array_length" {
        return Some(Scalar::I32);
    }
    base.strip_prefix("array_get_").and_then(Scalar::from_name)
}
