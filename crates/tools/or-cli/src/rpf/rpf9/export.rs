//! `rpf9 export`: every file of an archive or of an install written out as people open it, or as
//! the archive stores it, into a folder whose paths mirror the archives', one body read at a time.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use or_gta6_interchange::bulk::{roots_of, run, BulkExport, BulkSummary};
use or_job::Progress;

use super::{load_keys, load_resolver, parse, usage};

pub(super) fn cmd_export(args: &[String]) -> ExitCode {
    let (common, parsed) = match parse(
        args,
        &["--out", "--kind", "--under", "--as", "--jobs", "--memory"],
        &["--dds", "--overwrite", "--dry-run"],
    ) {
        Ok(parsed) => parsed,
        Err(code) => return code,
    };
    let mut ask = BulkExport {
        open: true,
        jobs: or_job::workers(),
        kinds: parsed.values("--kind").map(String::from).collect(),
        dds: parsed.has("--dds"),
        overwrite: parsed.has("--overwrite"),
        dry_run: parsed.has("--dry-run"),
        ..BulkExport::default()
    };
    match parsed.value("--as") {
        None | Some("open") => ask.open = true,
        Some("native") => ask.open = false,
        Some(_) => return usage("--as takes native or open"),
    }
    if let Some(jobs) = parsed.value("--jobs") {
        match jobs.parse::<usize>() {
            Ok(n) if n > 0 => ask.jobs = n,
            _ => return usage("--jobs needs a number of 1 or more"),
        }
    }
    if let Some(memory) = parsed.value("--memory") {
        match memory.parse::<u64>() {
            Ok(mib) if mib > 0 => ask.memory = Some(mib.saturating_mul(1 << 20)),
            _ => return usage("--memory needs a number of MiB of 1 or more"),
        }
    }
    let under = parsed.value("--under").map(String::from);
    let out = parsed.value("--out").map(PathBuf::from);
    let root = match parsed.positional.as_slice() {
        [] => None,
        [root] => Some(root.as_str()),
        _ => return usage("give one archive or install folder"),
    };
    let Some(root) = root else {
        return usage("give an archive or an install folder to export");
    };
    let Some(out) = out else {
        return usage("--out names the folder the files are written into");
    };
    let source = Path::new(root);
    if (source.is_dir() && lies_in(&out, source)) || in_a_game_folder(&out) {
        eprintln!(
            "Error: {} is in the game folder; the export is written only outside it",
            out.display()
        );
        return ExitCode::from(2);
    }
    ask.out = out;
    let roots = match roots_of(Path::new(root), under.as_deref()) {
        Ok(roots) => roots,
        Err(e) => {
            eprintln!("Error: {e}");
            return ExitCode::FAILURE;
        }
    };
    let keys = match load_keys(common.keys_path.as_deref(), common.exe_path.as_deref()) {
        Ok(keys) => keys,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    let resolver = load_resolver(common.names_dir.as_deref());
    let cancel = crate::jobs::on_interrupt();
    let progress = Progress::new();
    match run(&roots, &ask, &keys, &resolver, &cancel, &progress) {
        Ok(summary) => {
            print_summary(&summary, &ask);
            match summary.cancelled || summary.total().failed > 0 || summary.refused > 0 {
                true => ExitCode::FAILURE,
                false => ExitCode::SUCCESS,
            }
        }
        Err(e) => usage(&e.to_string()),
    }
}

/// Whether `path`, made yet or not, lies in `folder` once both are resolved.
pub(crate) fn lies_in(path: &Path, folder: &Path) -> bool {
    let Ok(folder) = folder.canonicalize() else {
        return false;
    };
    let path = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    (path.ancestors())
        .find_map(|a| a.canonicalize().ok())
        .is_some_and(|a| a.starts_with(&folder))
}

/// Whether `path`, made yet or not, lies in a folder that holds a game OpenRage knows.
pub(crate) fn in_a_game_folder(path: &Path) -> bool {
    let path = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    (path.ancestors()).any(|a| a.is_dir() && or_title::Game::detect_from_root(a).is_some())
}

fn print_summary(summary: &BulkSummary, ask: &BulkExport) {
    let out = ask.out.display();
    for (kind, t) in &summary.kinds {
        match ask.dry_run {
            true => println!(
                "  {kind:<24} {:>8} to write {:>8} skipped",
                t.planned, t.skipped
            ),
            false => println!(
                "  {kind:<24} {:>8} converted {:>8} native {:>6} failed {:>6} skipped",
                t.converted, t.native, t.failed, t.skipped
            ),
        }
    }
    let t = summary.total();
    match ask.dry_run {
        true => println!(
            "Would export {} file(s) into {out}, {} already there; nothing was written",
            t.planned, t.skipped
        ),
        false => println!(
            "Exported {} file(s) into {out}: {} converted, {} as stored; {} failed, {} skipped as already there",
            t.converted + t.native,
            t.converted,
            t.native,
            t.failed,
            t.skipped
        ),
    }
    if summary.refused > 0 {
        println!("{} table(s) did not open", summary.refused);
    }
    for why in &summary.failures {
        eprintln!("  {why}");
    }
    if summary.cancelled {
        println!("Stopped: the files already written are whole, and no other was begun");
    }
    println!("Nothing is written into an archive: every file is a copy read out of one.");
}
