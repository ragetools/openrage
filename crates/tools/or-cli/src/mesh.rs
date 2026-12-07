//! `openrage-cli mesh`: a drawable out to glTF, and the census that says what
//! the exporter is allowed to assume.
//!
//! Triangle winding, primitive type and channel presence are things an
//! interchange writer has to commit to, and each is a fact about shipped files
//! rather than about the format; `mesh census` measures them.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use or_interchange::extract::channel_lanes;
use or_interchange::file::fragment_drawables;
use or_interchange::gltf::{self, Container};
use or_interchange::{export_scene, replace_mesh, ExtractOptions, ImportOptions, LodSelection};
use or_io::codec::mesh::{GrcFvfChannel, VertexReader};
use or_io::container::resource::ResourceType;
use or_io::container::rpf::crypto::RpfCryptoProvider;
use or_io::decl::{Gen8, Gen9, Shared};
use or_io::gta5::drawable::{each_defect, DrawableTarget, MeshDefect};
use or_io::gta5::{File, GrmGeometry, GtaDrawable, GtaFragType, PgDictionary, RmcDrawable};
use or_io::Generation;
use or_title::install::crawl::{self, ControlFlow};

use super::keys::resolve_crypto;
use super::search::resolve_game_root;

const DRAWABLE: [ResourceType; 3] = [ResourceType::Ydr, ResourceType::Ydd, ResourceType::Yft];

/// The drawable format an extension names, or `None` for one mesh interchange does not read.
fn drawable_type(ext: &str) -> Option<ResourceType> {
    ResourceType::from_extension(ext).filter(|r| DRAWABLE.contains(r))
}

pub fn run(args: &[String]) -> ExitCode {
    match args.first().map(String::as_str) {
        Some("export") => export(&args[1..]),
        Some("import") => import(&args[1..]),
        Some("channels") => channels(&args[1..]),
        Some("graft") => graft(&args[1..]),
        Some("retuck") => retuck(&args[1..]),
        Some("underwear") => underwear(&args[1..]),
        Some("unskin") => unskin(&args[1..]),
        Some("cutout") => cutout(&args[1..]),
        Some("census") => census(&args[1..]),
        Some("-h") | Some("--help") | Some("help") | None => {
            print_usage();
            ExitCode::SUCCESS
        }
        Some(other) => {
            eprintln!("Error: unknown subcommand '{other}'");
            print_usage();
            ExitCode::from(2)
        }
    }
}

fn print_usage() {
    println!(
        "openrage-cli mesh — drawable geometry out to an interchange format\n\
         \n\
         USAGE:\n    \
         openrage-cli mesh export <input.ydr|.ydd|.yft> <output.glb|.gltf> [options]\n    \
         openrage-cli mesh import <input.ydr|.ydd|.yft> <mesh.glb|.gltf|.fbx> <output> [options]\n    \
         openrage-cli mesh channels <input.ydr|.ydd|.yft>\n    \
         openrage-cli mesh graft <garment.ydd> <donor.ydd> <output.ydd> [--entry N] [--donor-entry N] [--prefix NAME | --all] [--marker NAME] [--skin-uv X,Y,W,H] [--target-uv SU,SV,OU,OV] [--texture FILE[=NAME]] [--tuck [--hide-island U]]\n    \
         openrage-cli mesh census --dir DIR [--limit N]\n    \
         openrage-cli mesh census [--game DIR] [--keys FILE] [--limit N]\n\
         \n\
         EXPORT OPTIONS:\n    \
         --lods all      every LOD the drawable ships, not only the highest\n    \
         --no-textures   skip decoding the drawable's own texture dictionary\n    \
         --entry N       one drawable of a .ydd or .yft rather than all of them.\n                    \
         ⚠ An import replaces one drawable, so a mesh meant to go\n                    \
         back has to be exported this way\n\
         \n\
         The container follows the output extension: `.glb` is one self-contained\n\
         file, `.gltf` is JSON beside a `.bin` and one `.png` per texture.\n\
         \n\
         IMPORT OPTIONS:\n    \
         --entry N       which drawable of a .ydd or .yft to replace (default 0)\n    \
         --fill-missing  accept a stated default for a channel the geometry\n                    \
         declares and the mesh does not carry. Off by default: a\n                    \
         filled normal or colour is data the source never stated\n    \
         --keep-skinning carry the drawable's own influences across when the\n                    \
         mesh states none. Needed for a ped component, which is\n                    \
         skinned against a skeleton in another file, so glTF\n                    \
         cannot carry its weights. Refuses if the vertex count\n                    \
         moved, because then the old weights name other vertices\n\
         \n\
         An import keeps the geometry's own channel set, because a material's\n\
         vertex declaration names what it reads. `mesh channels` prints it.\n\
         The save runs the format's own validation on the bytes it wrote, so a\n\
         refusal leaves the input alone.\n\
         \n\
         GRAFT OPTIONS:\n    \
         --prefix NAME   the donor geometries drawn with a texture whose name starts\n                    \
         with this are moved into the garment, with their shaders and\n                    \
         skinning (default mp_fm_skin: the game's body skin), so a legs\n                    \
         garment with holes shows skin there. Refused when the garment\n                    \
         already draws with such a texture.\n\
         \n\
         CENSUS OPTIONS:\n    \
         --dir DIR       walk loose files in one directory instead of an install\n    \
         --limit N       stop after N files; 0 means every one. Default 20000\n\
         \n\
         The census keeps counters and never a per-file result, so its peak\n\
         memory is one resource's parse whatever the limit is.\n\
         \n\
         Each target is read and written as itself: an Enhanced file is never\n\
         converted through Legacy. The census's channel, winding and export-drop\n\
         figures are Legacy's; it counts Enhanced drawables for the refusals only.\n"
    );
}

/// What `mesh export` was asked for.
struct ExportArgs {
    input: PathBuf,
    output: PathBuf,
    container: Container,
    lods: LodSelection,
    textures: bool,
    only: Option<usize>,
}

/// The arguments of `mesh export` as it reads them, `None` when they ask for its usage; an `Err` is a usage error.
fn export_args(args: &[String]) -> Result<Option<ExportArgs>, String> {
    let parsed = crate::args::parse(
        args,
        &["--entry", "--lods"],
        &["--help|-h", "--no-textures"],
    )?;
    if parsed.has("--help") {
        return Ok(None);
    }
    let only = match parsed.value("--entry") {
        Some(v) => Some(v.parse::<usize>().map_err(|_| "--entry needs a number")?),
        None => None,
    };
    let lods = match parsed.value("--lods") {
        None | Some("high") | Some("highest") => LodSelection::Highest,
        Some("all") => LodSelection::All,
        Some(_) => return Err("--lods takes `high` or `all`".into()),
    };
    let textures = !parsed.has("--no-textures");
    let positional: Vec<&str> = parsed.positional.iter().map(String::as_str).collect();

    let [input, output] = positional[..] else {
        return Err("mesh export needs an input and an output path".into());
    };
    let input = PathBuf::from(input);
    let output = PathBuf::from(output);

    let container = match output
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("glb") => Container::Glb,
        Some("gltf") => Container::Separate,
        _ => return Err("the output must end in .glb or .gltf".into()),
    };
    Ok(Some(ExportArgs {
        input,
        output,
        container,
        lods,
        textures,
        only,
    }))
}

/// Whether `args` are ones `mesh export` takes, read as it reads them and without exporting.
pub(crate) fn accepts_export(args: &[String]) -> Result<(), String> {
    export_args(args).map(drop)
}

/// Whether `args` are ones `mesh import` takes, read as it reads them and without importing.
pub(crate) fn accepts_import(args: &[String]) -> Result<(), String> {
    import_args(args).map(drop)
}

/// The usage when `asked` is none, the usage error when it is one, else what was asked for.
fn asked_or_exit<T>(asked: Result<Option<T>, String>) -> Result<T, ExitCode> {
    match asked {
        Ok(Some(asked)) => Ok(asked),
        Ok(None) => {
            print_usage();
            Err(ExitCode::SUCCESS)
        }
        Err(why) => {
            eprintln!("Error: {why}");
            Err(ExitCode::from(2))
        }
    }
}

fn export(args: &[String]) -> ExitCode {
    let ExportArgs {
        input,
        output,
        container,
        lods,
        textures,
        only,
    } = match asked_or_exit(export_args(args)) {
        Ok(asked) => asked,
        Err(code) => return code,
    };

    let bytes = match std::fs::read(&input) {
        Ok(bytes) => bytes,
        Err(e) => {
            eprintln!("Error: cannot read {}: {e}", input.display());
            return ExitCode::from(1);
        }
    };

    let stem = output
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("mesh")
        .to_string();
    let options = ExtractOptions { lods, textures };
    let ext = input
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    if drawable_type(&ext).is_none() {
        eprintln!("Error: mesh export does not read '.{ext}'");
        return ExitCode::from(2);
    }

    let scene = match export_scene(&input.display().to_string(), &bytes, &stem, only, &options) {
        Ok(exported) => exported.scene,
        Err(e) => {
            eprintln!("Error: {e}");
            return ExitCode::from(1);
        }
    };

    let files = gltf::write(&scene, &stem, container);
    let directory = output.parent().unwrap_or(Path::new("."));
    if let Err(e) = std::fs::write(&output, &files.primary) {
        eprintln!("Error: cannot write {}: {e}", output.display());
        return ExitCode::from(1);
    }
    for (name, bytes) in &files.sidecars {
        let at = directory.join(name);
        if let Err(e) = std::fs::write(&at, bytes) {
            eprintln!("Error: cannot write {}: {e}", at.display());
            return ExitCode::from(1);
        }
    }

    println!(
        "{} -> {} ({} objects, {} meshes, {} vertices, {} triangles, {} materials, {} textures)",
        input.display(),
        output.display(),
        scene.objects.len(),
        scene.objects.iter().map(|o| o.meshes.len()).sum::<usize>(),
        scene.vertex_count(),
        scene.triangle_count(),
        scene.materials.len(),
        scene.images.len(),
    );
    if !files.sidecars.is_empty() {
        println!("  beside it: {}", files.sidecars.len());
    }
    for line in or_interchange::report_lines(&scene.report) {
        println!("  note: {line}");
    }
    ExitCode::SUCCESS
}

/// The marker a garment verb reads its cloth by when `--marker` names none.
const MARKER: &str = "lowr_normal_015";

/// The number `flag` was given, `default` when it was not given; an `Err` is `refusal`.
fn number<T: std::str::FromStr>(
    parsed: &crate::args::Parsed,
    flag: &str,
    default: T,
    refusal: &str,
) -> Result<T, String> {
    match parsed.value(flag) {
        Some(v) => v.parse().map_err(|_| refusal.to_string()),
        None => Ok(default),
    }
}

/// The UV island `flag` names as `U` or `U,V`.
fn island_of(parsed: &crate::args::Parsed, flag: &str) -> Result<Option<[f32; 2]>, String> {
    let Some(value) = parsed.value(flag) else {
        return Ok(None);
    };
    let parts: Vec<f32> = value
        .split(',')
        .filter_map(|p| p.trim().parse().ok())
        .collect();
    match parts[..] {
        [u] => Ok(Some([u, 0.0])),
        [u, v] => Ok(Some([u, v])),
        _ => Err(format!("{flag} needs U or U,V")),
    }
}

/// The four numbers `flag` names, split by commas.
fn four_of(parsed: &crate::args::Parsed, flag: &str) -> Result<Option<[f32; 4]>, String> {
    let Some(value) = parsed.value(flag) else {
        return Ok(None);
    };
    let parts: Vec<f32> = value
        .split(',')
        .filter_map(|p| p.trim().parse().ok())
        .collect();
    (<[f32; 4]>::try_from(parts).map(Some)).map_err(|_| format!("{flag} needs four numbers"))
}

/// The extension and bytes of a drawable-bearing input, or a usage error.
/// `mesh retuck <garment.ydd> <output.ydd> [--entry N] [--marker NAME] [--margin METRES]`: the skin of an already grafted garment pushed under its cloth again.
fn retuck(args: &[String]) -> ExitCode {
    let flags = (|| {
        let parsed = crate::args::parse(args, &["--entry", "--marker", "--margin"], &[])?;
        let entry = number(&parsed, "--entry", 0usize, "--entry needs a number")?;
        let margin = number(
            &parsed,
            "--margin",
            0.003f32,
            "--margin needs a number of metres",
        )?;
        let marker = parsed.value("--marker").unwrap_or(MARKER).to_string();
        Ok::<_, String>((parsed.positional, entry, marker, margin))
    })();
    let (positional, entry, marker, margin) = match flags {
        Ok(flags) => flags,
        Err(e) => return crate::usage_error(&e),
    };
    let positional: Vec<&str> = positional.iter().map(String::as_str).collect();
    let [garment, output] = positional[..] else {
        eprintln!("Error: mesh retuck needs a garment and an output path");
        return ExitCode::from(2);
    };
    let (garment, output) = (PathBuf::from(garment), PathBuf::from(output));
    let bytes = match drawable_input(&garment) {
        Ok((ResourceType::Ydd, bytes)) => bytes,
        Ok(_) => {
            eprintln!("Error: mesh retuck reads .ydd, a ped component's dictionary");
            return ExitCode::from(2);
        }
        Err(code) => return code,
    };
    let mut doc = match PgDictionary::<GtaDrawable<Gen8>>::from_bytes(&bytes) {
        Ok(d) => d,
        Err(e) => return fail_to_read(&garment, e),
    };
    let held = doc.entries.len();
    let Some(drawable) = doc.entries.get_mut(entry).and_then(|e| e.as_deref_mut()) else {
        eprintln!("Error: the garment holds {held} entries and entry {entry} was asked for");
        return ExitCode::from(1);
    };
    match or_interchange::doctor::graft::retuck(&mut drawable.base, &marker, margin) {
        Ok(lines) => match doc.to_bytes() {
            Ok(out) => {
                if let Err(e) = std::fs::write(&output, &out) {
                    eprintln!("Error: cannot write {}: {e}", output.display());
                    return ExitCode::from(1);
                }
                println!(
                    "{} -> {} ({} bytes)",
                    garment.display(),
                    output.display(),
                    out.len()
                );
                for line in lines {
                    println!("  {line}");
                }
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!(
                    "Error: the drawable did not save, and {} is unchanged.",
                    garment.display()
                );
                eprintln!("  {e}");
                ExitCode::from(1)
            }
        },
        Err(e) => {
            eprintln!(
                "Error: the skin was not tucked and {} is unchanged.",
                garment.display()
            );
            eprintln!("  {e}");
            ExitCode::from(1)
        }
    }
}

/// `mesh underwear <garment.ydd> <output.ydd> [--entry N] [--marker NAME] [--island U,V]`: the donor's underwear dropped from an already grafted garment.
fn underwear(args: &[String]) -> ExitCode {
    let flags = (|| {
        let parsed = crate::args::parse(args, &["--entry", "--marker", "--island"], &[])?;
        let entry = number(&parsed, "--entry", 0usize, "--entry needs a number")?;
        let marker = parsed.value("--marker").unwrap_or(MARKER).to_string();
        let island = island_of(&parsed, "--island")?.unwrap_or([0.5, 0.0]);
        Ok::<_, String>((parsed.positional, entry, marker, island))
    })();
    let (positional, entry, marker, island) = match flags {
        Ok(flags) => flags,
        Err(e) => return crate::usage_error(&e),
    };
    let positional: Vec<&str> = positional.iter().map(String::as_str).collect();
    let [garment, output] = positional[..] else {
        eprintln!("Error: mesh underwear needs a garment and an output path");
        return ExitCode::from(2);
    };
    let (garment, output) = (PathBuf::from(garment), PathBuf::from(output));
    let bytes = match drawable_input(&garment) {
        Ok((ResourceType::Ydd, bytes)) => bytes,
        Ok(_) => {
            eprintln!("Error: mesh underwear reads .ydd, a ped component's dictionary");
            return ExitCode::from(2);
        }
        Err(code) => return code,
    };
    let mut doc = match PgDictionary::<GtaDrawable<Gen8>>::from_bytes(&bytes) {
        Ok(d) => d,
        Err(e) => return fail_to_read(&garment, e),
    };
    let held = doc.entries.len();
    let Some(drawable) = doc.entries.get_mut(entry).and_then(|e| e.as_deref_mut()) else {
        eprintln!("Error: the garment holds {held} entries and entry {entry} was asked for");
        return ExitCode::from(1);
    };
    match or_interchange::doctor::graft::drop_underwear(&mut drawable.base, &marker, island) {
        Ok(lines) => match doc.to_bytes() {
            Ok(out) => {
                if let Err(e) = std::fs::write(&output, &out) {
                    eprintln!("Error: cannot write {}: {e}", output.display());
                    return ExitCode::from(1);
                }
                println!(
                    "{} -> {} ({} bytes)",
                    garment.display(),
                    output.display(),
                    out.len()
                );
                for line in lines {
                    println!("  {line}");
                }
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!(
                    "Error: the drawable did not save, and {} is unchanged.",
                    garment.display()
                );
                eprintln!("  {e}");
                ExitCode::from(1)
            }
        },
        Err(e) => {
            eprintln!(
                "Error: the underwear was not dropped and {} is unchanged.",
                garment.display()
            );
            eprintln!("  {e}");
            ExitCode::from(1)
        }
    }
}

/// `mesh unskin <garment.ydd> <output.ydd> [--entry N] [--marker NAMES]`: the skin taken out of an already grafted garment (to graft it again with other settings); prints `bounds U0,V0,U1,V1`.
fn unskin(args: &[String]) -> ExitCode {
    let flags = (|| {
        let parsed = crate::args::parse(args, &["--entry", "--marker", "--island"], &["--bounds"])?;
        let entry = number(&parsed, "--entry", 0usize, "--entry needs a number")?;
        let marker = parsed.value("--marker").unwrap_or(MARKER).to_string();
        let island = island_of(&parsed, "--island")?;
        let bounds_only = parsed.has("--bounds");
        Ok::<_, String>((parsed.positional, entry, marker, island, bounds_only))
    })();
    let (positional, entry, marker, island, bounds_only) = match flags {
        Ok(flags) => flags,
        Err(e) => return crate::usage_error(&e),
    };
    let positional: Vec<&str> = positional.iter().map(String::as_str).collect();
    let (garment, output) = match (positional[..].to_vec().as_slice(), bounds_only) {
        ([garment], true) => (*garment, ""),
        ([garment, output], false) => (*garment, *output),
        _ => {
            eprintln!("Error: mesh unskin needs a garment and an output path (or only a garment with --bounds)");
            return ExitCode::from(2);
        }
    };
    let (garment, output) = (PathBuf::from(garment), PathBuf::from(output));
    let bytes = match drawable_input(&garment) {
        Ok((ResourceType::Ydd, bytes)) => bytes,
        Ok(_) => {
            eprintln!("Error: mesh unskin reads .ydd, a ped component's dictionary");
            return ExitCode::from(2);
        }
        Err(code) => return code,
    };
    let mut doc = match PgDictionary::<GtaDrawable<Gen8>>::from_bytes(&bytes) {
        Ok(d) => d,
        Err(e) => return fail_to_read(&garment, e),
    };
    let held = doc.entries.len();
    let Some(drawable) = doc.entries.get_mut(entry).and_then(|e| e.as_deref_mut()) else {
        eprintln!("Error: the garment holds {held} entries and entry {entry} was asked for");
        return ExitCode::from(1);
    };
    match or_interchange::doctor::graft::unskin(&mut drawable.base, &marker, island) {
        Ok((b, _)) if bounds_only => {
            println!("bounds {},{},{},{}", b[0], b[1], b[2], b[3]);
            if b[4] >= 0.0 {
                println!("common {},{}", b[4], b[5]);
            }
            ExitCode::SUCCESS
        }
        Ok((b, lines)) => match doc.to_bytes() {
            Ok(out) => {
                if let Err(e) = std::fs::write(&output, &out) {
                    eprintln!("Error: cannot write {}: {e}", output.display());
                    return ExitCode::from(1);
                }
                println!(
                    "{} -> {} ({} bytes)",
                    garment.display(),
                    output.display(),
                    out.len()
                );
                for line in lines {
                    println!("  {line}");
                }
                println!("bounds {},{},{},{}", b[0], b[1], b[2], b[3]);
                if b[4] >= 0.0 {
                    println!("common {},{}", b[4], b[5]);
                }
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!(
                    "Error: the drawable did not save, and {} is unchanged.",
                    garment.display()
                );
                eprintln!("  {e}");
                ExitCode::from(1)
            }
        },
        Err(e) => {
            eprintln!(
                "Error: the skin was not taken out and {} is unchanged.",
                garment.display()
            );
            eprintln!("  {e}");
            ExitCode::from(1)
        }
    }
}

/// `mesh cutout <garment.ydd> <stock.ydd> <output.ydd> [--entry N] [--marker NAMES]`: the garment's own shaders drawn as cutouts, as the stock material of `stock` is.
fn cutout(args: &[String]) -> ExitCode {
    let flags = (|| {
        let parsed = crate::args::parse(args, &["--entry", "--marker"], &[])?;
        let entry = number(&parsed, "--entry", 0usize, "--entry needs a number")?;
        let marker = parsed.value("--marker").unwrap_or(MARKER).to_string();
        Ok::<_, String>((parsed.positional, entry, marker))
    })();
    let (positional, entry, marker) = match flags {
        Ok(flags) => flags,
        Err(e) => return crate::usage_error(&e),
    };
    let positional: Vec<&str> = positional.iter().map(String::as_str).collect();
    let [garment, stock, output] = positional[..] else {
        eprintln!("Error: mesh cutout needs a garment, a stock drawable and an output path");
        return ExitCode::from(2);
    };
    let (garment, stock, output) = (
        PathBuf::from(garment),
        PathBuf::from(stock),
        PathBuf::from(output),
    );
    let read = |p: &PathBuf| match drawable_input(p) {
        Ok((ResourceType::Ydd, bytes)) => Ok(bytes),
        Ok(_) => {
            eprintln!("Error: mesh cutout reads .ydd, a ped component's dictionary");
            Err(ExitCode::from(2))
        }
        Err(code) => Err(code),
    };
    let (garment_bytes, stock_bytes) = match (read(&garment), read(&stock)) {
        (Ok(a), Ok(b)) => (a, b),
        (Err(code), _) | (_, Err(code)) => return code,
    };
    let (mut doc, stock_doc) = match (
        PgDictionary::<GtaDrawable<Gen8>>::from_bytes(&garment_bytes),
        PgDictionary::<GtaDrawable<Gen8>>::from_bytes(&stock_bytes),
    ) {
        (Ok(a), Ok(b)) => (a, b),
        (Err(e), _) => return fail_to_read(&garment, e),
        (_, Err(e)) => return fail_to_read(&stock, e),
    };
    let held = doc.entries.len();
    let Some(drawable) = doc.entries.get_mut(entry).and_then(|e| e.as_deref_mut()) else {
        eprintln!("Error: the garment holds {held} entries and entry {entry} was asked for");
        return ExitCode::from(1);
    };
    let Some(stock_drawable) = stock_doc.entries.first().and_then(|e| e.as_deref()) else {
        eprintln!("Error: the stock drawable holds no entry");
        return ExitCode::from(1);
    };
    match or_interchange::doctor::graft::cutout(&mut drawable.base, &stock_drawable.base, &marker) {
        Ok(lines) => match doc.to_bytes() {
            Ok(out) => {
                if let Err(e) = std::fs::write(&output, &out) {
                    eprintln!("Error: cannot write {}: {e}", output.display());
                    return ExitCode::from(1);
                }
                println!(
                    "{} -> {} ({} bytes)",
                    garment.display(),
                    output.display(),
                    out.len()
                );
                for line in lines {
                    println!("  {line}");
                }
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!(
                    "Error: the drawable did not save, and {} is unchanged.",
                    garment.display()
                );
                eprintln!("  {e}");
                ExitCode::from(1)
            }
        },
        Err(e) => {
            eprintln!(
                "Error: the garment was not made a cutout and {} is unchanged.",
                garment.display()
            );
            eprintln!("  {e}");
            ExitCode::from(1)
        }
    }
}

/// `mesh graft`: the skin geometries of a donor legs drawable moved into a garment (`or_interchange::doctor::graft`).
fn graft(args: &[String]) -> ExitCode {
    let parsed = match crate::args::parse(
        args,
        &[
            "--entry",
            "--donor-entry",
            "--prefix",
            "--marker",
            "--skin-uv",
            "--target-uv",
            "--texture",
            "--hide-island",
            "--margin",
            "--unskin",
        ],
        &["--help|-h", "--all", "--tuck"],
    ) {
        Ok(parsed) => parsed,
        Err(e) => return crate::usage_error(&e),
    };
    if parsed.has("--help") {
        print_usage();
        return ExitCode::SUCCESS;
    }
    let numbers = (|| {
        let margin = match parsed.value("--margin") {
            Some(v) => Some(
                v.parse::<f32>()
                    .map_err(|_| "--margin needs a number of metres")?,
            ),
            None => None,
        };
        Ok::<_, String>((
            number(&parsed, "--entry", 0usize, "--entry needs a number")?,
            number(
                &parsed,
                "--donor-entry",
                0usize,
                "--donor-entry needs a number",
            )?,
            margin,
            island_of(&parsed, "--hide-island")?,
            four_of(&parsed, "--skin-uv")?,
            four_of(&parsed, "--target-uv")?,
        ))
    })();
    let (entry, donor_entry, margin, hide_island, skin_uv, target_uv) = match numbers {
        Ok(numbers) => numbers,
        Err(e) => return crate::usage_error(&e),
    };
    let prefix = match parsed.value("--prefix") {
        _ if parsed.has("--all") => String::new(),
        prefix => prefix.unwrap_or("mp_fm_skin").to_string(),
    };
    let marker = parsed.value("--marker").map(String::from);
    let unskin_marker = parsed.value("--unskin").map(String::from);
    let tuck = parsed.has("--tuck");
    let texture_files: Vec<(PathBuf, Option<String>)> = (parsed.values("--texture"))
        .map(|value| match value.rsplit_once('=') {
            Some((file, name)) => (PathBuf::from(file), Some(name.to_string())),
            None => (PathBuf::from(value), None),
        })
        .collect();
    let positional: Vec<&str> = parsed.positional.iter().map(String::as_str).collect();
    let [garment, donor, output] = positional[..] else {
        eprintln!("Error: mesh graft needs a garment, a donor and an output path");
        return ExitCode::from(2);
    };
    let (garment, donor, output) = (
        PathBuf::from(garment),
        PathBuf::from(donor),
        PathBuf::from(output),
    );
    let read = |path: &Path| match drawable_input(path) {
        Ok((ResourceType::Ydd, bytes)) => Ok(bytes),
        Ok(_) => {
            eprintln!("Error: mesh graft reads .ydd, a ped component's dictionary");
            Err(ExitCode::from(2))
        }
        Err(code) => Err(code),
    };
    let (garment_bytes, donor_bytes) = match (read(&garment), read(&donor)) {
        (Ok(a), Ok(b)) => (a, b),
        (Err(code), _) | (_, Err(code)) => return code,
    };
    let (mut garment_doc, mut donor_doc) = match (
        PgDictionary::<GtaDrawable<Gen8>>::from_bytes(&garment_bytes),
        PgDictionary::<GtaDrawable<Gen8>>::from_bytes(&donor_bytes),
    ) {
        (Ok(a), Ok(b)) => (a, b),
        (Err(e), _) => return fail_to_read(&garment, e),
        (_, Err(e)) => return fail_to_read(&donor, e),
    };
    let held = garment_doc.entries.len();
    let Some(into) = garment_doc
        .entries
        .get_mut(entry)
        .and_then(|e| e.as_deref_mut())
    else {
        eprintln!("Error: the garment holds {held} entries and entry {entry} was asked for");
        return ExitCode::from(1);
    };
    let held = donor_doc.entries.len();
    let Some(from) = donor_doc
        .entries
        .get_mut(donor_entry)
        .and_then(|e| e.as_deref_mut())
    else {
        eprintln!("Error: the donor holds {held} entries and entry {donor_entry} was asked for");
        return ExitCode::from(1);
    };
    let mut textures = Vec::new();
    for (file, rename) in &texture_files {
        let bytes = match std::fs::read(file) {
            Ok(bytes) => bytes,
            Err(e) => {
                eprintln!("Error: cannot read {}: {e}", file.display());
                return ExitCode::from(1);
            }
        };
        match PgDictionary::<or_io::gta5::gen8::GrcTexture>::from_bytes(&bytes) {
            Ok(dictionary) => {
                for mut texture in dictionary.entries.into_iter().flatten().map(|t| *t) {
                    if let Some(name) = rename {
                        texture.name = name.clone();
                    }
                    textures.push(texture);
                }
            }
            Err(e) => return fail_to_read(file, e),
        }
    }
    let options = or_interchange::doctor::graft::GraftOptions {
        prefix: &prefix,
        marker: marker.as_deref(),
        skin_uv,
        target_uv,
        textures,
        tuck,
        hide_island,
        margin,
    };
    if let Some(marker) = &unskin_marker {
        if let Err(e) = or_interchange::doctor::graft::unskin(&mut into.base, marker, None) {
            eprintln!(
                "Error: the old skin was not taken out and {} is unchanged.",
                garment.display()
            );
            eprintln!("  {e}");
            return ExitCode::from(1);
        }
    }
    match or_interchange::doctor::graft::graft_skin(&mut into.base, &mut from.base, &options) {
        Ok(report) => match garment_doc.to_bytes() {
            Ok(bytes) => {
                if let Err(e) = std::fs::write(&output, &bytes) {
                    eprintln!("Error: cannot write {}: {e}", output.display());
                    return ExitCode::from(1);
                }
                println!(
                    "{} + {} -> {} ({} bytes)",
                    garment.display(),
                    donor.display(),
                    output.display(),
                    bytes.len()
                );
                for line in report.lines() {
                    println!("  {line}");
                }
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!(
                    "Error: the grafted drawable did not save, and {} is unchanged.",
                    garment.display()
                );
                eprintln!("  {e}");
                ExitCode::from(1)
            }
        },
        Err(e) => {
            eprintln!(
                "Error: the graft was refused and {} is unchanged.",
                garment.display()
            );
            eprintln!("  {e}");
            ExitCode::from(1)
        }
    }
}

fn drawable_input(path: &Path) -> std::result::Result<(ResourceType, Vec<u8>), ExitCode> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) => {
            eprintln!("Error: cannot read {}: {e}", path.display());
            return Err(ExitCode::from(1));
        }
    };
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    let Some(resource) = drawable_type(&ext) else {
        eprintln!("Error: mesh interchange does not read '.{ext}'");
        return Err(ExitCode::from(2));
    };
    Ok((resource, bytes))
}

/// What `mesh import` was asked for.
struct ImportArgs {
    input: PathBuf,
    mesh: PathBuf,
    output: PathBuf,
    entry: usize,
    options: ImportOptions,
}

/// The arguments of `mesh import` as it reads them, `None` when they ask for its usage; an `Err` is a usage error.
fn import_args(args: &[String]) -> Result<Option<ImportArgs>, String> {
    let parsed = crate::args::parse(
        args,
        &["--entry"],
        &["--help|-h", "--fill-missing", "--keep-skinning"],
    )?;
    if parsed.has("--help") {
        return Ok(None);
    }
    let entry = number(&parsed, "--entry", 0usize, "--entry needs a number")?;
    let options = ImportOptions {
        fill_missing: parsed.has("--fill-missing"),
        keep_skinning: parsed.has("--keep-skinning"),
    };
    let positional: Vec<&str> = parsed.positional.iter().map(String::as_str).collect();

    let [input, mesh, output] = positional[..] else {
        return Err("mesh import needs a drawable, a mesh and an output path".into());
    };
    Ok(Some(ImportArgs {
        input: PathBuf::from(input),
        mesh: PathBuf::from(mesh),
        output: PathBuf::from(output),
        entry,
        options,
    }))
}

fn import(args: &[String]) -> ExitCode {
    let ImportArgs {
        input,
        mesh,
        output,
        entry,
        options,
    } = match asked_or_exit(import_args(args)) {
        Ok(asked) => asked,
        Err(code) => return code,
    };

    let original = match drawable_input(&input) {
        Ok((_, bytes)) => bytes,
        Err(code) => return code,
    };
    let source = match std::fs::read(&mesh) {
        Ok(bytes) => bytes,
        Err(e) => {
            eprintln!("Error: cannot read {}: {e}", mesh.display());
            return ExitCode::from(1);
        }
    };

    // ⚠ A binary FBX 7.1 or later is converted on the way in: its axes and unit are carried to the
    // drawable's, and what it held that a drawable has no place for is printed after the report.
    let read = if mesh
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("fbx"))
    {
        or_interchange::fbx::load(&source)
    } else {
        or_interchange::gltf::read::load(&mesh, &source)
    };
    let scene = match read {
        Ok(scene) => scene,
        Err(e) => {
            eprintln!("Error: {} is not a mesh this can read: {e}", mesh.display());
            return ExitCode::from(1);
        }
    };

    let name = input.display().to_string();
    match replace_mesh(&name, &original, entry, &scene, &options) {
        Ok((bytes, report)) => {
            if let Err(e) = std::fs::write(&output, &bytes) {
                eprintln!("Error: cannot write {}: {e}", output.display());
                return ExitCode::from(1);
            }
            println!(
                "{} + {} -> {} ({} bytes)",
                input.display(),
                mesh.display(),
                output.display(),
                bytes.len()
            );
            for line in report.lines() {
                println!("  {line}");
            }
            for held in &scene.dropped {
                println!("  not carried: {held}");
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            // The input is named as untouched, so the user knows their file
            // did not change.
            eprintln!(
                "Error: the import was refused and {} is unchanged.",
                input.display()
            );
            eprintln!("  {e}");
            ExitCode::from(1)
        }
    }
}

/// What channels each geometry declares, which is what an import must supply.
fn channels(args: &[String]) -> ExitCode {
    let [input] = args else {
        eprintln!("Error: mesh channels needs one drawable path");
        return ExitCode::from(2);
    };
    let input = PathBuf::from(input);
    let (resource, bytes) = match drawable_input(&input) {
        Ok(pair) => pair,
        Err(code) => return code,
    };

    let described = match or_io::gta5::formats::target_of_path(&input, &bytes) {
        Generation::Gen9 => channel_lines::<Gen9>(resource, &bytes),
        _ => channel_lines::<Gen8>(resource, &bytes),
    };
    match described {
        Ok(lines) => {
            for line in lines {
                println!("{line}");
            }
            ExitCode::SUCCESS
        }
        Err(e) => fail_to_read(&input, e),
    }
}

/// Each drawable's label, then its geometries' channel sets indented under it.
fn channel_lines<T: DrawableTarget>(
    resource: ResourceType,
    bytes: &[u8],
) -> Result<Vec<String>, or_io::error::Error>
where
    GtaDrawable<T>: File,
    PgDictionary<GtaDrawable<T>>: File,
    GtaFragType<T>: File,
{
    let drawables: Vec<(String, RmcDrawable<T>)> = match resource {
        ResourceType::Ydr => vec![(
            "the drawable".to_string(),
            GtaDrawable::<T>::from_bytes(bytes)?.base,
        )],
        ResourceType::Ydd => PgDictionary::<GtaDrawable<T>>::from_bytes(bytes)?
            .entries
            .into_iter()
            .enumerate()
            .filter_map(|(i, e)| Some((format!("entry {i}"), e?.base)))
            .collect(),
        _ => {
            let frag = GtaFragType::<T>::from_bytes(bytes)?.base;
            let mut out = Vec::new();
            if let Some(common) = frag.common_drawable {
                out.push(("drawable 0 (common)".to_string(), common.base));
            }
            for (i, d) in frag.extra_drawables.into_iter().enumerate() {
                out.push((format!("drawable {}", i + 1), d.base));
            }
            out
        }
    };

    let mut lines = Vec::new();
    for (label, drawable) in &drawables {
        lines.push(format!("{label}:"));
        for line in or_interchange::import::describe_channels(drawable) {
            lines.push(format!("  {line}"));
        }
    }
    Ok(lines)
}

fn fail_to_read(path: &Path, error: impl std::fmt::Display) -> ExitCode {
    eprintln!("Error: cannot read {}: {error}", path.display());
    ExitCode::from(1)
}

/// Whether a geometry's index run groups into triangles, by its own counts.
///
/// ⚠ Not `primitive_type`: `GrmPrimitiveType` was once numbered one out and
/// read every shipped geometry as `LineStrip`, and a reader that trusted it
/// exported nothing.
fn is_triangle_list(geometry: &GrmGeometry<Gen8>) -> bool {
    let indices = geometry.index_buffer.indices.len();
    let primitives = geometry.primitive_count() as usize;
    if primitives > 0 {
        return indices == primitives * 3;
    }
    indices.is_multiple_of(3)
}

/// The engine's name for a `primitive_type` byte; `None` for a value it never defined.
fn primitive_name(kind: u8) -> Option<&'static str> {
    const NAMES: [&str; 7] = [
        "Points",
        "Lines",
        "LineStrip",
        "Tris",
        "TriStrip",
        "TriFan",
        "QuadList",
    ];
    NAMES.get(usize::from(kind)).copied()
}

/// Whether a geometry skins against a palette.
fn is_skinned(geometry: &GrmGeometry<Gen8>) -> bool {
    !geometry.matrix_palette.is_empty()
}

/// What a whole install says about the things an exporter must commit to.
///
/// ⚠ **Every field is a counter or a bounded map**, so peak memory is one
/// resource's parse. A `Vec` of per-file notes is how a census turns into a
/// process holding tens of gigabytes at the end of a 300,000-file install.
#[derive(Default)]
struct Census {
    files: usize,
    files_read: usize,
    refused: usize,
    drawables: usize,
    /// Enhanced drawables walked for the coherence half alone.
    ///
    /// ⚠ The channel, winding and export-drop figures above are Legacy's:
    /// `VertexBufferLike` exposes one channel generically and those questions
    /// need five. Only the candidate refusals are generic.
    gen9_drawables: usize,
    geometries: usize,
    /// At most `PRIMITIVE_TYPES` wide — a `u8`'s whole range, so bounded.
    primitive_types: BTreeMap<u8, usize>,
    /// Geometries whose index run is exactly `primitive_count * 3`, which is
    /// what says a triangle list whatever `primitive_type` is numbered.
    index_run_is_three_per_primitive: usize,
    /// Nine fixed keys.
    channels: BTreeMap<&'static str, usize>,
    /// Triangles whose winding and whose stored normals agree on which side
    /// is the front, by the right-hand rule glTF specifies.
    winding_agree: u64,
    winding_disagree: u64,
    /// A triangle too thin for its geometric normal to have a reliable sign.
    winding_degenerate: u64,
    geometries_with_normals: usize,
    largest_vertex_run: usize,
    geometries_over_u16: usize,
    /// The limit, once the walk has stopped on it rather than run out of
    /// files. ⚠ A census that truncates silently prints a quotable figure
    /// that is wrong about the install it names.
    stopped_at: Option<usize>,
    geometries_without_positions: usize,
    geometries_not_triangles: usize,
    skinned_geometries: usize,
    drawables_skinned_without_a_skeleton: usize,
    normals_without_length: u64,
    tangents_without_length: u64,
    influences_outside_the_palette: u64,
    indices_out_of_range: u64,
    /// One counter per candidate refusal, so a check becomes an error only
    /// where shipped files agree it should. Ten fixed keys.
    defects: BTreeMap<MeshDefect, u64>,
    /// The first few, so a non-zero count can be looked at rather than only
    /// wondered about. Capped.
    defect_examples: Vec<String>,
}

/// How many defect sites the census spells.
const DEFECT_EXAMPLES: usize = 12;

impl Census {
    fn drawable(&mut self, drawable: &RmcDrawable<Gen8>) {
        self.drawables += 1;
        let has_skeleton = drawable.skeleton.is_some();
        let mut any_skinned = false;
        // ⚠ A container that shares the first level is that level, not a second.
        let container = match &drawable.container {
            Shared::Own(Some(lod)) => Some(&**lod),
            _ => None,
        };
        for lod in drawable
            .lod_group
            .lods
            .iter()
            .map(|l| &**l)
            .chain(container)
        {
            for model in &lod.models {
                for geometry in &model.geometries {
                    any_skinned |= is_skinned(geometry);
                    self.geometry(geometry);
                }
            }
        }
        if any_skinned && !has_skeleton {
            self.drawables_skinned_without_a_skeleton += 1;
        }
    }

    /// Every drawable a file holds, read where the bytes say, for the candidate refusals.
    fn coherence(&mut self, resource: ResourceType, target: Generation, bytes: &[u8]) {
        use or_io::container::resource::{ResourceEnvelope, Rsc7};
        let Ok(opened) = Rsc7::open(bytes) else {
            return;
        };
        let aligned = or_io::decl::Aligned::from_bytes(&opened.data);
        let image = or_io::desc::Image::new(aligned.bytes(), opened.virtual_size as usize);
        match target {
            Generation::Gen9 => self.defects_in::<or_io::decl::Gen9>(resource, image),
            _ => self.defects_in::<or_io::decl::Gen8>(resource, image),
        }
    }

    fn defects_in<T: DrawableTarget>(
        &mut self,
        resource: ResourceType,
        image: or_io::desc::Image<'_>,
    ) {
        use or_io::decl::{Raw, View};
        let drawables = match resource {
            ResourceType::Ydr => {
                View::<Raw<GtaDrawable<T>>>::at_offset(image, 0).map(|d| vec![d.base()])
            }
            ResourceType::Ydd => View::<Raw<PgDictionary<GtaDrawable<T>>>>::at_offset(image, 0)
                .and_then(|dict| {
                    let entries = dict.entries()?;
                    let mut out = Vec::new();
                    for i in 0..entries.len() {
                        out.extend(entries.follow(i)?.map(|d| d.base()));
                    }
                    Ok(out)
                }),
            ResourceType::Yft => or_io::gta5::fragment::drawables::<T>(image, 0),
            _ => Ok(Vec::new()),
        };
        let examples = &mut self.defect_examples;
        let counters = &mut self.defects;
        let mut seen = Vec::new();
        for drawable in drawables.unwrap_or_default() {
            // ⚠ A fragment's cloth points at its common drawable: one drawable, counted once.
            if seen.contains(&View::offset(&drawable)) {
                continue;
            }
            seen.push(View::offset(&drawable));
            let _ = each_defect(&drawable, &mut |found| {
                *counters.entry(found.defect).or_default() += 1;
                if examples.len() < DEFECT_EXAMPLES {
                    examples.push(found.to_string());
                }
            });
        }
    }

    fn geometry(&mut self, geometry: &GrmGeometry<Gen8>) {
        self.geometries += 1;
        *self
            .primitive_types
            .entry(geometry.primitive_type)
            .or_default() += 1;
        if is_triangle_list(geometry) {
            self.index_run_is_three_per_primitive += 1;
        }

        let Some(reader) = VertexReader::new(&*geometry.vertex_buffer) else {
            return;
        };
        let layout = *reader.layout();
        for (label, channel) in [
            ("position", GrcFvfChannel::Position),
            ("normal", GrcFvfChannel::Normal),
            ("tangent0", GrcFvfChannel::Tangent0),
            ("tex0", GrcFvfChannel::Tex0),
            ("tex1", GrcFvfChannel::Tex1),
            ("diffuse", GrcFvfChannel::Diffuse),
            ("specular", GrcFvfChannel::Specular),
            ("weight", GrcFvfChannel::Weight),
            ("binding", GrcFvfChannel::Binding),
        ] {
            if layout.has(channel) {
                *self.channels.entry(label).or_default() += 1;
            }
        }

        let count = reader.count();
        self.largest_vertex_run = self.largest_vertex_run.max(count);
        if count > usize::from(u16::MAX) {
            self.geometries_over_u16 += 1;
        }
        if !layout.has(GrcFvfChannel::Position) {
            self.geometries_without_positions += 1;
        }
        if !is_triangle_list(geometry) {
            self.geometries_not_triangles += 1;
        }
        if is_skinned(geometry) {
            self.skinned_geometries += 1;
            for vertex in 0..count {
                let weights = channel_lanes(&reader, GrcFvfChannel::Weight, vertex);
                let slots = channel_lanes(&reader, GrcFvfChannel::Binding, vertex);
                for lane in 0..4 {
                    if weights[lane] != 0
                        && geometry
                            .matrix_palette
                            .get(usize::from(slots[lane]))
                            .is_none()
                    {
                        self.influences_outside_the_palette += 1;
                    }
                }
            }
        }
        for (channel, counter) in [
            (GrcFvfChannel::Normal, true),
            (GrcFvfChannel::Tangent0, false),
        ] {
            if !layout.has(channel) {
                continue;
            }
            let without = (0..count)
                .filter(|&v| {
                    let d = reader.get(channel, v).unwrap_or_default();
                    d[0] * d[0] + d[1] * d[1] + d[2] * d[2] < 1e-18
                })
                .count() as u64;
            if counter {
                self.normals_without_length += without;
            } else {
                self.tangents_without_length += without;
            }
        }

        if !layout.has(GrcFvfChannel::Position) || !layout.has(GrcFvfChannel::Normal) {
            return;
        }
        let indices = &geometry.index_buffer.indices;
        if !is_triangle_list(geometry) {
            return;
        }
        self.geometries_with_normals += 1;

        for triangle in indices.as_chunks::<3>().0 {
            let corners: Option<Vec<[f32; 4]>> = triangle
                .iter()
                .map(|&i| {
                    if usize::from(i) < count {
                        reader.get(GrcFvfChannel::Position, usize::from(i))
                    } else {
                        None
                    }
                })
                .collect();
            let Some(corners) = corners else {
                self.indices_out_of_range += 1;
                continue;
            };
            let edge1 = sub(corners[1], corners[0]);
            let edge2 = sub(corners[2], corners[0]);
            let face = cross(edge1, edge2);
            let scale = length(face);
            if scale < 1e-12 {
                self.winding_degenerate += 1;
                continue;
            }
            let mut stored = [0.0f32; 3];
            for &i in triangle {
                let Some(normal) = reader.get(GrcFvfChannel::Normal, usize::from(i)) else {
                    continue;
                };
                for axis in 0..3 {
                    stored[axis] += normal[axis];
                }
            }
            if length(stored) < 1e-6 {
                self.winding_degenerate += 1;
                continue;
            }
            if dot(face, stored) > 0.0 {
                self.winding_agree += 1;
            } else {
                self.winding_disagree += 1;
            }
        }
    }
}

fn sub(a: [f32; 4], b: [f32; 4]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn length(a: [f32; 3]) -> f32 {
    dot(a, a).sqrt()
}

/// How many files a census reads when nothing says otherwise.
///
/// ⚠ An unbounded walk of a retail install is 300,000-odd files; `--limit 0`
/// means every file, so asking for the whole install is a decision.
const DEFAULT_LIMIT: usize = 20_000;

fn census(args: &[String]) -> ExitCode {
    let parsed = match crate::args::parse(
        args,
        &["--game", "--keys", "--dir", "--limit"],
        &["--help|-h"],
    ) {
        Ok(parsed) => parsed,
        Err(e) => return crate::usage_error(&e),
    };
    if parsed.has("--help") {
        print_usage();
        return ExitCode::SUCCESS;
    }
    if let Some(other) = parsed.positional.first() {
        return crate::usage_error(&format!("unknown option '{other}'"));
    }
    let game = parsed.value("--game").map(PathBuf::from);
    let keys = parsed.value("--keys").map(PathBuf::from);
    let dir = parsed.value("--dir").map(PathBuf::from);
    let limit = match number(&parsed, "--limit", DEFAULT_LIMIT, "--limit needs a number") {
        Ok(0) => usize::MAX,
        Ok(n) => n,
        Err(e) => return crate::usage_error(&e),
    };

    if let Some(dir) = dir {
        eprintln!(
            "openrage-cli: reading loose drawables under {} ...",
            dir.display()
        );
        let census = survey_directory(&dir, limit);
        print!("{}", report(&census));
        return ExitCode::SUCCESS;
    }

    let game_root = match resolve_game_root(game) {
        Ok(root) => root,
        Err(message) => {
            eprintln!("Error: {message}");
            return ExitCode::from(2);
        }
    };
    let resolved = resolve_crypto(&game_root, keys.as_deref());
    let mut warnings = resolved.notes;
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let cancel = Arc::clone(&cancel);
        let _ = super::jobs::install_stop_handler(move || cancel.store(true, Ordering::Relaxed));
    }

    eprintln!(
        "openrage-cli: walking drawables under {} ...",
        game_root.display()
    );
    let census = survey(&game_root, resolved.provider, limit, &cancel, &mut warnings);
    for warning in &warnings {
        eprintln!("note: {warning}");
    }
    print!("{}", report(&census));
    ExitCode::SUCCESS
}

/// A directory of loose drawables, one file resident at a time.
///
/// Reads with `read_dir` rather than collecting a file list: the walk only
/// ever needs the entry it is on.
fn survey_directory(dir: &Path, limit: usize) -> Census {
    let mut census = Census::default();
    let Ok(entries) = std::fs::read_dir(dir) else {
        eprintln!("Error: cannot read {}", dir.display());
        return census;
    };
    for entry in entries.flatten() {
        if census.files >= limit {
            census.stopped_at = Some(limit);
            break;
        }
        let path = entry.path();
        let Some(ext) = path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
        else {
            continue;
        };
        let Some(resource) = drawable_type(&ext) else {
            continue;
        };
        census.files += 1;
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        if or_io::gta5::formats::target_of_path(&path, &bytes) == Generation::Gen9 {
            if harvest_gen9(&mut census, resource, &bytes) {
                census.files_read += 1;
            } else {
                census.refused += 1;
            }
            continue;
        }
        if harvest(&mut census, resource, &bytes) {
            census.files_read += 1;
        } else {
            census.refused += 1;
        }
    }
    census
}

fn survey(
    game_root: &Path,
    provider: Arc<dyn RpfCryptoProvider>,
    limit: usize,
    cancel: &AtomicBool,
    warnings: &mut Vec<String>,
) -> Census {
    let mut census = Census::default();
    let _ = crawl::crawl(game_root, provider, warnings, &mut |found| {
        if cancel.load(Ordering::Relaxed) {
            return ControlFlow::Break(());
        }
        if census.files >= limit {
            census.stopped_at = Some(limit);
            return ControlFlow::Break(());
        }
        let Some(ext) = found
            .leaf
            .rsplit_once('.')
            .map(|(_, e)| e.to_ascii_lowercase())
        else {
            return ControlFlow::Continue(());
        };
        let Some(resource) = drawable_type(&ext) else {
            return ControlFlow::Continue(());
        };
        census.files += 1;
        let Ok(bytes) = found.read() else {
            return ControlFlow::Continue(());
        };
        let path = PathBuf::from(found.path);
        if or_io::gta5::formats::target_of_path(&path, &bytes) == Generation::Gen9 {
            return ControlFlow::Continue(());
        }
        if harvest(&mut census, resource, &bytes) {
            census.files_read += 1;
        } else {
            census.refused += 1;
        }
        ControlFlow::Continue(())
    });
    census
}

/// An Enhanced drawable, for the candidate refusals only.
///
/// ⚠ Nothing from this reaches the channel, winding or export-drop figures:
/// those are Legacy facts, and a Gen8 walk must not report on a Gen9 file.
fn harvest_gen9(census: &mut Census, resource: ResourceType, bytes: &[u8]) -> bool {
    let read = match resource {
        ResourceType::Ydr => match GtaDrawable::<Gen9>::from_bytes(bytes) {
            Ok(_) => {
                census.gen9_drawables += 1;
                true
            }
            Err(_) => false,
        },
        ResourceType::Ydd => match PgDictionary::<GtaDrawable<Gen9>>::from_bytes(bytes) {
            Ok(dict) => {
                census.gen9_drawables += dict.entries.iter().flatten().count();
                true
            }
            Err(_) => false,
        },
        ResourceType::Yft => match GtaFragType::<Gen9>::from_bytes(bytes) {
            Ok(frag) => {
                census.gen9_drawables += frag.drawables().len();
                true
            }
            Err(_) => false,
        },
        _ => false,
    };
    if read {
        census.coherence(resource, Generation::Gen9, bytes);
    }
    read
}

/// One file's drawables, counted and dropped.
///
/// ⚠ **Nothing survives this function but numbers.** A per-file
/// [`Scene`](or_interchange::Scene) holds every position, normal, UV and
/// weight of every LOD of every entry, and a `.ydd` of eleven ped components
/// is tens of megabytes of that.
fn harvest(census: &mut Census, resource: ResourceType, bytes: &[u8]) -> bool {
    let read = match resource {
        ResourceType::Ydr => match GtaDrawable::<Gen8>::from_bytes(bytes) {
            Ok(drawable) => {
                census.drawable(&drawable);
                true
            }
            Err(_) => false,
        },
        ResourceType::Ydd => match PgDictionary::<GtaDrawable>::from_bytes(bytes) {
            Ok(dict) => {
                for entry in dict.entries.iter().flatten() {
                    census.drawable(entry);
                }
                true
            }
            Err(_) => false,
        },
        ResourceType::Yft => match GtaFragType::<Gen8>::from_bytes(bytes) {
            Ok(frag) => {
                for drawable in fragment_drawables(&frag) {
                    census.drawable(drawable);
                }
                true
            }
            Err(_) => false,
        },
        _ => false,
    };
    if read {
        census.coherence(resource, Generation::Gen8, bytes);
    }
    read
}

fn report(census: &Census) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "files {} read {} refused {}   Legacy drawables {}   Enhanced drawables {}   \
         geometries {}\n\n",
        census.files,
        census.files_read,
        census.refused,
        census.drawables,
        census.gen9_drawables,
        census.geometries,
    ));

    out.push_str("primitive_type, as the raw byte and as the engine names it\n");
    for (kind, count) in &census.primitive_types {
        out.push_str(&format!(
            "  {kind:<3} read as {:<10} {count:>10}  {:>6.2}%\n",
            primitive_name(*kind).unwrap_or("(unnamed)"),
            percent(*count, census.geometries)
        ));
    }
    out.push_str(&format!(
        "  index run is primitive_count * 3: {:>10}  {:>6.2}%\n",
        census.index_run_is_three_per_primitive,
        percent(census.index_run_is_three_per_primitive, census.geometries)
    ));

    out.push_str("\nchannel presence, over geometries\n");
    for (label, count) in &census.channels {
        out.push_str(&format!(
            "  {label:<12} {count:>10}  {:>6.2}%\n",
            percent(*count, census.geometries)
        ));
    }

    let decided = census.winding_agree + census.winding_disagree;
    out.push_str(&format!(
        "\nwinding, against the stored normals, over {decided} triangles \
         in {} geometries\n  \
         right-hand rule agrees {:>12}  {:>6.2}%\n  \
         disagrees              {:>12}  {:>6.2}%\n  \
         too thin to say        {:>12}\n",
        census.geometries_with_normals,
        census.winding_agree,
        percent64(census.winding_agree, decided),
        census.winding_disagree,
        percent64(census.winding_disagree, decided),
        census.winding_degenerate,
    ));

    out.push_str(&format!(
        "\nlargest vertex run {}   geometries past 65,535 vertices {}\n",
        census.largest_vertex_run, census.geometries_over_u16,
    ));

    out.push_str(&format!(
        "\nwhat an export has to handle\n  \
         geometries with no position channel  {:>12}\n  \
         geometries that are not a tri list   {:>12}\n  \
         triangles indexing past the run      {:>12}\n  \
         skinned geometries                   {:>12}\n  \
         influences off the palette           {:>12}\n  \
         drawables skinned with no skeleton   {:>12}\n  \
         normals with no length               {:>12}\n  \
         tangents with no length              {:>12}\n",
        census.geometries_without_positions,
        census.geometries_not_triangles,
        census.indices_out_of_range,
        census.skinned_geometries,
        census.influences_outside_the_palette,
        census.drawables_skinned_without_a_skeleton,
        census.normals_without_length,
        census.tangents_without_length,
    ));
    out.push_str(
        "\ncandidate refusals, over both targets' drawables, before any becomes an error\n",
    );
    for defect in MeshDefect::ALL {
        let count = census.defects.get(&defect).copied().unwrap_or(0);
        out.push_str(&format!(
            "  {:<42} {count:>12}{}\n",
            defect.label(),
            if count == 0 { "  safe to refuse" } else { "" }
        ));
    }
    for example in &census.defect_examples {
        out.push_str(&format!("    e.g. {example}\n"));
    }

    if let Some(limit) = census.stopped_at {
        out.push_str(&format!(
            "\n⚠ TRUNCATED: the walk stopped at the {limit}-file limit, so every figure \
             above is about those {limit} files and not about the whole of what was \
             pointed at. Raise it with --limit N, or say --limit 0 for all of them.\n"
        ));
    }
    out
}

fn percent(part: usize, whole: usize) -> f64 {
    if whole == 0 {
        0.0
    } else {
        100.0 * part as f64 / whole as f64
    }
}

fn percent64(part: u64, whole: u64) -> f64 {
    if whole == 0 {
        0.0
    } else {
        100.0 * part as f64 / whole as f64
    }
}
