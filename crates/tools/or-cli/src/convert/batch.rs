use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use serde_json::json;

use or_io::gta5::data::distant_lights::DistantLights;
use or_io::gta5::data::nav_precalc::NavPrecalc;
use or_io::gta5::data::water::CWaterData;
use or_io::gta5::data::water_height::WaterMap;
use or_io::gta5::data::world_blanket::WorldBlanket;
use or_io::gta5::pose_db::PoseMatcherDatabase;
use or_io::gta5::File;
use or_io::height_map::HeightMap;
use or_io::mrf::MvNetworkDef;

use super::verify::verify;
use super::{no_writer, print_json_doc, resave, resave_dat_table, Subject};

pub(super) fn cmd_batch(args: &[&String], json: bool) -> ExitCode {
    let mut dir: Option<&str> = None;
    let mut exts: Vec<String> = Vec::new();
    let mut out_dir: Option<&str> = None;

    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if let Some(list) = a.strip_prefix("--ext=") {
            exts = list
                .split(',')
                .map(|e| e.trim().trim_start_matches('.').to_ascii_lowercase())
                .filter(|e| !e.is_empty())
                .collect();
        } else if a == "--out" {
            i += 1;
            match args.get(i) {
                Some(v) => out_dir = Some(v.as_str()),
                None => {
                    eprintln!("Error: --out needs a directory");
                    return ExitCode::from(2);
                }
            }
        } else if a.starts_with("--") {
            eprintln!("Error: unknown option {a}");
            return ExitCode::from(2);
        } else if dir.is_none() {
            dir = Some(a);
        } else {
            eprintln!("Error: unexpected argument {a}");
            return ExitCode::from(2);
        }
        i += 1;
    }

    let Some(dir) = dir else {
        eprintln!("Error: Missing directory argument");
        eprintln!("Usage: openrage-cli convert batch <dir> [--ext=a,b] [--out <dir>] [--json]");
        return ExitCode::from(2);
    };

    let mut files = Vec::new();
    if let Err(e) = collect_convertible(Path::new(dir), &exts, &mut files) {
        eprintln!("Error: {e}");
        return ExitCode::from(1);
    }
    files.sort();

    if let Some(out) = out_dir {
        if let Err(e) = fs::create_dir_all(out) {
            eprintln!("Error: create {out}: {e}");
            return ExitCode::from(1);
        }
    }

    let mut results = Vec::new();
    let mut passed = 0usize;
    let mut failed = 0usize;
    let mut total_in = 0u64;
    let mut total_out = 0u64;

    for path in &files {
        let name = path.display().to_string();
        let rt = match Subject::from_extension(path) {
            Some(rt) => rt,
            None => continue,
        };
        let outcome = roundtrip_one(rt, path, out_dir);
        match outcome {
            Ok((in_len, out_len)) => {
                passed += 1;
                total_in += in_len as u64;
                total_out += out_len as u64;
                let delta = (out_len as f64 - in_len as f64) / in_len.max(1) as f64 * 100.0;
                if json {
                    results.push(json!({
                        "file": name, "ok": true, "type": rt.name(),
                        "inBytes": in_len, "outBytes": out_len, "deltaPct": delta,
                    }));
                } else {
                    println!("  PASS  {name}  {in_len} -> {out_len} ({delta:+.1}%)");
                }
            }
            Err(e) => {
                failed += 1;
                if json {
                    results
                        .push(json!({ "file": name, "ok": false, "type": rt.name(), "error": e }));
                } else {
                    println!("  FAIL  {name}: {e}");
                }
            }
        }
    }

    if json {
        let delta = if total_in > 0 {
            (total_out as f64 - total_in as f64) / total_in as f64 * 100.0
        } else {
            0.0
        };
        print_json_doc(&json!({
            "directory": dir,
            "total": files.len(),
            "passed": passed,
            "failed": failed,
            "inBytes": total_in,
            "outBytes": total_out,
            "deltaPct": delta,
            "results": results,
        }));
    } else {
        println!();
        println!("{} file(s): {passed} passed, {failed} failed", files.len());
        if total_in > 0 {
            let delta = (total_out as f64 - total_in as f64) / total_in as f64 * 100.0;
            println!("Aggregate size: {total_in} -> {total_out} bytes ({delta:+.1}%)");
        }
    }

    if failed > 0 {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

fn collect_convertible(dir: &Path, exts: &[String], out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("read_dir {}: {}", dir.display(), e))?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_convertible(&path, exts, out)?;
            continue;
        }
        let Some(ext) = path.extension().and_then(OsStr::to_str) else {
            continue;
        };
        let ext = ext.to_ascii_lowercase();
        if !exts.is_empty() && !exts.contains(&ext) {
            continue;
        }
        if Subject::from_extension(&path).is_some() {
            out.push(path);
        }
    }
    Ok(())
}

pub(super) fn roundtrip_one(
    rt: Subject,
    path: &Path,
    out_dir: Option<&str>,
) -> Result<(usize, usize), String> {
    let input = fs::read(path).map_err(|e| format!("read: {e}"))?;

    let output = match rt {
        Subject::Resource(_) | Subject::Gxt2 => resave(rt, &input)?,
        Subject::Ypdb => {
            let db = PoseMatcherDatabase::from_bytes(&input).map_err(|e| format!("parse: {e}"))?;
            db.to_bytes().map_err(|e| format!("write: {e}"))?
        }
        Subject::HeightMap => HeightMap::from_bytes(&input)
            .map_err(|e| format!("parse: {e}"))?
            .to_bytes()
            .map_err(|e| format!("write: {e}"))?,
        Subject::DistantLights => DistantLights::from_bytes(&input)
            .map_err(|e| format!("parse: {e}"))?
            .to_bytes()
            .map_err(|e| format!("write: {e}"))?,
        Subject::WaterMap => WaterMap::from_bytes(&input)
            .map_err(|e| format!("parse: {e}"))?
            .to_bytes()
            .map_err(|e| format!("write: {e}"))?,
        Subject::WaterData => CWaterData::from_bytes(&input)
            .map_err(|e| format!("parse: {e}"))?
            .to_bytes()
            .map_err(|e| format!("write: {e}"))?,
        Subject::WorldBlanket => WorldBlanket::from_bytes(&input)
            .map_err(|e| format!("parse: {e}"))?
            .to_bytes()
            .map_err(|e| format!("write: {e}"))?,
        Subject::NavPrecalc => NavPrecalc::from_bytes(&input)
            .map_err(|e| format!("parse: {e}"))?
            .to_bytes()
            .map_err(|e| format!("write: {e}"))?,
        Subject::Mrf => MvNetworkDef::from_bytes(&input)
            .map_err(|e| format!("parse: {e}"))?
            .to_bytes()
            .map_err(|e| format!("write: {e}"))?,
        Subject::CacheFile | Subject::SocialClubMetadata | Subject::AudioWorldSectors => {
            resave_dat_table(rt, &input)?
        }
        readonly @ Subject::Fxc => return Err(no_writer(readonly)),
    };

    verify(rt, path, &output, false).map_err(|e| format!("reload: {e}"))?;

    if let Some(dir) = out_dir {
        let name = path.file_name().unwrap_or_else(|| OsStr::new("out"));
        let dest = Path::new(dir).join(name);
        fs::write(&dest, &output).map_err(|e| format!("write {}: {e}", dest.display()))?;
    }

    Ok((input.len(), output.len()))
}
