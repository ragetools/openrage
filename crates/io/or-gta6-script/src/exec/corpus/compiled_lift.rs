//! Every compiled program reads, and each function lifted from its bytes does what its listing does.

use super::*;

/// The opcodes that no test written by hand holds to a meaning: this suite is their check.
const CHECKED: [u16; 3] = [168, 349, 352];

/// The tallies of the sites of each of [`CHECKED`], by what holding its function against its listing came to.
const SITES: [[&str; 4]; 3] = [
    [
        "sites of opcode 168 where every block of both forms ran the same",
        "sites of opcode 168 in functions that run the same where a seed went",
        "sites of opcode 168 in functions that run otherwise",
        "sites of opcode 168 in functions not run",
    ],
    [
        "sites of opcode 349 where every block of both forms ran the same",
        "sites of opcode 349 in functions that run the same where a seed went",
        "sites of opcode 349 in functions that run otherwise",
        "sites of opcode 349 in functions not run",
    ],
    [
        "sites of opcode 352 where every block of both forms ran the same",
        "sites of opcode 352 in functions that run the same where a seed went",
        "sites of opcode 352 in functions that run otherwise",
        "sites of opcode 352 in functions not run",
    ],
];

/// How many instructions of each of [`CHECKED`] the function at `at` holds.
fn sites(program: &Program, project: &Project, at: u32) -> [u64; 3] {
    let mut sites = [0; 3];
    let insns = program
        .function(at)
        .and_then(|row| decode::function_in(program, project, row).ok());
    for insn in insns.into_iter().flatten() {
        if let Some(n) = CHECKED.iter().position(|opcode| *opcode == insn.opcode) {
            sites[n] += 1;
        }
    }
    sites
}

#[test]
fn every_compiled_program_reads_and_lifts_to_what_its_listing_does() {
    let what = "a folder of compiled programs read, lifted and held against their listings";
    let Some(all) = programs(what) else {
        return;
    };
    // A function that names another program's type or function lifts only with what that program
    // states: the project named, else that of every program of the folder, a run narrowed or not.
    let project = whole_project().unwrap_or_else(|| {
        let parts = index::parts(&all).into_iter().filter_map(Result::ok);
        index::merge(parts.collect())
    });
    let project = &project;
    let paths = ordered(all);
    // The listing of each program, where a folder of listings is named too.
    // ⚠ By the program each states, never by a file's name: a listing may go by its program's name and the compiled file by a hash.
    let listed: BTreeMap<u32, PathBuf> = match std::env::var_os(LISTINGS) {
        Some(dir) => {
            let found = entries(LISTINGS, Path::new(&dir), is_listing);
            let stated = |path: PathBuf| Some((program_of(&path)?, path));
            found.into_iter().filter_map(stated).collect()
        }
        None => BTreeMap::new(),
    };
    let names = listed_names();
    let cx = Context::new(&names, project, Options::default());
    let found = each(&paths, |path| {
        let mut found = Found::default();
        let bytes = std::fs::read(path).expect("the file reads");
        // The folder holds other things too: a compiled program starts with four zero bytes.
        if !bytes.starts_with(&[0; 4]) {
            found.count("files that are no program", 1);
            return found;
        }
        let stem = stem(path);
        let program = match caught(|| lift::read(&bytes, project)) {
            Some(Ok(program)) => program,
            Some(Err(why)) => {
                found.wrong("programs refused", &stem, &why.to_string());
                return found;
            }
            None => {
                found.wrong("panics", &stem, "the reader panicked");
                return found;
            }
        };
        found.count("programs read", 1);
        // Lifted as the decompiler lifts a program, slot counts one function learns given to the rest;
        // a function at a time where that panics.
        let whole = caught(|| lift::program_in(&program, project));
        let lifted = |at: u32| {
            let row = program.function(at)?;
            match &whole {
                Some(all) => {
                    let place = program.functions.iter().position(|of| of.at == row.at)?;
                    all.get(place).cloned()
                }
                None => caught(|| lift::function_in(&program, project, row)),
            }
        };
        for row in &program.functions {
            let at = format!("{stem}: func_{:06X}", row.at);
            match lifted(row.at) {
                Some(Ok(lifted)) if lifted.regions.is_empty() => {
                    found.count("functions lifted", 1);
                    let run = || check_blocks(&lifted.function, &cx, Limits::CORPUS);
                    found.checked(&at, caught(run));
                }
                Some(Ok(_)) => found.count("functions with regions, not run", 1),
                Some(Err(why)) => {
                    found.count("functions not lifted", 1);
                    let why = refused(&program, project, row, &why);
                    *found.causes.entry(why).or_default() += 1;
                }
                None => found.wrong("panics", &at, "the lifter panicked"),
            }
        }
        // The units the export writes: each method written as an `async` method held to what it was written from.
        if let Some(all) = &whole {
            written::compiled(&stem, &program, all, &cx, &mut found);
        }

        let text = listed
            .get(&program.program)
            .and_then(|path| std::fs::read_to_string(path).ok());
        let Some(listing) = text.as_deref().and_then(|text| Listing::open(text).ok()) else {
            found.count("programs with no listing", 1);
            return found;
        };
        // A function at a time: a listing is not held as trees.
        for f in listing.functions() {
            let Ok(f) = f else {
                found.wrong("listed functions that do not read", &stem, "");
                continue;
            };
            if f.head.incomplete.is_some() {
                continue;
            }
            let at = format!("{stem}: {}", f.head.name);
            let (Some(Ok(lifted)), Ok(mut read)) = (lifted(f.head.at), cfg::lower(f)) else {
                found.count("listed functions with no lifted form", 1);
                continue;
            };
            let mut lifted = lifted.function;
            // The types a lifted program's instructions name are what no listing states.
            lifted.head.value_types.clear();
            by_address(&mut lifted);
            by_address(&mut read);
            found.count("functions in both", 1);
            found.count("heads equal", u64::from(lifted.head == read.head));
            found.count("blocks equal", u64::from(lifted.cfg == read.cfg));
            if lifted == read {
                continue;
            }
            // A structured listing lowers to other blocks: only a flat one's are the lifter's to equal.
            if read.cfg.blocks.iter().any(|block| block.at.is_some()) {
                found.count("flat functions that differ", 1);
                *found.causes.entry(cause(&lifted, &read)).or_default() += 1;
                let (turned, held) = turned(&lifted, &read);
                found.count("branches held against the listing's", held);
                for block in turned {
                    let why = format!("the block at {block:06X} ends in the opposite test");
                    found.wrong("branches turned", &at, &why);
                }
            }
            let agreed = caught(|| agree(&lifted, &read, Limits::CORPUS, project));
            let outcome = match &agreed {
                Some(Ok(done)) if done.skipped => 3,
                Some(Ok(done)) if done.whole => 0,
                Some(Ok(_)) => 1,
                _ => 2,
            };
            for (n, counted) in sites(&program, project, read.head.at)
                .into_iter()
                .enumerate()
            {
                found.count(SITES[n][outcome], counted);
            }
            match agreed {
                Some(Ok(done)) if done.skipped => found.count("functions not run", 1),
                Some(Ok(done)) if done.whole => {
                    found.count("functions that run the same, every block entered", 1);
                }
                Some(Ok(_)) => found.count("functions that run the same where a seed went", 1),
                Some(Err(why)) => {
                    // How the events part is what `same` writes between the event's number and its cells.
                    let how = why
                        .split_once(", ")
                        .and_then(|(_, rest)| rest.split_once(": "));
                    let how = how.map_or("more or fewer events", |(how, _)| how);
                    *found
                        .causes
                        .entry(format!("runs otherwise: {how}"))
                        .or_default() += 1;
                    found.wrong("functions that run otherwise", &at, &why);
                }
                None => found.wrong("panics", &at, "the oracle panicked"),
            }
        }
        found
    });
    let found = Found::all(found);
    eprintln!(
        "COMPILED: {} file(s), {} listing(s) to pair",
        paths.len(),
        listed.len()
    );
    found.report("COMPILED");
    assert!(found.as_expected("COMPILED"));
}
