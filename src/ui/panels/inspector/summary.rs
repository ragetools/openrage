//! What a file is, in a modder's words and units, read from its owned value:
//! the first thing the inspector shows of it.

use or_io::codec::mesh::VertexSource;
use or_io::gta5::{CLightAttr, DrawableTarget, GtaFragType, PhBoundAny, RmcDrawable};

use super::*;

/// A summary's rows: a label, and a value in words and units.
pub(super) type Facts = Vec<(String, String)>;

const DETAIL: [&str; 4] = [
    tr_key!("High detail"),
    tr_key!("Medium detail"),
    tr_key!("Low detail"),
    tr_key!("Very low detail"),
];

/// The heading, name and edition of `doc`, what its owned value holds, then `extra`.
pub(super) fn draw_summary(ui: &mut egui::Ui, doc: &crate::state::Document, extra: Facts) {
    ui.heading(doc.kind().info().noun);
    ui.separator();
    let mut facts = vec![(tr!("Name").to_string(), doc.file_name())];
    facts.extend(edition(doc).map(|e| (tr!("Edition").to_string(), e)));
    if let DocPayload::Resource(asset) = &doc.payload {
        facts.extend(asset_facts(asset));
    }
    facts.extend(extra);
    draw_facts_grid(ui, "summary", &facts);
}

/// `facts` in the body font, which fits a sentence in the panel's width where a monospace one does not.
pub(super) fn draw_facts_grid(ui: &mut egui::Ui, id: &str, facts: &Facts) {
    grid(ui, id, |ui| {
        for (label, value) in facts {
            if !filter_matches(ui.ctx(), label) {
                continue;
            }
            ui.label(
                egui::RichText::new(label)
                    .small()
                    .color(theme::TEXT_SECONDARY),
            );
            let shown = ui
                .add(egui::Label::new(value.as_str()).sense(egui::Sense::click()))
                .on_hover_text(tr!("Click to copy."));
            if shown.clicked() {
                ui.ctx().copy_text(value.clone());
            }
            ui.end_row();
        }
    });
}

/// `Legacy, version 165`: the edition a resource's own version names, and the file's own version once a save would write another.
pub(super) fn edition(doc: &crate::state::Document) -> Option<String> {
    // A GTA VI body is of neither GTA V edition, whatever its resource's version reads as.
    if doc
        .rpf9_session()
        .is_some_and(|rpf9| crate::state::rpf::rpf9_scan::from_gta_vi(rpf9, doc.path.as_deref()))
    {
        return None;
    }
    let version = doc.resource.as_ref()?.seal.version();
    let format = or_io::gta5::formats::format(doc.kind().extension())?;
    let target = format.target_of_version(version).ok()?;
    let edition = target.edition_label();
    Some(match doc.opened_version() {
        Some(opened) if opened != version => tr!(
            "{edition}, version {version} when saved; the file is version {opened}",
            edition = edition,
            version = version,
            opened = opened
        ),
        _ => tr!(
            "{edition}, version {version}",
            edition = edition,
            version = version
        ),
    })
}

fn asset_facts(asset: &or_io::Asset) -> Facts {
    use or_io::Asset;
    match asset {
        Asset::Drawable(d) => drawable_facts(&d.base, &d.lights, d.bound.as_deref()),
        Asset::DrawableGen9(d) => drawable_facts(&d.base, &d.lights, d.bound.as_deref()),
        Asset::Fragment(f) => fragment_facts(f),
        Asset::FragmentGen9(f) => fragment_facts(f),
        Asset::TextureDict(d) => {
            texture_facts(d.entries.iter().flatten().map(|t| t.backing_store.len()))
        }
        Asset::TextureDictGen9(d) => {
            texture_facts(d.entries.iter().flatten().map(|t| t.pixels.len()))
        }
        Asset::DrawableDictGen9(d) => vec![(tr!("Drawables").into(), d.entries.len().to_string())],
        Asset::Bounds(b) => {
            let header = b.header();
            let (min, max) = (
                header.bounding_box_min(),
                &header.bounding_box_max_xyz_margin_w,
            );
            vec![
                (tr!("Collision").into(), bound_words(b)),
                (
                    tr!("Dimensions").into(),
                    size(max.x - min[0], max.y - min[1], max.z - min[2]),
                ),
                (tr!("Radius").into(), metres(header.radius_around_centroid)),
            ]
        }
        _ => Vec::new(),
    }
}

/// `4.8 × 9.55 × 0.38 m`.
fn size(x: f32, y: f32, z: f32) -> String {
    format!("{} × {} × {}", number(x), number(y), metres(z))
}

fn texture_facts(sizes: impl Iterator<Item = usize>) -> Facts {
    let (count, bytes) = sizes.fold((0, 0), |(n, b), size| (n + 1, b + size));
    vec![
        (tr!("Textures").into(), count.to_string()),
        (tr!("Memory").into(), or_job::human_bytes(bytes as u64)),
    ]
}

/// A drawable's levels of detail, shaders and their textures, size, rig, lights and collision.
pub(super) fn drawable_facts<T: DrawableTarget>(
    drawable: &RmcDrawable<T>,
    lights: &[CLightAttr],
    bound: Option<&PhBoundAny>,
) -> Facts {
    let lods = &drawable.lod_group;
    let mut facts: Facts = (lods.lods.iter().zip(lods.lod_distances))
        .zip(DETAIL)
        .filter(|((lod, _), _)| !lod.models.is_empty())
        .map(|((lod, distance), detail)| {
            let vertices: usize = (lod.models.iter())
                .flat_map(|m| m.geometries.iter())
                .map(|g| g.vertex_buffer.vertex_declared())
                .sum();
            let vertices = tr_n!("{count} vertex", "{count} vertices", vertices);
            let words = match lod.models.len() {
                1 => tr!(
                    "{vertices}, to {distance}",
                    vertices = vertices,
                    distance = metres(distance)
                ),
                n => tr!(
                    "{models}, {vertices}, to {distance}",
                    models = tr_n!("{count} model", "{count} models", n),
                    vertices = vertices,
                    distance = metres(distance)
                ),
            };
            (crate::i18n::tr(detail).to_string(), words)
        })
        .collect();

    let group = drawable.shader_group.as_deref();
    let shaders = group.map_or(&[][..], |g| &g.shaders[..]);
    facts.push((tr!("Shaders").into(), counted(shaders.len())));
    // A shader, then each texture it samples on a row of its own.
    for shader in shaders {
        let mut label = format!("  {}", shader_name(T::effect_hash(shader)));
        let textures = group.map(|g| T::bound_names(shader, g)).unwrap_or_default();
        if textures.is_empty() {
            facts.push((label, tr!("no textures").into()));
            continue;
        }
        for texture in textures {
            facts.push((std::mem::take(&mut label), texture.to_string()));
        }
    }

    let (min, max) = (&lods.bounds_box.min, &lods.bounds_box.max);
    facts.push((
        tr!("Dimensions").into(),
        size(max.x - min.x, max.y - min.y, max.z - min.z),
    ));
    facts.push((
        tr!("Radius").into(),
        metres(lods.bounds_sphere.center_and_radius.w),
    ));
    let bones = drawable.skeleton.as_deref().map_or(0, |s| s.bones.len());
    let bones = match bones {
        0 => tr!("none").to_string(),
        n => tr_n!("{count} bone", "{count} bones", n),
    };
    facts.push((tr!("Skeleton").into(), bones));
    facts.push((tr!("Lights").into(), counted(lights.len())));
    facts.push((
        tr!("Collision").into(),
        bound.map_or(tr!("none").into(), bound_words),
    ));
    let embedded = (group.and_then(|g| g.texture_dictionary.as_deref()))
        .map_or(0, |d| d.entries.iter().flatten().count());
    facts.push((tr!("Embedded textures").into(), counted(embedded)));
    facts
}

/// A fragment's drawable, then its other drawables, physics parts, glass and cloth.
fn fragment_facts<T: DrawableTarget>(fragment: &GtaFragType<T>) -> Facts {
    let mut facts = match fragment.common_drawable.as_deref() {
        Some(d) => drawable_facts(&d.base, &fragment.lights, d.bound.as_deref()),
        None => vec![(tr!("Drawable").into(), tr!("none").into())],
    };
    facts.push((
        tr!("Extra drawables").into(),
        counted(fragment.extra_drawables.len()),
    ));
    facts.push((tr!("Physics parts").into(), counted(fragment.child_count())));
    facts.push((
        tr!("Glass windows").into(),
        counted(fragment.glass_pane_model_infos.len()),
    ));
    facts.push((tr!("Cloth").into(), counted(fragment.env_cloth.len())));
    facts
}

/// `composite, 3 parts`: a bound's type and what it is made of.
pub(super) fn bound_words(bound: &PhBoundAny) -> String {
    let kind = crate::ui::panels::hierarchy::bound_type_name(bound);
    match bound {
        PhBoundAny::PhBoundComposite(c) => tr_n!(
            "{kind}, {count} part",
            "{kind}, {count} parts",
            c.bounds.len(),
            kind = kind
        ),
        _ => match crate::ui::panels::hierarchy::bound_geometry(bound) {
            Some(g) => tr_n!(
                "{kind}, {count} polygon",
                "{kind}, {count} polygons",
                g.polygons.len(),
                kind = kind
            ),
            None => kind,
        },
    }
}

/// `none`, or the number.
fn counted(n: usize) -> String {
    if n == 0 {
        tr!("none").into()
    } else {
        n.to_string()
    }
}

/// `1 model`, `2 models`.
pub(crate) fn plural(n: usize, noun: &str) -> String {
    if n == 1 {
        format!("1 {noun}")
    } else {
        format!("{n} {noun}s")
    }
}

/// A length to two decimals at most, with no trailing zero.
fn number(v: f32) -> String {
    let text = format!("{v:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

pub(super) fn metres(v: f32) -> String {
    format!("{} m", number(v))
}
