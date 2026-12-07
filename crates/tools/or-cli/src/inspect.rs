use std::collections::{BTreeMap, HashMap};
use std::ffi::OsStr;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

use tracing::{error, warn};

use or_io::codec::anim::ChannelWalk;
use or_io::codec::texture::TextureSource;
use or_io::container::paging::FIXED_VIRTUAL_BASE;
use or_io::container::resource::{ResourceEnvelope, ResourceType, Rsc7};
use or_io::decl::{Gen8, Gen9, Raw, View};
use or_io::desc::{FieldRepr, Record, ScalarValue, Value};
use or_io::gta5::drawable::DrawableTarget;
use or_io::gta5::shaders::fxc::FxcArchive;
use or_io::gta5::{
    CharacterCloth, CrClipDictionary, CrSkeletonData, File, GtaDrawable, GtaFragType, PgDictionary,
    PhBound, PhBoundAny, PhBoundComposite, PtxFxList, RmcDrawable,
};
use or_io::Generation;

use crate::format_summary::{
    active_lods, animation_count, cloth_report, entries_of, fragment_bones, has_models,
    truncate_name,
};
use crate::texture::Listing;
use crate::usage_error;

fn files_of(dir: &Path, resource: ResourceType) -> Vec<std::path::PathBuf> {
    if !dir.exists() {
        return Vec::new();
    }

    fs::read_dir(dir)
        .map(|entries| {
            entries
                .filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| resource_of(p) == Some(resource))
                .collect()
        })
        .unwrap_or_default()
}

/// The resource a path names by its extension, in any case.
fn resource_of(path: &Path) -> Option<ResourceType> {
    (path.extension().and_then(OsStr::to_str)).and_then(ResourceType::from_extension)
}

/// The refusal of a file whose extension a command does not read; `accepted` is what it reads.
fn unsupported(accepted: &[ResourceType]) -> String {
    let named: Vec<String> = (accepted.iter())
        .map(|r| format!(".{}", r.extension()))
        .collect();
    match named.as_slice() {
        [one] => format!("Unsupported file type. Use a {one} file."),
        [rest @ .., last] => format!(
            "Unsupported file type. Use {} or {last} files.",
            rest.join(", ")
        ),
        [] => "Unsupported file type.".to_string(),
    }
}

fn yes_no(value: bool) -> &'static str {
    if value {
        "Yes"
    } else {
        "No"
    }
}

/// What `inspect stats` adds up across a folder.
#[derive(Default)]
struct Totals {
    files: usize,
    effects: usize,
    emitters: usize,
    particles: usize,
    textures: usize,
    drawables: usize,
    bounds: usize,
    files_with_textures: usize,
    files_with_drawables: usize,
    texture_formats: HashMap<String, usize>,
    texture_sizes: Vec<(u32, u32)>,
    with_geometry: usize,
    without_geometry: usize,
    bound_types: HashMap<String, usize>,
    cloth: usize,
    cloth_vertices: u32,
    cloth_edges: u32,
    clips: usize,
    animations: usize,
}

impl Totals {
    fn drawable<T: DrawableTarget>(&mut self, drawable: &RmcDrawable<T>) {
        if has_models(drawable) {
            self.with_geometry += 1;
        } else {
            self.without_geometry += 1;
        }
    }

    fn bound(&mut self, bound: &PhBoundAny) {
        self.bounds += 1;
        let kind = format!("{:?}", bound.header().r#type);
        *self.bound_types.entry(kind).or_insert(0) += 1;
    }

    fn texture(&mut self, format: impl std::fmt::Debug, width: u16, height: u16) {
        *self
            .texture_formats
            .entry(format!("{format:?}"))
            .or_insert(0) += 1;
        self.texture_sizes
            .push((u32::from(width), u32::from(height)));
    }
}

/// One format's part of `inspect stats`: a file added to the totals, and the rows printed of it.
type Stats = fn(&Path, &[u8], &mut Totals) -> Result<Vec<String>, String>;

/// Each resource `inspect stats` reads, in the order it reports them.
const STATS: [(ResourceType, Stats); 8] = [
    (ResourceType::Ypt, ypt_stats),
    (ResourceType::Ytd, ytd_stats),
    (ResourceType::Ydr, ydr_stats),
    (ResourceType::Ydd, ydd_stats),
    (ResourceType::Yft, yft_stats),
    (ResourceType::Yld, yld_stats),
    (ResourceType::Ycd, ycd_stats),
    (ResourceType::Ybn, ybn_stats),
];

fn ypt_stats(path: &Path, data: &[u8], totals: &mut Totals) -> Result<Vec<String>, String> {
    if or_io::gta5::formats::target_of_path(path, data).is_gen9() {
        let list = PtxFxList::<Gen9>::from_bytes(data).map_err(|e| e.to_string())?;
        for t in (list.texture_dict.iter()).flat_map(|d| d.entries.iter().flatten()) {
            totals.texture(t.pixel_format(), t.width, t.height);
        }
        Ok(ypt_rows(&list, totals))
    } else {
        let list = PtxFxList::<Gen8>::from_bytes(data).map_err(|e| e.to_string())?;
        for t in (list.texture_dict.iter()).flat_map(|d| d.entries.iter().flatten()) {
            totals.texture(t.pixel_format(), t.width, t.height);
        }
        Ok(ypt_rows(&list, totals))
    }
}

fn ypt_rows<T: DrawableTarget>(list: &PtxFxList<T>, totals: &mut Totals) -> Vec<String> {
    let effects: Vec<_> = (list.effect_rule_dict.iter())
        .flat_map(|d| d.entries.iter().flatten())
        .collect();

    let mut emitters_from_effects = 0;
    let mut particles_from_effects = 0;
    for effect in &effects {
        for em in effect.timeline.events.iter().flatten() {
            emitters_from_effects += 1;
            if !em.particle_rule_name.is_empty() {
                particles_from_effects += 1;
            }
        }
    }

    let emitter_dict = (list.emitter_rule_dict.as_ref()).map_or(0, |d| d.entries.len());
    let particle_dict = (list.particle_rule_dict.as_ref()).map_or(0, |d| d.entries.len());
    let emitters = emitter_dict.max(emitters_from_effects);
    let particles = particle_dict.max(particles_from_effects);

    totals.effects += effects.len();
    totals.emitters += emitters;
    totals.particles += particles;

    let textures = list.texture_dict.as_ref().map_or(0, |d| d.entries.len());
    if list.texture_dict.is_some() {
        totals.files_with_textures += 1;
        totals.textures += textures;
    }

    let drawables = list.model_dict.as_ref().map_or(0, |d| d.entries.len());
    if let Some(dict) = list.model_dict.as_deref() {
        totals.files_with_drawables += 1;
        totals.drawables += drawables;
        for drawable in dict.entries.iter().flatten() {
            totals.drawable(drawable);
        }
    }

    let mut rows = vec![
        format!("│  Effects: {}", effects.len()),
        format!(
            "│  Emitters: {} (dict: {}, from effects: {})",
            emitters, emitter_dict, emitters_from_effects
        ),
        format!(
            "│  Particles: {} (dict: {}, from effects: {})",
            particles, particle_dict, particles_from_effects
        ),
    ];
    if textures > 0 || drawables > 0 {
        rows.push(format!(
            "│  Textures: {}, Drawables: {}",
            textures, drawables
        ));
    }
    rows
}

fn ytd_stats(_path: &Path, data: &[u8], totals: &mut Totals) -> Result<Vec<String>, String> {
    let dict = Listing::from_bytes(data).map_err(|e| e.to_string())?;
    let textures = dict.textures();

    totals.files_with_textures += 1;
    totals.textures += textures.len();
    for texture in &textures {
        totals.texture(texture.pixels.pixel_format(), texture.width, texture.height);
    }

    Ok(vec![format!("│  Textures: {}", textures.len())])
}

fn ydr_stats(path: &Path, data: &[u8], totals: &mut Totals) -> Result<Vec<String>, String> {
    let failed = |e: or_io::Error| e.to_string();
    Ok(
        if or_io::gta5::formats::target_of_path(path, data).is_gen9() {
            ydr_rows(
                &GtaDrawable::<Gen9>::from_bytes(data).map_err(failed)?,
                totals,
            )
        } else {
            ydr_rows(
                &GtaDrawable::<Gen8>::from_bytes(data).map_err(failed)?,
                totals,
            )
        },
    )
}

fn ydr_rows<T: DrawableTarget>(drawable: &GtaDrawable<T>, totals: &mut Totals) -> Vec<String> {
    totals.files_with_drawables += 1;
    totals.drawables += 1;
    totals.drawable(drawable);
    if let Some(bound) = drawable.bound.as_deref() {
        totals.bound(bound);
    }

    let mut rows = vec![format!(
        "│  LODs: {}, Geometry: {}, Skeleton: {}",
        active_lods(drawable),
        yes_no(has_models(drawable)),
        yes_no(drawable.skeleton.is_some()),
    )];
    if !drawable.lights.is_empty() {
        rows.push(format!("│  Lights: {}", drawable.lights.len()));
    }
    if let Some(bound) = drawable.bound.as_deref() {
        rows.push(format!("│  Bound: {:?}", bound.header().r#type));
    }
    rows
}

fn ydd_stats(path: &Path, data: &[u8], totals: &mut Totals) -> Result<Vec<String>, String> {
    let failed = |e: or_io::Error| e.to_string();
    Ok(
        if or_io::gta5::formats::target_of_path(path, data).is_gen9() {
            ydd_rows(
                &PgDictionary::<GtaDrawable<Gen9>>::from_bytes(data).map_err(failed)?,
                totals,
            )
        } else {
            ydd_rows(
                &PgDictionary::<GtaDrawable<Gen8>>::from_bytes(data).map_err(failed)?,
                totals,
            )
        },
    )
}

fn ydd_rows<T: DrawableTarget>(
    dict: &PgDictionary<GtaDrawable<T>>,
    totals: &mut Totals,
) -> Vec<String> {
    let count = entries_of(dict).count();
    if count > 0 {
        totals.files_with_drawables += 1;
    }
    totals.drawables += count;
    for (_, drawable) in entries_of(dict) {
        totals.drawable(drawable);
        if let Some(bound) = drawable.bound.as_deref() {
            totals.bound(bound);
        }
    }

    let mut rows = vec![format!("│  Drawables: {}", count)];
    for (hash, drawable) in entries_of(dict) {
        rows.push(format!(
            "│    {:#010X} {:<32} LODs: {}, Geometry: {}, Skeleton: {}",
            hash,
            truncate_name(&drawable.name, 32),
            active_lods(drawable),
            yes_no(has_models(drawable)),
            yes_no(drawable.skeleton.is_some()),
        ));
    }
    rows
}

fn yft_stats(path: &Path, data: &[u8], totals: &mut Totals) -> Result<Vec<String>, String> {
    let failed = |e: or_io::Error| e.to_string();
    Ok(
        if or_io::gta5::formats::target_of_path(path, data).is_gen9() {
            yft_rows(
                &GtaFragType::<Gen9>::from_bytes(data).map_err(failed)?,
                totals,
            )
        } else {
            yft_rows(
                &GtaFragType::<Gen8>::from_bytes(data).map_err(failed)?,
                totals,
            )
        },
    )
}

fn yft_rows<T: DrawableTarget>(frag: &GtaFragType<T>, totals: &mut Totals) -> Vec<String> {
    let drawables = frag.drawables();
    if !drawables.is_empty() {
        totals.files_with_drawables += 1;
    }
    totals.drawables += drawables.len();
    for drawable in &drawables {
        totals.drawable(drawable);
        if let Some(bound) = drawable.bound.as_deref() {
            totals.bound(bound);
        }
    }
    if let Some(group) = frag.physics_lod_group.as_deref() {
        for lod in group.lods() {
            if let Some(bound) = lod.composite_bounds.as_deref() {
                totals.bound(bound);
            }
        }
    }

    vec![format!(
        "│  Name: {}, Drawables: {}, Bones: {}, Physics children: {}, Lights: {}",
        truncate_name(&frag.tune_name, 32),
        drawables.len(),
        fragment_bones(frag),
        frag.child_count(),
        frag.lights.len(),
    )]
}

fn yld_stats(_path: &Path, data: &[u8], totals: &mut Totals) -> Result<Vec<String>, String> {
    let report = cloth_report(data)?;

    totals.cloth += report.entry_count;
    totals.cloth_vertices += report.total_vertices();
    totals.cloth_edges += report.total_edges();

    let mut rows = vec![format!("│  Cloth entries: {}", report.entry_count)];
    for entry in &report.entries {
        rows.push(format!(
            "│    {:#010X} {:<24} LODs: {:?}, Verts: {}, Edges: {}, Pinned: {}",
            entry.name_hash,
            truncate_name(&entry.name, 24),
            entry.populated_lods,
            entry.vertex_count,
            entry.edge_count,
            entry.pinned_vertex_count,
        ));
    }
    for warning in report.diagnostics.messages() {
        rows.push(format!("│  WARN: {warning}"));
    }
    Ok(rows)
}

fn ycd_stats(_path: &Path, data: &[u8], totals: &mut Totals) -> Result<Vec<String>, String> {
    let dict = CrClipDictionary::from_bytes(data).map_err(|e| e.to_string())?;
    let clips: Vec<_> = or_anim::clip::clips(&dict).collect();

    totals.clips += clips.len();
    totals.animations += animation_count(&dict);

    let mut rows = vec![format!(
        "│  Clips: {}, Animations: {}, Hash buckets: {}",
        clips.len(),
        animation_count(&dict),
        dict.clips.hash.len()
    )];
    for (key, clip) in clips.iter().take(12) {
        let animation = or_anim::clip::primary(&dict, clip);
        rows.push(format!(
            "│    {:#010X} {:<28} {:>6.2}s, {} frames, {} bones",
            key,
            truncate_name(&or_anim::clip::header(clip).name.data, 28),
            or_anim::clip::duration(clip),
            animation.map_or(0, |a| a.num_frames),
            animation.map_or(0, |a| or_anim::clip::bone_ids(a).len()),
        ));
    }
    if clips.len() > 12 {
        rows.push(format!("│    ... and {} more", clips.len() - 12));
    }
    Ok(rows)
}

fn ybn_stats(_path: &Path, data: &[u8], totals: &mut Totals) -> Result<Vec<String>, String> {
    let bound = PhBoundAny::from_bytes(data).map_err(|e| e.to_string())?;
    totals.bound(&bound);

    let mut rows = vec![format!("│  Bound type: {:?}", bound.header().r#type)];
    if let PhBoundAny::PhBoundComposite(c) = &bound {
        rows.push(format!("│  Children: {}", c.bounds.len()));
    }
    if let Some(g) = bound_geometry(&bound) {
        rows.push(format!("│  Vertices: {}", g.compressed_vertices.len()));
        rows.push(format!("│  Polygons: {}", g.polygons.len()));
    }
    Ok(rows)
}

fn cmd_stats(dir: &Path) -> Result<(), String> {
    let found: Vec<(Stats, Vec<std::path::PathBuf>)> = (STATS.iter())
        .map(|&(resource, stats)| (stats, files_of(dir, resource)))
        .collect();
    if found.iter().all(|(_, files)| files.is_empty()) {
        return Err(format!("No resource files found in {}", dir.display()));
    }

    println!("\n╔══════════════════════════════════════════════════════════════════╗");
    println!("║              EXTRACTION STATISTICS REPORT                        ║");
    println!("╚══════════════════════════════════════════════════════════════════╝\n");

    let mut totals = Totals::default();
    for (stats, files) in &found {
        for path in files {
            let filename = path.file_name().unwrap_or_default().to_string_lossy();
            totals.files += 1;

            let data = match fs::read(path) {
                Ok(d) => d,
                Err(e) => {
                    warn!("{}: Failed to read: {}", filename, e);
                    continue;
                }
            };

            match stats(path, &data, &mut totals) {
                Ok(rows) => {
                    println!("┌─ {} ({:.1} KB)", filename, data.len() as f64 / 1024.0);
                    for row in rows {
                        println!("{row}");
                    }
                    println!("└────────────────────────────────────────");
                }
                Err(e) => warn!("{}: Failed to parse: {}", filename, e),
            }
        }
    }

    println!("\n╔══════════════════════════════════════════════════════════════════╗");
    println!("║                      AGGREGATE SUMMARY                           ║");
    println!("╠══════════════════════════════════════════════════════════════════╣");
    println!(
        "║  Files Processed:        {:>6}                                  ║",
        totals.files
    );
    println!("║  ─────────────────────────────────────────────────────────────── ║");
    println!(
        "║  Total Effects:          {:>6}                                  ║",
        totals.effects
    );
    println!(
        "║  Total Emitters:         {:>6}                                  ║",
        totals.emitters
    );
    println!(
        "║  Total Particles:        {:>6}                                  ║",
        totals.particles
    );
    println!("║  ─────────────────────────────────────────────────────────────── ║");
    println!(
        "║  Total Textures:         {:>6}  (in {} files)                   ║",
        totals.textures, totals.files_with_textures
    );
    println!(
        "║  Total Drawables:        {:>6}  (in {} files)                   ║",
        totals.drawables, totals.files_with_drawables
    );
    println!(
        "║  Total Bounds:           {:>6}                                  ║",
        totals.bounds
    );
    if totals.cloth > 0 {
        println!("║  ─────────────────────────────────────────────────────────────── ║");
        println!(
            "║  Total Cloth:            {:>6}                                  ║",
            totals.cloth
        );
        println!(
            "║  Cloth Vertices:         {:>6}                                  ║",
            totals.cloth_vertices
        );
        println!(
            "║  Cloth Constraints:      {:>6}                                  ║",
            totals.cloth_edges
        );
    }
    if totals.clips > 0 {
        println!("║  ─────────────────────────────────────────────────────────────── ║");
        println!(
            "║  Total Clips:            {:>6}                                  ║",
            totals.clips
        );
        println!(
            "║  Total Animations:       {:>6}                                  ║",
            totals.animations
        );
    }
    println!("╚══════════════════════════════════════════════════════════════════╝");

    if !totals.texture_formats.is_empty() {
        println!("\n┌─ TEXTURE FORMAT DISTRIBUTION ─────────────────────────────────────┐");
        let mut formats: Vec<_> = totals.texture_formats.iter().collect();
        formats.sort_by(|a, b| b.1.cmp(a.1));
        for (format, count) in formats {
            let percentage = (*count as f64 / totals.textures as f64) * 100.0;
            println!(
                "│  {:20} {:>5} ({:>5.1}%)                          │",
                format, count, percentage
            );
        }
        println!("└───────────────────────────────────────────────────────────────────┘");
    }

    if !totals.texture_sizes.is_empty() {
        let mut size_counts: HashMap<(u32, u32), usize> = HashMap::new();
        for size in &totals.texture_sizes {
            *size_counts.entry(*size).or_insert(0) += 1;
        }
        let mut sizes: Vec<_> = size_counts.iter().collect();
        sizes.sort_by(|a, b| b.1.cmp(a.1));

        println!("\n┌─ TOP TEXTURE SIZES ───────────────────────────────────────────────┐");
        for (i, ((w, h), count)) in sizes.iter().take(10).enumerate() {
            println!(
                "│  {}. {:>4}x{:<4}  {:>5} textures                                  │",
                i + 1,
                w,
                h,
                count
            );
        }
        println!("└───────────────────────────────────────────────────────────────────┘");
    }

    if totals.drawables > 0 {
        println!("\n┌─ DRAWABLE GEOMETRY STATUS ────────────────────────────────────────┐");
        println!(
            "│  With geometry:    {:>5} ({:>5.1}%)                               │",
            totals.with_geometry,
            (totals.with_geometry as f64 / totals.drawables as f64) * 100.0
        );
        println!(
            "│  Without geometry: {:>5} ({:>5.1}%)                               │",
            totals.without_geometry,
            (totals.without_geometry as f64 / totals.drawables as f64) * 100.0
        );
        println!("└───────────────────────────────────────────────────────────────────┘");
    }

    if !totals.bound_types.is_empty() {
        println!("\n┌─ BOUND TYPE DISTRIBUTION ─────────────────────────────────────────┐");
        let mut types: Vec<_> = totals.bound_types.iter().collect();
        types.sort_by(|a, b| b.1.cmp(a.1));
        for (bt, count) in types {
            let percentage = (*count as f64 / totals.bounds as f64) * 100.0;
            println!(
                "│  {:20} {:>5} ({:>5.1}%)                          │",
                bt, count, percentage
            );
        }
        println!("└───────────────────────────────────────────────────────────────────┘");
    }

    println!();
    Ok(())
}

fn cmd_textures(path: &Path) -> Result<(), String> {
    let data = crate::read_input(path)?;

    println!("\n=== ALL TEXTURES IN {} ===\n", path.display());

    let mut all_textures: Vec<(String, u16, u16, String, usize)> = Vec::new();

    match resource_of(path) {
        Some(ResourceType::Ypt) => {
            let failed = |e: or_io::Error| format!("Failed to parse YPT: {}", e);
            let found = if or_io::gta5::formats::target_of_path(path, &data).is_gen9() {
                PtxFxList::<Gen9>::from_bytes(&data)
                    .map_err(failed)?
                    .texture_dict
                    .map(|dict| {
                        (dict.entries.iter().flatten())
                            .map(|t| {
                                (
                                    t.name.clone(),
                                    t.width,
                                    t.height,
                                    t.pixel_format(),
                                    t.pixels.len(),
                                )
                            })
                            .collect::<Vec<_>>()
                    })
            } else {
                PtxFxList::<Gen8>::from_bytes(&data)
                    .map_err(failed)?
                    .texture_dict
                    .map(|dict| {
                        (dict.entries.iter().flatten())
                            .map(|t| {
                                let bytes = t.backing_store.len();
                                (t.name.clone(), t.width, t.height, t.pixel_format(), bytes)
                            })
                            .collect::<Vec<_>>()
                    })
            };

            if let Some(textures) = found {
                for (name, width, height, format, bytes) in textures {
                    all_textures.push((name, width, height, format!("{:?}", format), bytes));
                }
            } else {
                println!("No texture dictionary found in YPT file.");
                return Ok(());
            }
        }
        Some(ResourceType::Ytd) => {
            let dict = Listing::from_bytes(&data)
                .map_err(|e| format!("Failed to parse textures: {}", e))?;

            for texture in dict.textures() {
                all_textures.push((
                    texture.name.to_string(),
                    texture.width,
                    texture.height,
                    format!("{:?}", texture.pixels.pixel_format()),
                    texture.pixels.payload().len(),
                ));
            }
        }
        _ => return Err(unsupported(&[ResourceType::Ypt, ResourceType::Ytd])),
    }

    if all_textures.is_empty() {
        println!("No textures found.");
        return Ok(());
    }

    all_textures.sort_by(|a, b| a.0.cmp(&b.0));

    println!(
        "{:<40} {:>6} {:>6} {:>12} {:>12}",
        "Texture Name", "Width", "Height", "Format", "Data Size"
    );
    println!("{:─<82}", "");

    for (name, w, h, format, data_size) in &all_textures {
        let display_name: String = name.chars().take(38).collect();
        println!(
            "{:<40} {:>6} {:>6} {:>12} {:>12}",
            display_name,
            w,
            h,
            format,
            if *data_size > 0 {
                format!("{} B", data_size)
            } else {
                "N/A".to_string()
            }
        );
    }

    println!("\nTotal: {} textures\n", all_textures.len());
    Ok(())
}

/// A drawable's name, whether it holds a model, which levels do (as H,M,L,V), and how many models.
fn drawable_info<T: DrawableTarget>(drawable: &RmcDrawable<T>) -> (String, bool, String, u32) {
    let levels = (["H", "M", "L", "V"].iter().zip(&drawable.lod_group.lods))
        .filter(|(_, lod)| !lod.models.is_empty())
        .map(|(abbr, _)| *abbr)
        .collect::<Vec<_>>()
        .join(",");
    let model_count: u32 = (drawable.lod_group.lods.iter())
        .map(|lod| lod.models.len() as u32)
        .sum();
    (
        drawable.name.clone(),
        has_models(drawable),
        if levels.is_empty() {
            "none".to_string()
        } else {
            levels
        },
        model_count,
    )
}

fn cmd_drawables(path: &Path) -> Result<(), String> {
    let data = crate::read_input(path)?;

    println!("\n=== ALL DRAWABLES IN {} ===\n", path.display());

    let listed = if or_io::gta5::formats::target_of_path(path, &data).is_gen9() {
        drawables_at::<Gen9>(path, &data)?
    } else {
        drawables_at::<Gen8>(path, &data)?
    };
    let Some(mut all_drawables) = listed else {
        println!("No drawable dictionary found in YPT file.");
        return Ok(());
    };

    if all_drawables.is_empty() {
        println!("No drawables found.");
        return Ok(());
    }

    all_drawables.sort_by(|a, b| a.0.cmp(&b.0));

    println!(
        "{:<45} {:>10} {:>8} {:>8}",
        "Drawable Name", "Geometry", "LODs", "Models"
    );
    println!("{:─<75}", "");

    for (name, has_geo, lods, model_count) in &all_drawables {
        let display_name: String = name.chars().take(43).collect();
        let geo_str = if *has_geo { "Yes" } else { "No" };
        println!(
            "{:<45} {:>10} {:>8} {:>8}",
            display_name, geo_str, lods, model_count
        );
    }

    println!("\nTotal: {} drawables\n", all_drawables.len());
    Ok(())
}

/// One row of `inspect drawables`: the name, whether it has geometry, its LODs and its model count.
type DrawableRow = (String, bool, String, u32);

/// What `inspect drawables` lists of a file at the target `T`; `None` for a `.ypt` with no models.
fn drawables_at<T: DrawableTarget>(
    path: &Path,
    data: &[u8],
) -> Result<Option<Vec<DrawableRow>>, String>
where
    GtaDrawable<T>: File,
    PgDictionary<GtaDrawable<T>>: File,
    GtaFragType<T>: File,
    PtxFxList<T>: File,
{
    let mut all_drawables = Vec::new();

    match resource_of(path) {
        Some(ResourceType::Ypt) => {
            let list = PtxFxList::<T>::from_bytes(data)
                .map_err(|e| format!("Failed to parse YPT: {}", e))?;

            let Some(dict) = list.model_dict.as_deref() else {
                return Ok(None);
            };
            // A model's name, where its drawable carries none, is the one a particle rule draws it by.
            let rule_names: HashMap<u32, &str> = (list.particle_rule_dict.iter())
                .flat_map(|d| d.entries.iter().flatten())
                .flat_map(|rule| rule.drawables.iter())
                .map(|d| (d.hash_name.get(), d.name.as_str()))
                .collect();
            for (hash, drawable) in dict.codes.iter().zip(&dict.entries) {
                let Some(drawable) = drawable else { continue };
                let mut info = drawable_info(drawable);
                if info.0.is_empty() {
                    info.0 = match rule_names.get(hash) {
                        Some(name) if !name.is_empty() => name.to_string(),
                        _ => format!("model #{:08X}", hash),
                    };
                }
                all_drawables.push(info);
            }
        }
        Some(ResourceType::Ydr) => {
            let d = GtaDrawable::<T>::from_bytes(data)
                .map_err(|e| format!("Failed to parse drawable: {}", e))?;
            all_drawables.push(drawable_info(&d));
        }
        Some(ResourceType::Ydd) => {
            let dict = PgDictionary::<GtaDrawable<T>>::from_bytes(data)
                .map_err(|e| format!("Failed to parse drawable dictionary: {}", e))?;
            for (hash, d) in entries_of(&dict) {
                let mut info = drawable_info(d);
                if info.0.is_empty() {
                    info.0 = format!("drawable #{hash:08X}");
                }
                all_drawables.push(info);
            }
        }
        Some(ResourceType::Yft) => {
            let frag = GtaFragType::<T>::from_bytes(data)
                .map_err(|e| format!("Failed to parse fragment: {}", e))?;
            for (i, d) in frag.drawables().into_iter().enumerate() {
                let mut info = drawable_info(d);
                if info.0.is_empty() {
                    info.0 = format!("frag drawable #{i}");
                }
                all_drawables.push(info);
            }
        }
        _ => {
            return Err(unsupported(&[
                ResourceType::Ypt,
                ResourceType::Ydr,
                ResourceType::Ydd,
                ResourceType::Yft,
            ]))
        }
    }

    Ok(Some(all_drawables))
}

/// A bound's type, extent and polygon counts, and a composite's children, indented.
fn print_owned_bound(bound: &PhBoundAny, indent: usize) {
    let pad = "  ".repeat(indent);
    if let PhBoundAny::PhBoundComposite(c) = bound {
        print_owned_composite(c, indent);
        return;
    }
    print_owned_header(bound.header(), &pad);
    let geometry = match bound {
        PhBoundAny::PhBoundGeometry(g) => Some(g),
        PhBoundAny::PhBoundBVH(b) => Some(&b.base),
        _ => None,
    };
    if let Some(g) = geometry {
        println!("{}Vertices: {}", pad, g.compressed_vertices.len());
        println!("{}Polygons: {}", pad, g.polygons.len());
    }
}

fn print_owned_header(header: &PhBound, pad: &str) {
    println!("{}Type: {:?}", pad, header.r#type);
    println!("{}Radius: {:.4}", pad, header.radius_around_centroid);
    let min = header.bounding_box_min();
    let max = &header.bounding_box_max_xyz_margin_w;
    println!(
        "{}BBox min: ({:.4}, {:.4}, {:.4})",
        pad, min[0], min[1], min[2]
    );
    println!(
        "{}BBox max: ({:.4}, {:.4}, {:.4})",
        pad, max.x, max.y, max.z
    );
}

fn print_owned_composite(composite: &PhBoundComposite, indent: usize) {
    let pad = "  ".repeat(indent);
    print_owned_header(&composite.base, &pad);
    println!("{}Children: {}", pad, composite.bounds.len());
    for (i, slot) in composite.bounds.iter().enumerate() {
        match slot {
            Some(child) => {
                println!("{}  [{}]", pad, i);
                print_owned_bound(child, indent + 2);
            }
            None => println!("{}  [{}] (empty slot)", pad, i),
        }
    }
}

fn cmd_bounds(path: &Path) -> Result<(), String> {
    let data = crate::read_input(path)?;

    println!("\n=== BOUNDS IN {} ===\n", path.display());

    if or_io::gta5::formats::target_of_path(path, &data).is_gen9() {
        print_bounds_at::<Gen9>(path, &data)?;
    } else {
        print_bounds_at::<Gen8>(path, &data)?;
    }

    println!();
    Ok(())
}

/// What `inspect bounds` prints of a file at the target `T`.
fn print_bounds_at<T: DrawableTarget>(path: &Path, data: &[u8]) -> Result<(), String>
where
    GtaDrawable<T>: File,
    PgDictionary<GtaDrawable<T>>: File,
    GtaFragType<T>: File,
{
    match resource_of(path) {
        Some(ResourceType::Ybn) => {
            let bound =
                PhBoundAny::from_bytes(data).map_err(|e| format!("Failed to parse YBN: {}", e))?;
            print_owned_bound(&bound, 0);
        }
        Some(ResourceType::Ydr) => {
            let drawable = GtaDrawable::<T>::from_bytes(data)
                .map_err(|e| format!("Failed to parse drawable: {}", e))?;
            if let Some(bound) = drawable.bound.as_deref() {
                print_owned_bound(bound, 0);
            } else {
                println!("No collision bound in this drawable.");
            }
        }
        Some(ResourceType::Ydd) => {
            let dict = PgDictionary::<GtaDrawable<T>>::from_bytes(data)
                .map_err(|e| format!("Failed to parse drawable dictionary: {}", e))?;
            let mut found = 0usize;
            for (hash, drawable) in entries_of(&dict) {
                let Some(bound) = drawable.bound.as_deref() else {
                    continue;
                };
                found += 1;
                let label = if drawable.name.is_empty() {
                    format!("#{hash:08X}")
                } else {
                    drawable.name.clone()
                };
                println!("[{label}]");
                print_owned_bound(bound, 1);
            }
            if found == 0 {
                println!(
                    "No collision bounds across {} drawable(s) in this dictionary.",
                    entries_of(&dict).count()
                );
            }
        }
        Some(ResourceType::Yld) => {
            let dict = PgDictionary::<CharacterCloth>::from_bytes(data)
                .map_err(|e| format!("Failed to parse YLD: {}", e))?;
            let mut found = 0usize;
            for (hash, cloth) in dict.codes.iter().zip(dict.entries.iter()) {
                let Some(cloth) = cloth else { continue };
                let name = cloth
                    .cloth_controller
                    .as_ref()
                    .and_then(|c| std::str::from_utf8(c.base.name()).ok())
                    .unwrap_or("");
                let label = if name.is_empty() {
                    format!("#{hash:08X}")
                } else {
                    name.to_string()
                };
                if let Some(ref bound) = cloth.bound_composite {
                    found += 1;
                    println!("[{label}] m_BoundComposite");
                    print_owned_composite(bound, 1);
                }
                if let Some(ref controller) = cloth.cloth_controller {
                    for (lod, verlet) in controller.base.cloth().into_iter().enumerate() {
                        let Some(verlet) = verlet else { continue };
                        if let Some(ref bound) = verlet.custom_bound {
                            found += 1;
                            println!("[{label}] LOD {lod} m_CustomBound");
                            print_owned_bound(bound, 1);
                        }
                        if let Some(ref bound) = verlet.virtual_bound {
                            found += 1;
                            println!("[{label}] LOD {lod} m_VirtualBound");
                            print_owned_bound(bound, 1);
                        }
                    }
                }
            }
            if found == 0 {
                println!(
                    "No collision bounds across {} cloth entry/entries in this dictionary.",
                    dict.entries.len()
                );
            }
        }
        Some(ResourceType::Yft) => {
            let frag = GtaFragType::<T>::from_bytes(data)
                .map_err(|e| format!("Failed to parse YFT: {}", e))?;
            let mut found = 0usize;
            for (i, drawable) in frag.drawables().into_iter().enumerate() {
                let Some(bound) = drawable.bound.as_deref() else {
                    continue;
                };
                found += 1;
                let label = if drawable.name.is_empty() {
                    format!("drawable #{i}")
                } else {
                    drawable.name.clone()
                };
                println!("[{label}]");
                print_owned_bound(bound, 1);
            }
            if let Some(group) = frag.physics_lod_group.as_deref() {
                let slots = [&group.high_lod, &group.medium_lod, &group.low_lod];
                for (lod_i, lod) in slots.into_iter().enumerate() {
                    let Some(lod) = lod.as_deref() else { continue };
                    if let Some(bound) = lod.composite_bounds.as_deref() {
                        found += 1;
                        println!("[physics LOD {lod_i}] m_CompositeBounds");
                        print_owned_bound(bound, 1);
                    }
                }
            }
            if found == 0 {
                println!("No collision bounds in this fragment.");
            }
        }
        _ => {
            return Err(unsupported(&[
                ResourceType::Ybn,
                ResourceType::Ydr,
                ResourceType::Ydd,
                ResourceType::Yft,
                ResourceType::Yld,
            ]))
        }
    }
    Ok(())
}

/// The skeleton a `.yft`, `.ydr` or `.ydd` carries, read at the target its RSC7 version names.
fn read_skeleton(path: &Path, data: &[u8]) -> Result<Option<Box<CrSkeletonData>>, String> {
    let ext = (path.extension().and_then(|e| e.to_str()))
        .unwrap_or_default()
        .to_ascii_lowercase();
    let resource = ResourceType::from_extension(&ext)
        .filter(|r| matches!(r, ResourceType::Yft | ResourceType::Ydr | ResourceType::Ydd))
        .ok_or_else(|| {
            format!("Cannot read a skeleton from a .{ext} — use a .yft, .ydr or .ydd")
        })?;
    if or_io::gta5::formats::target_of_path(path, data).is_gen9() {
        skeleton_at::<Gen9>(resource, data)
    } else {
        skeleton_at::<Gen8>(resource, data)
    }
}

fn skeleton_at<T: DrawableTarget>(
    resource: ResourceType,
    data: &[u8],
) -> Result<Option<Box<CrSkeletonData>>, String>
where
    GtaDrawable<T>: File,
    PgDictionary<GtaDrawable<T>>: File,
    GtaFragType<T>: File,
{
    Ok(match resource {
        ResourceType::Yft => GtaFragType::<T>::from_bytes(data)
            .map_err(|e| format!("Failed to parse YFT: {e}"))?
            .base
            .common_drawable
            .and_then(|d| d.base.skeleton),
        ResourceType::Ydr => {
            GtaDrawable::<T>::from_bytes(data)
                .map_err(|e| format!("Failed to parse YDR: {e}"))?
                .base
                .skeleton
        }
        _ => PgDictionary::<GtaDrawable<T>>::from_bytes(data)
            .map_err(|e| format!("Failed to parse YDD: {e}"))?
            .entries
            .into_iter()
            .flatten()
            .find_map(|entry| entry.base.skeleton),
    })
}

fn cmd_skeleton(path: &Path) -> Result<(), String> {
    let data = crate::read_input(path)?;

    println!("\n=== SKELETON IN {} ===\n", path.display());

    if !matches!(
        resource_of(path),
        Some(ResourceType::Yft | ResourceType::Ydr)
    ) {
        return Err(unsupported(&[ResourceType::Yft, ResourceType::Ydr]));
    }
    let skeleton = read_skeleton(path, &data)?;

    let Some(skel) = skeleton else {
        println!("No skeleton in this file.");
        return Ok(());
    };

    println!("Bones: {}", skel.bones.len());
    println!("Bone-tag slots: {}", skel.bone_tag_slot_count);
    println!();
    println!(
        "{:<5} {:<32} {:>7} {:>7} {:>10}",
        "Idx", "Name", "Parent", "BoneId", "Dofs"
    );
    println!("{:─<70}", "");
    for bone in &skel.bones {
        println!(
            "{:<5} {:<32} {:>7} {:>7} {:>10}",
            bone.index,
            truncate_name(&bone.name, 32),
            bone.parent_index,
            bone.bone_id,
            format!("{:#06X}", bone.dofs),
        );
    }
    println!();
    Ok(())
}

fn cmd_anim(args: &[String]) -> Result<(), String> {
    let clip_path = Path::new(&args[0]);
    let skeleton_path = Path::new(&args[1]);

    let mut clip_name: Option<String> = None;
    let mut at: Option<f32> = None;
    let mut limit = 24usize;
    let mut index = 2;
    while index < args.len() {
        match args[index].as_str() {
            "--clip" => {
                clip_name = args.get(index + 1).cloned();
                index += 2;
            }
            "--at" => {
                at = args
                    .get(index + 1)
                    .and_then(|v| v.parse::<f32>().ok())
                    .or_else(|| {
                        eprintln!("Warning: --at needs a number in seconds; ignoring");
                        None
                    });
                index += 2;
            }
            "--limit" => {
                limit = args
                    .get(index + 1)
                    .and_then(|v| v.parse::<usize>().ok())
                    .unwrap_or(limit);
                index += 2;
            }
            other => {
                return Err(format!("Unknown option {other}"));
            }
        }
    }

    if resource_of(clip_path) != Some(ResourceType::Ycd) {
        return Err("First argument must be a .ycd file".to_string());
    }
    let clip_data = fs::read(clip_path).map_err(|e| format!("Failed to read clip: {e}"))?;
    let dict = <or_io::gta5::CrClipDictionary as or_io::gta5::File>::from_bytes(&clip_data)
        .map_err(|e| format!("Failed to parse YCD: {e}"))?;

    let skeleton_data = load_skeleton_for_anim(skeleton_path)?;
    let skeleton = or_anim::Skeleton::build(&skeleton_data);

    println!("\n=== ANIMATION BINDING ===\n");
    println!("Clip file:      {}", clip_path.display());
    println!("Skeleton file:  {}", skeleton_path.display());
    println!(
        "Skeleton:       {} bones, signature {:#010X}{}",
        skeleton.bone_count(),
        skeleton.signature,
        if skeleton.file_order_was_topological() {
            ""
        } else {
            " (bones were NOT stored parent-before-child)"
        }
    );
    if let Some(deviation) = skeleton.inverse_bind_deviation() {
        println!("FK deviation:   {deviation:.9} vs m_InverseTransforms");
    }
    println!();

    let clip_label = |clip: &or_io::gta5::CrClipAny| or_anim::clip::header(clip).name.data.clone();
    let clip_count = or_anim::clip::clips(&dict).count();
    let selected: Vec<(u32, &or_io::gta5::CrClipAny)> = match clip_name.as_deref() {
        Some(name) => {
            let found = or_anim::clip::clips(&dict)
                .find(|(_, clip)| clip_label(clip).eq_ignore_ascii_case(name));
            match found {
                Some(pair) => vec![pair],
                None => return Err(format!("No clip named '{name}' in this dictionary")),
            }
        }
        None => or_anim::clip::clips(&dict).take(limit).collect(),
    };

    for (key, clip) in &selected {
        let player = or_anim::ClipPlayer::bind(&skeleton, &dict, clip);
        let report = player.report();
        let name = match clip_label(clip) {
            label if label.is_empty() => format!("(unnamed 0x{key:08X})"),
            label => label,
        };
        println!("{name}");
        println!("  {}", report.summary());
        println!(
            "  coverage {:.0}%{}",
            report.match_ratio() * 100.0,
            if report.looks_compatible() {
                ""
            } else {
                "  <-- probably the wrong skeleton"
            }
        );
        if !report.unresolved_tags.is_empty() {
            let shown: Vec<String> = report
                .unresolved_tags
                .iter()
                .take(12)
                .map(|tag| format!("{tag:#06X}"))
                .collect();
            println!(
                "  unresolved: {}{}",
                shown.join(" "),
                if report.unresolved_tags.len() > shown.len() {
                    format!(" … +{}", report.unresolved_tags.len() - shown.len())
                } else {
                    String::new()
                }
            );
        }

        if let (Some(time), true) = (at, clip_name.is_some()) {
            dump_pose(&mut player.clone(), &skeleton, time, limit);
        }
        println!();
    }

    if clip_name.is_none() && clip_count > selected.len() {
        println!(
            "({} more clips; use --clip <name> or --limit <n>)",
            clip_count - selected.len()
        );
    }
    Ok(())
}

fn dump_pose(
    player: &mut or_anim::ClipPlayer,
    skeleton: &or_anim::Skeleton,
    time: f32,
    limit: usize,
) {
    let pose = player.evaluate(skeleton, time);
    let world = pose.world_matrices(skeleton);

    let mut rows: Vec<(f32, u16)> = world
        .iter()
        .enumerate()
        .map(|(index, matrix)| {
            let moved =
                (matrix.w_axis.truncate() - skeleton.bind_world[index].w_axis.truncate()).length();
            (moved, index as u16)
        })
        .collect();
    rows.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));

    println!("  pose at t = {time:.3}s (most-displaced bones first)");
    println!(
        "    {:<28} {:>9} {:>9} {:>9} {:>9}",
        "bone", "x", "y", "z", "moved"
    );
    for (moved, bone) in rows.iter().take(limit) {
        let matrix = world[*bone as usize];
        let position = matrix.w_axis.truncate();
        println!(
            "    {:<28} {:>9.4} {:>9.4} {:>9.4} {:>9.4}",
            truncate_name(
                skeleton.bone(*bone).map(|b| b.name.as_str()).unwrap_or("?"),
                28
            ),
            position.x,
            position.y,
            position.z,
            moved
        );
    }
    if !player.last_errors().is_empty() {
        for error in player.last_errors() {
            println!("    decode problem: {error}");
        }
    }
}

fn load_skeleton_for_anim(path: &Path) -> Result<CrSkeletonData, String> {
    let data = fs::read(path).map_err(|e| format!("Failed to read skeleton: {e}"))?;

    read_skeleton(path, &data)?
        .filter(|s| !s.bones.is_empty())
        .map(|s| *s)
        .ok_or_else(|| format!("{} carries no skeleton", path.display()))
}

/// Each clip's reference count, by key, as the file states it.
///
/// ⚠ Read from the file: an owned clip keeps its reference count hidden, and a save derives it.
fn clip_ref_counts(data: &[u8]) -> Result<HashMap<u32, u32>, String> {
    let (pages, virtual_size) = crate::pages(data)?;
    let image = or_io::desc::Image::new(pages.bytes(), virtual_size);
    let e = |e: or_io::decl::Error| e.to_string();
    let dict = View::<Raw<CrClipDictionary>>::at_offset(image, 0).map_err(e)?;
    let mut out = HashMap::new();
    for (_, entry) in or_io::gta5::clip_dict::entries(&dict.clips()).map_err(e)? {
        if let Some(clip) = entry.data().map_err(e)? {
            out.insert(entry.key, clip.ref_count);
        }
    }
    Ok(out)
}

fn cmd_clips(path: &Path) -> Result<(), String> {
    if resource_of(path) != Some(ResourceType::Ycd) {
        return Err(unsupported(&[ResourceType::Ycd]));
    }

    let data = crate::read_input(path)?;
    let dict =
        CrClipDictionary::from_bytes(&data).map_err(|e| format!("Failed to parse YCD: {}", e))?;
    let ref_counts = clip_ref_counts(&data).map_err(|e| format!("Failed to parse YCD: {}", e))?;
    let clips: Vec<_> = or_anim::clip::clips(&dict).collect();

    println!("\n=== CLIPS IN {} ===\n", path.display());
    println!("Clips:          {}", clips.len());
    println!("Animations:     {}", animation_count(&dict));
    println!("Hash buckets:   {}", dict.clips.hash.len());
    println!("Base-name keys: {}", dict.base_name_keys.get());
    println!("Owns anim dict: {}", dict.anim_dictionary_owner.get());

    let mut encoding_counts: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut track_counts: BTreeMap<u8, usize> = BTreeMap::new();
    let mut compact = 0usize;
    let mut undecodable: Vec<String> = Vec::new();

    for (key, clip) in clips {
        let header = or_anim::clip::header(clip);
        let name = &header.name.data;
        println!();
        println!("[{:#010X}] {}", key, name);
        println!(
            "  type: {}, duration: {:.3}s, looped: {}, ref_count: {}",
            header.r#type.raw(),
            or_anim::clip::duration(clip),
            or_anim::clip::is_looped(clip),
            ref_counts.get(&key).copied().unwrap_or(0)
        );
        if let Some(tags) = &header.tags {
            println!(
                "  tags: {} (block tags: {})",
                tags.tags.len(),
                tags.has_block_tags.get()
            );
            for tag in tags.tags.iter().flatten().take(6) {
                println!(
                    "    {:#010X} phase {:.3}..{:.3}, {} attributes",
                    tag.base.name.key,
                    tag.start,
                    tag.end,
                    tag.base.attributes.len()
                );
            }
        }
        if let Some(properties) = &header.properties {
            println!("  properties: {}", properties.properties.entries().count());
        }

        let Some(animation) = or_anim::clip::primary(&dict, clip) else {
            println!("  animation: (none)");
            continue;
        };

        println!(
            "  animation: {} frames, {:.3}s, {} per chunk, {} blocks, {} DOFs",
            animation.num_frames,
            animation.duration,
            animation.frames_per_chunk,
            animation.blocks.len(),
            animation.dofs.len()
        );
        if !animation.name.is_empty() {
            println!("  animation name: {}", animation.name);
        }
        if or_anim::clip::is_compact(animation) {
            compact += 1;
            println!("  NOTE: compact blocks - cannot be decoded or sampled");
            continue;
        }

        for dof in &animation.dofs {
            *track_counts.entry(dof.track).or_insert(0) += 1;
        }

        for (index, block) in animation.blocks.iter().enumerate() {
            let Some(block) = block else { continue };
            match ChannelWalk::new(&**block) {
                Ok(walk) => match walk.channels() {
                    Ok(channels) => {
                        for channel in channels {
                            *encoding_counts
                                .entry(channel.format.engine_name())
                                .or_insert(0) += 1;
                        }
                    }
                    Err(e) => undecodable.push(format!("{} block {index}: {e}", name)),
                },
                Err(e) => undecodable.push(format!("{} block {index}: {e}", name)),
            }
        }
    }

    if !track_counts.is_empty() {
        println!();
        println!("Track distribution:");
        for (track_id, count) in &track_counts {
            println!(
                "  {:>3} {:<20} {:>6}",
                track_id,
                or_anim::clip::track_name(*track_id),
                count
            );
        }
    }

    if !encoding_counts.is_empty() {
        println!();
        println!("Channel encodings (crBlockStream::eFormatType):");
        for (name, count) in &encoding_counts {
            println!("  {:<16} {:>6}", name, count);
        }
    }

    if compact > 0 {
        println!();
        println!("{compact} clip(s) use compact (compressed) blocks. They read and write verbatim");
        println!("but need crAnimCache expansion to decode, which is not implemented.");
    }

    if !undecodable.is_empty() {
        println!();
        println!("Blocks that failed to decode:");
        for message in undecodable.iter().take(20) {
            println!("  - {message}");
        }
    }

    println!();
    Ok(())
}

/// A simulated level's vertex and edge counts and its collision capacity, as the file states them.
#[derive(Clone, Copy)]
struct StatedLevel {
    vertices: i32,
    edges: i32,
    collision_capacity: usize,
}

/// Each cloth's four levels, as the file states them, in dictionary order.
///
/// ⚠ Read from the file: an owned level writes its counts from its runs and
/// keeps its collision capacity hidden.
fn stated_levels(data: &[u8]) -> Result<Vec<[Option<StatedLevel>; 4]>, String> {
    let (pages, virtual_size) = crate::pages(data)?;
    let image = or_io::desc::Image::new(pages.bytes(), virtual_size);
    let e = |e: or_io::decl::Error| e.to_string();
    let dict = View::<Raw<PgDictionary<CharacterCloth>>>::at_offset(image, 0).map_err(e)?;
    let entries = dict.entries().map_err(e)?;
    let mut out = Vec::new();
    for i in 0..entries.len() {
        let Some(cloth) = entries.follow(i).map_err(e)? else {
            continue;
        };
        let mut levels = [None; 4];
        if let Some(controller) = cloth.cloth_controller().map_err(e)? {
            let base = controller.base();
            let slots = [
                base.cloth_0().map_err(e)?,
                base.cloth_1().map_err(e)?,
                base.cloth_2().map_err(e)?,
                base.cloth_3().map_err(e)?,
            ];
            for (slot, level) in levels.iter_mut().zip(slots) {
                *slot = level.map(|l| StatedLevel {
                    vertices: { l.num_vertices },
                    edges: { l.num_edges },
                    collision_capacity: { l.collision_inst }.capacity(),
                });
            }
        }
        out.push(levels);
    }
    Ok(out)
}

fn cmd_cloth(path: &Path) -> Result<(), String> {
    if resource_of(path) != Some(ResourceType::Yld) {
        return Err(unsupported(&[ResourceType::Yld]));
    }

    let data = crate::read_input(path)?;
    let dict = PgDictionary::<CharacterCloth>::from_bytes(&data)
        .map_err(|e| format!("Failed to parse YLD: {}", e))?;
    let stated = stated_levels(&data).map_err(|e| format!("Failed to parse YLD: {}", e))?;

    println!("\n=== CLOTH IN {} ===\n", path.display());
    println!("Entries: {}", dict.entries.len());
    if dict.codes.len() > 1 {
        println!(
            "Hash table ascending: {}",
            dict.codes.windows(2).all(|w| w[0] <= w[1])
        );
    }

    let set_bits =
        |set: &or_io::gta5::AtBitSet| -> u32 { set.bits.iter().map(|w| w.count_ones()).sum() };
    let name = |c: &or_io::gta5::CharacterClothController| {
        std::str::from_utf8(c.base.name()).unwrap_or("").to_string()
    };
    let entries = (dict.codes.iter().zip(&dict.entries))
        .filter_map(|(hash, cloth)| Some((hash, cloth.as_deref()?)));
    for ((hash, cloth), stated) in entries.zip(stated) {
        let controller = cloth.cloth_controller.as_deref();
        println!();
        println!(
            "[{:#010X}] {}",
            hash,
            controller.map(name).unwrap_or_default()
        );
        println!("  is_active:       {}", cloth.is_active.get());
        println!("  negate_force:    {}", cloth.negate_force.get());
        println!("  bone IDs:        {:?}", cloth.bone_id);
        println!("  bone indices:    {} entries", cloth.bone_index.len());
        println!("  poses:           {}", cloth.poses.len());
        match &cloth.bound_composite {
            Some(b) => println!("  bound composite: {:?}", b.base.r#type),
            None => println!("  bound composite: (none)"),
        }

        let Some(controller) = controller else {
            println!("  controller:      (none)");
            continue;
        };

        println!("  controller:");
        println!("    name:                  {}", name(controller));
        println!("    flags:                 {:#X}", controller.base.flags);
        println!(
            "    normal/uv offset:      {} / {}",
            controller.base.normal_offset, controller.base.uv_offset
        );
        println!("    lod:                   {}", controller.base.lod);
        println!(
            "    winding flipped:       {}",
            controller.base.indices_winding_order.get()
        );
        println!(
            "    pinning radius scale:  {}",
            controller.pinning_radius_scale
        );
        println!(
            "    pin radius threshold:  {}",
            controller.pin_radius_set_threshold
        );
        println!("    wind scale:            {}", controller.wind_scale);
        println!("    force pin:             {}", controller.force_pin);
        println!(
            "    package index:         {} (new: {})",
            controller.package_index, controller.new_package_index
        );
        println!(
            "    tri indices:           {}",
            controller.tri_indices.len()
        );
        println!(
            "    original positions:    {}",
            controller.original_pos.len()
        );
        println!("    bone index map:        {:?}", controller.bone_index_map);
        println!("    bone ID map:           {:?}", controller.bone_id_map);
        println!(
            "    bindings:              {}",
            controller.binding_info.len()
        );

        match controller.base.bridge.as_deref() {
            Some(bridge) => {
                println!("    bridge:");
                println!("      mesh verts per LOD:  {:?}", bridge.mesh_verts);
                let lods = 0..or_io::gta5::cloth_dict::LOD_COUNT;
                for lod in lods.clone() {
                    let len = bridge.pin_radius(lod).map_or(0, Vec::len);
                    if len > 0 {
                        println!("      pin radius[{lod}]:      {len} values");
                    }
                }
                for lod in lods.clone() {
                    let len = bridge.vertex_weight(lod).map_or(0, Vec::len);
                    if len > 0 {
                        println!("      vertex weight[{lod}]:   {len} values");
                    }
                }
                for lod in lods {
                    let len = bridge.inflation_scale(lod).map_or(0, Vec::len);
                    if len > 0 {
                        println!("      inflation scale[{lod}]: {len} values");
                    }
                }
                let display_maps = [
                    &bridge.cloth_display_map_0,
                    &bridge.cloth_display_map_1,
                    &bridge.cloth_display_map_2,
                    &bridge.cloth_display_map_3,
                ];
                for (lod, map) in display_maps.iter().enumerate() {
                    if !map.is_empty() {
                        println!("      display map[{lod}]:     {} values", map.len());
                    }
                }
                println!(
                    "      pinnable list:       {} bits, {} set",
                    bridge.pinnable_list.bit_size,
                    set_bits(&bridge.pinnable_list)
                );
            }
            None => println!("    bridge:                (none)"),
        }

        match controller.base.morph_controller.as_deref() {
            Some(morph) => println!(
                "    morph controller:      {} of 4 LOD maps (layout unverified)",
                [
                    &morph.map_data_0,
                    &morph.map_data_1,
                    &morph.map_data_2,
                    &morph.map_data_3,
                ]
                .iter()
                .filter(|m| m.is_some())
                .count()
            ),
            None => println!("    morph controller:      (none)"),
        }

        let levels = controller.base.cloth().into_iter().zip(stated);
        for (lod, (verlet, stated)) in levels.enumerate() {
            let (Some(verlet), Some(stated)) = (verlet, stated) else {
                println!("    m_Cloth[{lod}]:            (null)");
                continue;
            };
            println!("    m_Cloth[{lod}]:");
            println!("      vertices:            {}", stated.vertices);
            println!("      pinned vertices:     {}", verlet.num_pinned_verts);
            println!("      constraints:         {}", stated.edges);
            println!(
                "      custom constraints:  {}",
                verlet.custom_edge_data.len()
            );
            println!("      iterations:          {}", verlet.iterations);
            println!("      flags:               {:#X}", verlet.flags);
            println!("      cloth weight:        {}", verlet.cloth_weight);
            println!(
                "      locked edges:        {} front, {} back",
                verlet.num_locked_edges_front, verlet.num_locked_edges_back
            );
            println!(
                "      switch distances:    up {} / down {}",
                verlet.cloth_data.switch_distance_up, verlet.cloth_data.switch_distance_down
            );
            println!(
                "      positions/normals:   {} / {}",
                verlet.cloth_data.vertex_positions.len(),
                verlet.cloth_data.vertex_initial_normals.len()
            );
            println!(
                "      pinned/prev arrays:  {} / {}",
                verlet.cloth_data.vertex_pinned_positions.len(),
                verlet.cloth_data.vertex_prev_positions.len()
            );
            println!(
                "      dynamic pin list:    {} bits, {} set",
                verlet.dynamic_pin_list.bit_size,
                set_bits(&verlet.dynamic_pin_list)
            );
            println!(
                "      collision inst:      {} of {} capacity",
                verlet.collision_inst.len(),
                stated.collision_capacity
            );
            println!(
                "      custom/virtual bound: {} / {}",
                verlet.custom_bound.is_some(),
                verlet.virtual_bound.is_some()
            );
        }
    }

    println!();
    Ok(())
}

fn cmd_pointers(path: &Path) -> Result<(), String> {
    let data = crate::read_input(path)?;
    let filename = path.file_name().unwrap().to_string_lossy();

    println!("\n=== RAW POINTER DIAGNOSTIC: {} ===\n", filename);

    let seal = Rsc7::peek(&data).map_err(|e| format!("Failed to parse RSC7 header: {}", e))?;

    println!("┌─ {} ({} bytes compressed)", filename, data.len());
    for (label, value) in seal.describe() {
        println!("│  {label}: {value}");
    }

    let target = or_io::gta5::formats::target_of_path(path, &data);
    match (resource_of(path), target) {
        (Some(ResourceType::Ypt), Generation::Gen9) => cmd_pointers_ypt::<Gen9>(&data)?,
        (Some(ResourceType::Ypt), _) => cmd_pointers_ypt::<Gen8>(&data)?,
        (Some(ResourceType::Ytd), _) => cmd_pointers_ytd(path, &data)?,
        (Some(ResourceType::Ydr), Generation::Gen9) => cmd_pointers_ydr::<Gen9>(&data)?,
        (Some(ResourceType::Ydr), _) => cmd_pointers_ydr::<Gen8>(&data)?,
        (Some(ResourceType::Ydd), Generation::Gen9) => cmd_pointers_ydd::<Gen9>(path, &data)?,
        (Some(ResourceType::Ydd), _) => cmd_pointers_ydd::<Gen8>(path, &data)?,
        (Some(ResourceType::Yft), Generation::Gen9) => cmd_pointers_yft::<Gen9>(path, &data)?,
        (Some(ResourceType::Yft), _) => cmd_pointers_yft::<Gen8>(path, &data)?,
        (Some(ResourceType::Ybn), _) => cmd_pointers_ybn(&data)?,
        (Some(ResourceType::Yld), _) => cmd_pointers_yld(path, &data)?,
        _ => {
            return Err(unsupported(&[
                ResourceType::Ypt,
                ResourceType::Ytd,
                ResourceType::Ydr,
                ResourceType::Ydd,
                ResourceType::Yft,
                ResourceType::Ybn,
                ResourceType::Yld,
            ]))
        }
    }

    println!("└────────────────────────────────────────\n");
    Ok(())
}

fn cmd_pointers_ypt<T: DrawableTarget>(data: &[u8]) -> Result<(), String>
where
    PtxFxList<T>: File,
    T::Texture: TextureSource,
{
    let list = PtxFxList::<T>::from_bytes(data).map_err(|e| format!("Failed to parse: {}", e))?;
    let effects: Vec<_> = (list.effect_rule_dict.iter())
        .flat_map(|d| d.entries.iter().flatten())
        .collect();

    println!("│  Effects parsed: {}", effects.len());

    let mut total_emitters = 0;
    let mut total_particles = 0;
    for effect in &effects {
        for em in effect.timeline.events.iter().flatten() {
            total_emitters += 1;
            if !em.particle_rule_name.is_empty() {
                total_particles += 1;
            }
        }
    }
    println!("│  Emitters in effects: {}", total_emitters);
    println!("│  Particles in effects: {}", total_particles);

    if let Some(tex_dict) = list.texture_dict.as_deref() {
        println!("│  Texture dictionary: {} textures", tex_dict.entries.len());
        let textures = tex_dict.codes.iter().zip(&tex_dict.entries);
        for (hash, tex) in textures
            .filter_map(|(h, t)| Some((h, t.as_deref()?)))
            .take(5)
        {
            let (width, height) = tex.stored_size();
            println!(
                "│    - {} ({:#X}): {}x{} {:?}",
                T::texture_name(tex),
                hash,
                width,
                height,
                tex.pixel_format()
            );
        }
        if tex_dict.entries.len() > 5 {
            println!("│    ... and {} more", tex_dict.entries.len() - 5);
        }
    } else {
        println!("│  Texture dictionary: None");
    }

    if let Some(draw_dict) = list.model_dict.as_deref() {
        let rule_names: HashMap<u32, &str> = (list.particle_rule_dict.iter())
            .flat_map(|d| d.entries.iter().flatten())
            .flat_map(|rule| rule.drawables.iter())
            .map(|d| (d.hash_name.get(), d.name.as_str()))
            .collect();
        println!(
            "│  Drawable dictionary: {} drawables",
            draw_dict.entries.len()
        );
        let drawables = draw_dict.codes.iter().zip(&draw_dict.entries);
        for (hash, draw) in drawables
            .filter_map(|(h, d)| Some((h, d.as_deref()?)))
            .take(5)
        {
            println!(
                "│    - {} ({:#X}): has_geometry={}",
                rule_names.get(hash).copied().unwrap_or(""),
                hash,
                has_models(draw)
            );
        }
        if draw_dict.entries.len() > 5 {
            println!("│    ... and {} more", draw_dict.entries.len() - 5);
        }
    } else {
        println!("│  Drawable dictionary: None");
    }

    println!("│  ");
    println!("│  Sample effect rules:");
    for (i, effect) in effects.iter().take(3).enumerate() {
        let emitters: Vec<_> = effect.timeline.events.iter().flatten().collect();
        println!(
            "│    {}. \"{}\" - {} emitters",
            i + 1,
            effect.name,
            emitters.len()
        );
        for (j, em) in emitters.iter().take(2).enumerate() {
            let particle_info = if !em.particle_rule_name.is_empty() {
                format!("particle: \"{}\"", em.particle_rule_name)
            } else {
                "no particle".to_string()
            };
            println!(
                "│       Emitter {}: \"{}\" - {}",
                j + 1,
                em.emitter_rule_name,
                particle_info
            );
        }
    }

    Ok(())
}

fn cmd_pointers_ytd(path: &Path, data: &[u8]) -> Result<(), String> {
    let (pages, _) = crate::pages(data)?;
    println!("│  Decompressed: {} bytes", pages.bytes().len());

    let (_, tree) = declared_tree(path, data)?;
    let root = root_record(&tree)?;
    println!("│  Dictionary header:");
    for name in ["codes", "entries"] {
        let at = root
            .plan()
            .field(name)
            .and_then(|f| root.child_at(f.offset));
        println!(
            "│    {name}: {}",
            at.map_or_else(|| "null".to_string(), shown)
        );
    }

    let dict = Listing::from_bytes(data).map_err(|e| format!("Failed to parse textures: {}", e))?;
    let codes = match &dict {
        Listing::Legacy(d) => &d.codes,
        Listing::Enhanced(d) => &d.codes,
    };
    let textures = dict.textures();

    println!("│  ");
    println!("│  Parsed textures:");
    for (hash, tex) in codes.iter().zip(&textures).take(5) {
        println!(
            "│    - {} ({:#X}): {}x{} {:?}, {} bytes",
            tex.name,
            hash,
            tex.width,
            tex.height,
            tex.pixels.pixel_format(),
            tex.pixels.payload().len()
        );
    }
    if textures.len() > 5 {
        println!("│    ... and {} more", textures.len() - 5);
    }

    Ok(())
}

fn cmd_pointers_ydr<T: DrawableTarget>(data: &[u8]) -> Result<(), String>
where
    GtaDrawable<T>: File,
{
    let drawable =
        GtaDrawable::<T>::from_bytes(data).map_err(|e| format!("Failed to parse: {}", e))?;

    println!("│  Name: \"{}\"", drawable.name);
    println!("│  Geometry: {}", has_models(&drawable));
    println!("│  Shader group: {}", drawable.shader_group.is_some());
    println!("│  Skeleton: {}", drawable.skeleton.is_some());
    println!("│  Active LODs: {}", active_lods(&drawable));
    println!(
        "│  Bounds radius: {:.4}",
        drawable.lod_group.bounds_sphere.center_and_radius.w
    );
    if !drawable.lights.is_empty() {
        println!("│  Lights: {}", drawable.lights.len());
    }
    if let Some(bound) = drawable.bound.as_deref() {
        println!("│  Bound type: {:?}", bound.header().r#type);
        if let PhBoundAny::PhBoundComposite(c) = bound {
            println!("│  Bound children: {}", c.bounds.len());
        }
    }

    Ok(())
}

/// A dictionary's vft and parent, as its declaration reads them.
fn print_dictionary_words(root: &Record) {
    if let Some(vft) = root.int("base.vft").filter(|vft| *vft != 0) {
        println!("│  Dictionary VFT: {:#X}", vft);
    }
    match address_at(root, "parent") {
        0 => println!("│  Parent dictionary: (none)"),
        p => println!("│  Parent dictionary: {:#X}", p),
    }
}

/// The address a pointer holds; 0 for a null one or a value that is no pointer.
fn address(value: &Value) -> u64 {
    match value {
        Value::Ptr { source, .. }
        | Value::UndescribedPtr(source)
        | Value::Alias(source)
        | Value::NotAnAddress(source) => *source,
        _ => 0,
    }
}

/// The address each slot of the pointer table `path` of `root` holds.
fn slot_addresses(root: &Record, path: &str) -> Vec<u64> {
    let table = root
        .plan()
        .field(path)
        .and_then(|f| root.child_at(f.offset));
    match table {
        Some(Value::Ptr {
            target: Some(target),
            ..
        }) => match &**target {
            Value::Array { elements, .. } => elements.iter().map(address).collect(),
            _ => Vec::new(),
        },
        _ => Vec::new(),
    }
}

/// The address the pointer field `path` of `root` holds; 0 where it is null or the declaration has no such field.
fn address_at(root: &Record, path: &str) -> u64 {
    root.plan()
        .field(path)
        .and_then(|f| root.child_at(f.offset))
        .map_or(0, address)
}

/// Where a viewed record sits, as the file addresses it.
fn address_of<R: or_io::decl::Record>(view: &View<'_, R>) -> u64 {
    FIXED_VIRTUAL_BASE + View::offset(view) as u64
}

fn cmd_pointers_ydd<T: DrawableTarget>(path: &Path, data: &[u8]) -> Result<(), String>
where
    PgDictionary<GtaDrawable<T>>: File,
{
    let dict = PgDictionary::<GtaDrawable<T>>::from_bytes(data)
        .map_err(|e| format!("Failed to parse: {}", e))?;
    let (_, tree) = declared_tree(path, data)?;
    let root = root_record(&tree)?;
    let slots = slot_addresses(root, "entries");

    println!("│  Drawables: {}", entries_of(&dict).count());
    print_dictionary_words(root);

    for (i, (hash, d)) in dict.codes.iter().zip(&dict.entries).enumerate() {
        let at = slots.get(i).copied().unwrap_or(0);
        let Some(d) = d else { continue };
        println!("│    {:#010X} \"{}\" @ {:#X}", hash, d.name, at);
        println!(
            "│      geometry: {}, shaders: {}, skeleton: {}, LODs: {}",
            has_models(d),
            d.shader_group.is_some(),
            d.skeleton.is_some(),
            active_lods(d)
        );
        if !d.lights.is_empty() {
            println!("│      lights: {}", d.lights.len());
        }
        if let Some(bound) = d.bound.as_deref() {
            println!("│      bound: {:?}", bound.header().r#type);
        }
    }

    Ok(())
}

fn cmd_pointers_yft<T: DrawableTarget>(path: &Path, data: &[u8]) -> Result<(), String>
where
    GtaFragType<T>: File,
{
    let frag = GtaFragType::<T>::from_bytes(data).map_err(|e| format!("Failed to parse: {}", e))?;
    let (_, tree) = declared_tree(path, data)?;
    let common = address_at(root_record(&tree)?, "base.common_drawable");

    println!("│  Name: \"{}\"", frag.tune_name);
    println!("│  Drawables: {}", frag.drawables().len());
    println!("│  Extra drawables: {}", frag.extra_drawables.len());
    println!("│  Env cloth: {}", frag.env_cloth.len());
    println!("│  Lights: {}", frag.lights.len());
    println!("│  Glass windows: {}", frag.glass_pane_model_infos.len());
    println!("│  Has physics: {}", frag.physics_lod_group.is_some());
    println!("│  Physics children: {}", frag.child_count());
    let skeleton = (frag.common_drawable.as_deref()).and_then(|d| d.skeleton.as_deref());
    if let Some(skel) = skeleton {
        println!("│  Bones: {}", skel.bones.len());
        println!("│  Bone-tag slots: {}", skel.bone_tag_slot_count);
    } else {
        println!("│  Bones: 0");
    }
    if let Some(d) = frag.common_drawable.as_deref() {
        println!(
            "│  Common drawable: \"{}\" @ {:#X} geometry={}",
            d.name,
            common,
            has_models(d)
        );
    }

    Ok(())
}

fn cmd_pointers_yld(path: &Path, data: &[u8]) -> Result<(), String> {
    let dict = PgDictionary::<CharacterCloth>::from_bytes(data)
        .map_err(|e| format!("Failed to parse: {}", e))?;
    let (pages, virtual_size) = crate::pages(data)?;
    let image = or_io::desc::Image::new(pages.bytes(), virtual_size);
    let e = |e: or_io::decl::Error| format!("Failed to parse: {e}");
    let view = View::<Raw<PgDictionary<CharacterCloth>>>::at_offset(image, 0).map_err(e)?;
    let entries = view.entries().map_err(e)?;

    println!("│  Cloth entries: {}", dict.entries.len());
    let (_, tree) = declared_tree(path, data)?;
    print_dictionary_words(root_record(&tree)?);

    for (i, hash) in dict.codes.iter().enumerate() {
        let Some(cloth) = entries.follow(i).map_err(e)? else {
            continue;
        };
        let owned = dict.entries.get(i).and_then(|c| c.as_deref());
        let name = (owned.and_then(|c| c.cloth_controller.as_deref()))
            .and_then(|c| std::str::from_utf8(c.base.name()).ok())
            .unwrap_or("");
        println!(
            "│    {:#010X} \"{}\" @ {:#X}",
            hash,
            name,
            address_of(&cloth)
        );
        if let Some(bound) = owned.and_then(|c| c.bound_composite.as_deref()) {
            println!("│      m_BoundComposite: {:?}", bound.base.r#type);
        }
        let Some(controller) = cloth.cloth_controller().map_err(e)? else {
            println!("│      (no controller)");
            continue;
        };
        println!("│      controller @ {:#X}", address_of(&controller));
        let base = controller.base();
        if let Some(bridge) = base.bridge().map_err(e)? {
            println!(
                "│        bridge @ {:#X}, mesh verts {:?}",
                address_of(&bridge),
                { bridge.mesh_verts }
            );
        }
        if let Some(morph) = base.morph_controller().map_err(e)? {
            let maps = [
                morph.map_data_0().map_err(e)?.is_some(),
                morph.map_data_1().map_err(e)?.is_some(),
                morph.map_data_2().map_err(e)?.is_some(),
                morph.map_data_3().map_err(e)?.is_some(),
            ];
            println!(
                "│        morph @ {:#X}, {} map(s)",
                address_of(&morph),
                maps.iter().filter(|m| **m).count()
            );
        }
        let levels = [
            base.cloth_0().map_err(e)?,
            base.cloth_1().map_err(e)?,
            base.cloth_2().map_err(e)?,
            base.cloth_3().map_err(e)?,
        ];
        for (lod, verlet) in levels.into_iter().enumerate() {
            match verlet {
                Some(v) => println!(
                    "│        m_Cloth[{lod}] @ {:#X}: {} verts, {} edges, {} custom, pin list {} bits",
                    address_of(&v),
                    { v.num_vertices },
                    { v.num_edges },
                    { v.custom_edge_data }.count(),
                    { v.dynamic_pin_list.bit_size },
                ),
                None => println!("│        m_Cloth[{lod}]: (null)"),
            }
        }
    }

    Ok(())
}

/// A polygonal bound's geometry, which a BVH wraps.
fn bound_geometry(bound: &PhBoundAny) -> Option<&or_io::gta5::PhBoundGeometry> {
    match bound {
        PhBoundAny::PhBoundGeometry(g) => Some(g),
        PhBoundAny::PhBoundBVH(b) => Some(&b.base),
        _ => None,
    }
}

fn cmd_pointers_ybn(data: &[u8]) -> Result<(), String> {
    let bound = PhBoundAny::from_bytes(data).map_err(|e| format!("Failed to parse: {}", e))?;
    let header = bound.header();

    println!("│  Bound type: {:?}", header.r#type);
    println!("│  Radius: {:.4}", header.radius_around_centroid);
    let (min, max) = (
        header.bounding_box_min(),
        &header.bounding_box_max_xyz_margin_w,
    );
    println!("│  BBox min: ({:.4}, {:.4}, {:.4})", min[0], min[1], min[2]);
    println!("│  BBox max: ({:.4}, {:.4}, {:.4})", max.x, max.y, max.z);
    if let Some(g) = bound_geometry(&bound) {
        println!("│  Vertices: {}", g.compressed_vertices.len());
        println!("│  Polygons: {}", g.polygons.len());
    }
    if let PhBoundAny::PhBoundComposite(composite) = &bound {
        println!("│  Children: {}", composite.bounds.len());
        for (i, slot) in composite.bounds.iter().take(10).enumerate() {
            match slot {
                Some(child) => println!("│    [{}] {:?}", i, child.header().r#type),
                None => println!("│    [{}] (empty slot)", i),
            }
        }
        if composite.bounds.len() > 10 {
            println!("│    ... and {} more", composite.bounds.len() - 10);
        }
    }

    Ok(())
}

fn cmd_diff(original: &Path, converted: &Path) -> Result<(), String> {
    let orig_bytes = fs::read(original).map_err(|e| format!("Failed to read original: {}", e))?;
    let conv_bytes = fs::read(converted).map_err(|e| format!("Failed to read converted: {}", e))?;

    println!(
        "\n{}\nBinary Diff Analysis: {} vs {}\n{}",
        "=".repeat(80),
        original.display(),
        converted.display(),
        "=".repeat(80)
    );

    let orig_resource =
        Rsc7::open(&orig_bytes).map_err(|e| format!("Failed to decompress original: {}", e))?;
    let conv_resource =
        Rsc7::open(&conv_bytes).map_err(|e| format!("Failed to decompress converted: {}", e))?;

    let orig_virtual_size = orig_resource.virtual_size as usize;
    let orig_physical_size = orig_resource.data.len() - orig_virtual_size;
    let conv_virtual_size = conv_resource.virtual_size as usize;
    let conv_physical_size = conv_resource.data.len() - conv_virtual_size;

    println!("Original file:");
    println!("  Compressed size:   {} bytes", orig_bytes.len());
    println!("  Decompressed size: {} bytes", orig_resource.data.len());
    println!("  Virtual size:      {} bytes", orig_virtual_size);
    println!("  Physical size:     {} bytes", orig_physical_size);
    for (label, value) in orig_resource.seal.describe() {
        println!("  {label:<17} {value}");
    }

    println!("\nConverted file:");
    println!("  Compressed size:   {} bytes", conv_bytes.len());
    println!("  Decompressed size: {} bytes", conv_resource.data.len());
    println!("  Virtual size:      {} bytes", conv_virtual_size);
    println!("  Physical size:     {} bytes", conv_physical_size);
    for (label, value) in conv_resource.seal.describe() {
        println!("  {label:<17} {value}");
    }

    println!("\n--- VIRTUAL SECTION COMPARISON ---");
    let orig_virtual = &orig_resource.data[..orig_virtual_size];
    let conv_virtual = &conv_resource.data[..conv_virtual_size];

    if orig_virtual_size != conv_virtual_size {
        println!(
            "WARNING: Virtual section sizes differ: {} vs {} bytes",
            orig_virtual_size, conv_virtual_size
        );
    }

    let compare_len = orig_virtual_size.min(conv_virtual_size);
    if let Some(diff_offset) =
        find_first_diff(&orig_virtual[..compare_len], &conv_virtual[..compare_len])
    {
        println!(
            "FIRST DIFFERENCE at virtual offset {:#X} ({} bytes)",
            diff_offset, diff_offset
        );
        hex_dump_region(orig_virtual, diff_offset, 32, "Original");
        hex_dump_region(conv_virtual, diff_offset, 32, "Converted");
    } else if orig_virtual_size != conv_virtual_size {
        println!(
            "Virtual content matches for first {} bytes, but sizes differ",
            compare_len
        );
    } else {
        println!(
            "Virtual sections are IDENTICAL ({} bytes)",
            orig_virtual_size
        );
    }

    println!("\n--- PHYSICAL SECTION COMPARISON ---");
    let orig_physical = &orig_resource.data[orig_virtual_size..];
    let conv_physical = &conv_resource.data[conv_virtual_size..];

    if orig_physical.len() != conv_physical.len() {
        println!(
            "Physical sections have different sizes: {} vs {}",
            orig_physical.len(),
            conv_physical.len()
        );
    }

    let compare_len = orig_physical.len().min(conv_physical.len());
    if compare_len > 0 {
        if let Some(diff_offset) =
            find_first_diff(&orig_physical[..compare_len], &conv_physical[..compare_len])
        {
            println!("FIRST DIFFERENCE at physical offset {:#X}", diff_offset);
            println!(
                "  (absolute offset: {:#X})",
                orig_virtual_size + diff_offset
            );
            hex_dump_region(orig_physical, diff_offset, 32, "Original");
            hex_dump_region(conv_physical, diff_offset, 32, "Converted");
        } else if orig_physical.len() == conv_physical.len() {
            println!(
                "Physical sections are IDENTICAL ({} bytes)",
                orig_physical.len()
            );
        } else {
            println!("Physical content matches for first {} bytes", compare_len);
        }
    }

    let total_match = orig_virtual == conv_virtual && orig_physical == conv_physical;

    println!("\n--- SUMMARY ---");
    if total_match {
        println!("SUCCESS: Decompressed data is BINARY IDENTICAL");
        println!("Any compressed file differences are due to DEFLATE non-determinism");
    } else {
        println!("FAILURE: Decompressed data differs - serialization needs investigation");
    }

    println!();
    if total_match {
        Ok(())
    } else {
        Err("decompressed data differs".into())
    }
}

fn find_first_diff(a: &[u8], b: &[u8]) -> Option<usize> {
    a.iter().zip(b).position(|(x, y)| x != y)
}

fn hex_dump_region(data: &[u8], center: usize, context: usize, label: &str) {
    let start = center.saturating_sub(context);
    let end = (center + context).min(data.len());

    println!("  {} (around offset {:#X}):", label, center);
    for offset in (start..end).step_by(16) {
        let line_end = (offset + 16).min(end);
        let bytes = &data[offset..line_end];

        print!("    {:06X}: ", offset);
        for (i, byte) in bytes.iter().enumerate() {
            if offset + i == center {
                print!("[{:02X}]", byte);
            } else {
                print!(" {:02X} ", byte);
            }
        }

        for _ in bytes.len()..16 {
            print!("    ");
        }

        print!(" | ");
        for byte in bytes {
            let c = if *byte >= 0x20 && *byte < 0x7F {
                *byte as char
            } else {
                '.'
            };
            print!("{}", c);
        }
        println!();
    }
}

fn cmd_layout(path: &Path) -> Result<(), String> {
    let data = crate::read_input(path)?;
    let filename = path.file_name().unwrap().to_string_lossy();

    println!(
        "\n{}\nMemory Layout Analysis: {}\n{}",
        "=".repeat(80),
        filename,
        "=".repeat(80)
    );

    let resource = Rsc7::open(&data).map_err(|e| format!("Failed to decompress: {}", e))?;

    let virtual_size = resource.virtual_size as usize;
    let virtual_data = &resource.data[..virtual_size];
    let physical_size = resource.data.len() - virtual_size;

    println!(
        "Virtual section size: {} bytes ({:#X})",
        virtual_data.len(),
        virtual_data.len()
    );
    println!(
        "Physical section size: {} bytes ({:#X})",
        physical_size, physical_size
    );
    for (label, value) in resource.seal.describe() {
        println!("Header {label}: {value}");
    }

    for line in layout_lines(path, &data)? {
        println!("{line}");
    }

    Ok(())
}

/// The tree `data` reads as at the layout its own RSC7 version names, and that target.
fn declared_tree(path: &Path, data: &[u8]) -> Result<(Generation, Value), String> {
    let ext = path.extension().and_then(OsStr::to_str).unwrap_or_default();
    let format = or_io::gta5::formats::format(ext)
        .ok_or_else(|| format!("no declared format has the extension .{ext}"))?;
    let seal = Rsc7::peek(data).map_err(|e| format!("Failed to parse RSC7 header: {e}"))?;
    let target = format
        .target_of_version(seal.version())
        .map_err(|e| e.to_string())?;
    let (pages, virtual_size) = crate::pages(data)?;
    let tree = format
        .read(target, or_io::desc::Image::new(pages.bytes(), virtual_size))
        .map_err(|e| e.to_string())?;
    Ok((target, tree))
}

fn root_record(tree: &Value) -> Result<&Record, String> {
    match tree {
        Value::Struct(root) => Ok(root),
        _ => Err("the file's root is no record".to_string()),
    }
}

/// What a value is, in a few words: a scalar's value, a pointer's address and what it reaches.
fn shown(value: &Value) -> String {
    match value {
        Value::Scalar(ScalarValue::Int(i)) => i.to_string(),
        Value::Scalar(ScalarValue::F32(f)) => f.to_string(),
        Value::Scalar(ScalarValue::F64(f)) => f.to_string(),
        Value::Scalar(ScalarValue::Bool(b)) => b.to_string(),
        Value::Enum { enum_name, value } => format!("{enum_name} {value}"),
        Value::Struct(record) => record.type_name().to_string(),
        Value::Records(run) => format!("{} x {}", run.len(), run.type_name()),
        Value::Array { elements, .. } => format!(
            "{} element(s){}",
            elements.len(),
            elements
                .first()
                .map_or(String::new(), |e| format!(" of {}", shown(e)))
        ),
        Value::Blob { codec, .. } => format!("a {codec} blob"),
        Value::Bytes(bytes) | Value::Opaque(bytes) => format!("{} bytes", bytes.len()),
        Value::Ptr { source, target } => match target {
            Some(target) => format!("{source:#X} -> {}", shown(target)),
            None => format!("{source:#X}"),
        },
        Value::Alias(at) => format!("{at:#X}, held by an earlier pointer"),
        Value::Member { field, .. } => format!("-> its own {field}"),
        Value::UndescribedPtr(at) | Value::NotAnAddress(at) => format!("{at:#X}"),
    }
}

/// Each field of the root of `data`, at its offset in the layout its RSC7 version names, with its value.
fn layout_lines(path: &Path, data: &[u8]) -> Result<Vec<String>, String> {
    let (target, tree) = declared_tree(path, data)?;
    let root = root_record(&tree)?;
    let mut lines = vec![format!(
        "\n--- {} at the {} layout ---",
        root.type_name(),
        target.edition_label()
    )];
    for field in root.plan().fields() {
        let value = match &field.repr {
            FieldRepr::Inline { type_name } | FieldRepr::InlineArray { type_name, .. } => {
                type_name.clone()
            }
            FieldRepr::Ptr(_)
            | FieldRepr::AtArray(_)
            | FieldRepr::PtrSlots { .. }
            | FieldRepr::Trailing { .. } => root
                .child_at(field.offset)
                .map_or_else(|| "null".to_string(), shown),
            _ => root
                .value(&field.path)
                .as_ref()
                .map_or_else(String::new, shown),
        };
        lines.push(format!(
            "  {:#06X}  {:<40} {value}",
            field.offset, field.path
        ));
    }
    Ok(lines)
}

fn cmd_fxc(path: &Path) -> Result<(), String> {
    let is_fxc =
        (path.extension().and_then(OsStr::to_str)).is_some_and(|e| e.eq_ignore_ascii_case("fxc"));
    if !is_fxc {
        return Err("Unsupported file type. Use .fxc files.".to_string());
    }

    let data = crate::read_input(path)?;
    let filename = path.file_name().unwrap().to_string_lossy();

    let archive = FxcArchive::parse(&data).map_err(|e| format!("Failed to parse FXC: {}", e))?;

    println!(
        "\n=== FXC: {} ({:.1} KB, {} bytes) ===\n",
        filename,
        data.len() as f64 / 1024.0,
        data.len()
    );

    if archive.is_empty() {
        println!("No DXBC blobs found.\n");
        return Ok(());
    }

    println!(
        "{:>3}  {:<10}  {:>10}  {:>5}  Parts",
        "#", "Offset", "Size (B)", "Stage"
    );
    println!("{:─<72}", "");

    for (i, blob) in archive.blobs(&data).enumerate() {
        let parts = blob.parts();
        let parts_str: Vec<_> = parts.iter().map(|p| p.tag_string()).collect();
        println!(
            "{:>3}  {:#010X}  {:>10}  {:>5}  [{}]",
            i,
            blob.offset,
            blob.size,
            blob.detected_stage().short_code(),
            parts_str.join(", ")
        );
    }

    let counts = archive.stage_counts(&data);
    println!();
    println!(
        "Total: {} blobs ({} VS, {} PS, {} GS, {} HS, {} DS, {} CS, {} unknown)",
        archive.len(),
        counts[0],
        counts[1],
        counts[2],
        counts[3],
        counts[4],
        counts[5],
        counts[6],
    );
    println!();
    Ok(())
}

fn print_usage(program: &str) {
    eprintln!("RAGE Resource Inspection Tool");
    eprintln!();
    eprintln!("Deep inspection and debugging utilities for GTA V resource files.");
    eprintln!();
    eprintln!("Usage:");
    eprintln!(
        "  {} stats <dir>              Aggregate statistics for resource files",
        program
    );
    eprintln!(
        "  {} textures <file>          List all textures with properties",
        program
    );
    eprintln!(
        "  {} drawables <file>         List all drawables with LOD info",
        program
    );
    eprintln!(
        "  {} bounds <file>            Inspect physics bounds",
        program
    );
    eprintln!(
        "  {} skeleton <file>          Dump bone hierarchy (.yft / .ydr)",
        program
    );
    eprintln!(
        "  {} cloth <file>             Inspect cloth simulation data (.yld)",
        program
    );
    eprintln!(
        "  {} clips <file>             Inspect animation clips (.ycd)",
        program
    );
    eprintln!(
        "  {} pointers <file>          Raw pointer diagnostic for debugging",
        program
    );
    eprintln!(
        "  {} diff <orig> <conv>       Binary diff analysis between files",
        program
    );
    eprintln!(
        "  {} layout <file>            Memory layout analysis",
        program
    );
    eprintln!(
        "  {} fxc <file>               List DXBC blobs in a .fxc shader container",
        program
    );
    eprintln!(
        "  {} fixups <file>            Find aliased geometry and pages over 100 MB the game would reject",
        program
    );
    eprintln!(
        "  {} fixups --batch <dir>     ... across a directory tree",
        program
    );
    eprintln!(
        "  {} fixups --game <install>  ... across a whole mounted install",
        program
    );
    eprintln!();
    eprintln!("Supported formats:");
    eprintln!("  .ypt  Particle Template");
    eprintln!("  .ytd  Texture Dictionary");
    eprintln!("  .ydr  Drawable (3D model)");
    eprintln!("  .ydd  Drawable Dictionary (several drawables per file)");
    eprintln!("  .yft  Fragment (drawable + skeleton + physics)");
    eprintln!("  .ybn  Physics Bound (collision)");
    eprintln!("  .yld  Cloth Dictionary (ped garment cloth)");
    eprintln!("  .ycd  Clip Dictionary (animation clips)");
    eprintln!("  .fxc  GTA V Compiled Shader Container");
    eprintln!();
    eprintln!("Examples:");
    eprintln!("  {} stats tests/fixtures/", program);
    eprintln!("  {} textures particles.ypt", program);
    eprintln!("  {} drawables model.ydr", program);
    eprintln!("  {} drawables clothing.ydd", program);
    eprintln!("  {} drawables vehicle.yft", program);
    eprintln!("  {} skeleton ped.yft", program);
    eprintln!("  {} bounds collision.ybn", program);
    eprintln!("  {} cloth clothing.yld", program);
    eprintln!("  {} anim move.ycd ped.yft --clip walk --at 0.5", program);
    eprintln!("  {} pointers particles.ypt", program);
    eprintln!("  {} diff original.ytd converted.ytd", program);
    eprintln!("  {} layout clothing.ydd", program);
    eprintln!("  {} fxc default.fxc", program);
    eprintln!("  {} fixups --batch ./corpus --json", program);
}

pub fn run(args: &[String]) -> ExitCode {
    let program = "openrage-cli inspect";

    let Some((verb, rest)) = args.split_first() else {
        print_usage(program);
        return ExitCode::from(2);
    };
    let result = match (verb.as_str(), rest) {
        ("stats", [dir, ..]) => cmd_stats(Path::new(dir)),
        ("textures", [file, ..]) => cmd_textures(Path::new(file)),
        ("drawables", [file, ..]) => cmd_drawables(Path::new(file)),
        ("bounds", [file, ..]) => cmd_bounds(Path::new(file)),
        ("skeleton", [file, ..]) => cmd_skeleton(Path::new(file)),
        ("cloth", [file, ..]) => cmd_cloth(Path::new(file)),
        ("clips", [file, ..]) => cmd_clips(Path::new(file)),
        ("anim", [_, _, ..]) => cmd_anim(rest),
        ("pointers", [file, ..]) => cmd_pointers(Path::new(file)),
        ("diff", [original, converted, ..]) => cmd_diff(Path::new(original), Path::new(converted)),
        ("layout", [file, ..]) => cmd_layout(Path::new(file)),
        ("fxc", [file, ..]) => cmd_fxc(Path::new(file)),
        ("stats", _) => return usage_error("stats needs <directory>"),
        ("textures", _) => return usage_error("textures needs <file>"),
        ("drawables", _) => return usage_error("drawables needs <file>"),
        ("bounds", _) => return usage_error("bounds needs <file>"),
        ("skeleton", _) => return usage_error("skeleton needs <file.yft|.ydr>"),
        ("cloth", _) => return usage_error("cloth needs <file.yld>"),
        ("clips", _) => return usage_error("clips needs <file.ycd>"),
        ("anim", _) => {
            return usage_error(
                "anim needs <file.ycd> <skeleton.yft|.ydr> [--clip <name>] [--at <seconds>]",
            )
        }
        ("pointers", _) => return usage_error("pointers needs <file>"),
        ("diff", _) => return usage_error("diff needs <original> <converted>"),
        ("layout", _) => return usage_error("layout needs <file>"),
        ("fxc", _) => return usage_error("fxc needs <file>"),
        ("fixups", _) => {
            return match super::fixups::run(rest) {
                Ok(code) => code,
                Err(e) => {
                    error!("{}", e);
                    eprintln!("Error: {}", e);
                    ExitCode::from(1)
                }
            };
        }
        ("-h" | "--help" | "help", _) => {
            print_usage(program);
            return ExitCode::SUCCESS;
        }
        (cmd, _) => {
            eprintln!("Error: Unknown command '{}'", cmd);
            eprintln!();
            print_usage(program);
            return ExitCode::from(2);
        }
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            error!("{}", e);
            eprintln!("Error: {}", e);
            ExitCode::from(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use or_io::container::resource::{Authoring, Compression, ResourceType};

    #[test]
    fn an_extension_is_matched_whatever_its_case() {
        let dir = tempfile::tempdir().expect("temp dir");
        fs::write(dir.path().join("A.YDR"), b"").expect("written");
        assert_eq!(resource_of(Path::new("A.YDR")), Some(ResourceType::Ydr));
        assert_eq!(resource_of(Path::new("A.YDD")), Some(ResourceType::Ydd));
        assert_eq!(files_of(dir.path(), ResourceType::Ydr).len(), 1);
    }

    /// ⚠ Each command reads a resource by its extension in any case, as `inspect skeleton` always did.
    #[test]
    fn a_command_reads_an_upper_and_a_lower_case_extension_alike() {
        let dir = tempfile::tempdir().expect("temp dir");
        let bytes = GtaDrawable::<Gen8>::default().to_bytes().expect("saves");
        for name in ["UPPER.YDR", "lower.ydr"] {
            let path = dir.path().join(name);
            fs::write(&path, &bytes).expect("written");
            let path = path.to_string_lossy().into_owned();
            for verb in ["drawables", "bounds"] {
                let args = [verb.to_string(), path.clone()];
                assert!(run(&args) == ExitCode::SUCCESS, "{verb} {name}");
            }
        }
    }

    /// One refusal names what a command reads, in the words each command printed before.
    #[test]
    fn a_refusal_names_what_the_command_reads() {
        assert_eq!(
            unsupported(&[ResourceType::Ycd]),
            "Unsupported file type. Use a .ycd file."
        );
        assert_eq!(
            unsupported(&[ResourceType::Ypt, ResourceType::Ydr, ResourceType::Ydd]),
            "Unsupported file type. Use .ypt, .ydr or .ydd files."
        );
    }

    /// ⚠ An Enhanced file laid out at the Legacy declaration reads as nonsense, so each target's own is used.
    #[test]
    fn a_layout_reads_each_target_at_its_own_declaration() {
        let format = or_io::gta5::formats::format("ydr").expect("declared");
        for (target, bytes) in [
            (Generation::Gen8, GtaDrawable::<Gen8>::default().to_bytes()),
            (Generation::Gen9, GtaDrawable::<Gen9>::default().to_bytes()),
        ] {
            let bytes = bytes.expect("saves");
            let lines = layout_lines(Path::new("a.ydr"), &bytes).expect("laid out");
            let root = format.root_name(target).expect("a root");
            let heading = format!("\n--- {root} at the {} layout ---", target.edition_label());
            assert_eq!(lines[0], heading);
            assert!(lines.len() > 10, "{lines:?}");
        }
    }

    /// The addresses `inspect pointers` takes from the declared tree are the ones a view of the bytes follows.
    #[test]
    fn a_pointer_address_from_the_declaration_is_the_one_a_view_follows() {
        let dict = PgDictionary::<GtaDrawable> {
            codes: vec![1, 2],
            entries: vec![Some(Box::default()), Some(Box::default())],
            ..Default::default()
        };
        let bytes = dict.to_bytes().expect("saves");
        let (_, tree) = declared_tree(Path::new("a.ydd"), &bytes).expect("reads");
        let (pages, virtual_size) = crate::pages(&bytes).expect("pages");
        let image = or_io::desc::Image::new(pages.bytes(), virtual_size);
        let view = View::<Raw<PgDictionary<GtaDrawable>>>::at_offset(image, 0).expect("viewed");
        let entries = view.entries().expect("entries");
        let viewed: Vec<u64> = (0..2)
            .map(|i| {
                entries
                    .follow(i)
                    .expect("follows")
                    .map_or(0, |v| address_of(&v))
            })
            .collect();
        assert!(viewed.iter().all(|at| *at != 0), "{viewed:?}");
        let root = root_record(&tree).expect("a record");
        assert_eq!(slot_addresses(root, "entries"), viewed);

        let frag = GtaFragType::<Gen8> {
            base: or_io::gta5::FragType {
                common_drawable: Some(Box::default()),
                ..Default::default()
            },
            ..Default::default()
        };
        let bytes = frag.to_bytes().expect("saves");
        let (_, tree) = declared_tree(Path::new("a.yft"), &bytes).expect("reads");
        let (pages, virtual_size) = crate::pages(&bytes).expect("pages");
        let image = or_io::desc::Image::new(pages.bytes(), virtual_size);
        let common = View::<Raw<GtaFragType>>::at_offset(image, 0)
            .expect("viewed")
            .base()
            .common_drawable()
            .expect("follows")
            .map(|v| address_of(&v));
        assert!(common.is_some());
        let root = root_record(&tree).expect("a record");
        assert_eq!(Some(address_at(root, "base.common_drawable")), common);
    }

    #[test]
    fn diff_exits_non_zero_when_the_payloads_differ() {
        let dir = tempfile::tempdir().expect("temp dir");
        let write = |name: &str, last: u8| {
            let mut virtual_data = vec![0u8; 8192];
            virtual_data[8191] = last;
            let spec = Authoring::new(ResourceType::Ydr, Compression::default());
            let file = Rsc7::author(spec, virtual_data, Vec::new()).expect("authored");
            let path = dir.path().join(name);
            fs::write(&path, file).expect("written");
            path.to_string_lossy().into_owned()
        };
        let original = write("a.ydr", 0);
        let same = write("b.ydr", 0);
        let changed = write("c.ydr", 1);
        let args = |b: &str| vec!["diff".to_string(), original.clone(), b.to_string()];
        assert!(run(&args(&same)) == ExitCode::SUCCESS);
        assert!(run(&args(&changed)) != ExitCode::SUCCESS);
        assert!(run(&["diff".to_string(), original]) == ExitCode::from(2));
    }
}
