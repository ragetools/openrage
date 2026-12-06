//! The checks over a folder of lifted listings and a folder of compiled programs, on a machine
//! that has them: every input reads, every function does after the passes what it did before,
//! what is written reads back, two runs write the same, and a function lifted from its bytes
//! does what its listing does.
//!
//! Slow tier, by its module in `.config/nextest.toml`. The folders are named by variables and
//! never looked for: without its variable a test records that it skipped and asserts nothing.
//! ⚠ Both folders are game-derived. Nothing of them is written anywhere: a report is counts, and
//! the first words of what went wrong.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use super::*;
use crate::class;
use crate::ir::{Const, StoreKind, VmType};
use crate::lift::LiftError;
use crate::opcode::Op;
use crate::program::{FunctionRow, Program};
use crate::project::{self, index};
use crate::reparse::{self, ReparseError};
use crate::{decode, decompile, function_in, lift, print, Pass};
use or_io::gta5::script::natives::NativeDb;

mod members;
mod written;

mod compiled_lift;
mod dispatch;
mod does;
mod found;
mod handed;
mod outside;
mod reach;
mod reread;
use does::{by_address, cause, refused, turned};

/// A folder of `*.ysc.cs`.
const LISTINGS: &str = "OPENRAGE_LIFTED_LISTINGS";
/// Parts of file names with commas between, to narrow a run to the inputs that hold one of them.
const ONLY: &str = "OPENRAGE_LIFTED_ONLY";
/// A folder of deciphered compiled programs, flat or one folder an archive.
const PROGRAMS: &str = "OPENRAGE_GTA6_SCRIPTS";
/// The project file of every listing of the folder; without it a listing is checked with its own part alone.
const PROJECT: &str = "OPENRAGE_LIFTED_PROJECT";
/// A file of the differences a run is known to find, a line each as the report writes it up to its second `: `; the run then fails on any other and on any of these it does not find.
const EXPECTED: &str = "OPENRAGE_LIFTED_EXPECTED";

/// A natives list the readable source is written and read back with; without it the text names no native's types.
const NATIVES: &str = "OPENRAGE_LIFTED_NATIVES";

/// The names of the natives list [`NATIVES`] names, else none.
// ⚠ A file named that does not read fails: the run would have read back less than was asked.
fn natives_named() -> Names {
    let Some(path) = std::env::var_os(NATIVES) else {
        return Names::default();
    };
    let bytes = std::fs::read(&path).unwrap_or_else(|why| panic!("{NATIVES}: {why}"));
    let label = path.to_string_lossy().into_owned();
    let list = NativeDb::parse(label, &bytes).unwrap_or_else(|why| panic!("{NATIVES}: {why}"));
    Names {
        natives: Some(list),
        ..Names::default()
    }
}

/// The project [`PROJECT`] names, where it names one.
// ⚠ A file named that does not load fails: the run would have checked with less than was asked.
pub(super) fn whole_project() -> Option<Project> {
    let path = std::env::var_os(PROJECT)?;
    let bytes = std::fs::read(&path).unwrap_or_else(|why| panic!("{PROJECT}: {why}"));
    Some(index::load(&bytes).unwrap_or_else(|why| panic!("{PROJECT}: {why}")))
}

/// Names lists, separated as `PATH` is, that the before/after checks run the passes with: with none, every check runs with no list.
const NAMES: &str = "OPENRAGE_LIFTED_NAMES";

/// The lists [`NAMES`] names, read in order.
// ⚠ A list named that does not read fails: the run would have checked with less than was asked.
fn listed_names() -> Names {
    let mut names = Names::default();
    let Some(paths) = std::env::var_os(NAMES) else {
        return names;
    };
    for path in std::env::split_paths(&paths) {
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|why| panic!("{NAMES}: {}: {why}", path.display()));
        let label = path.display().to_string();
        names
            .read_list(&label, &text)
            .unwrap_or_else(|why| panic!("{NAMES}: {why}"));
    }
    names
}

const WORKERS: usize = 8;
/// One function in this many is also read back as `--profile exact` writes it.
const EXACT_EVERY: usize = 8;
/// The differences the suite that reads text back keeps the words of: the rest are counted.
const SHOWN: usize = 100;
/// The stack of a worker: the reader and the passes recurse on what a listing nests.
const STACK: usize = 256 << 20;

/// The entries of `dir` that `keep` takes.
// ⚠ A variable that names nothing readable fails: every suite would have skipped and passed.
fn entries(var: &str, dir: &Path, keep: impl Fn(&Path) -> bool) -> Vec<PathBuf> {
    let read = std::fs::read_dir(dir);
    let read = read.unwrap_or_else(|why| panic!("{var} is `{}`: {why}", dir.display()));
    let paths = read.filter_map(Result::ok).map(|entry| entry.path());
    paths.filter(|path| keep(path.as_path())).collect()
}

/// `paths` as a run takes them: those [`ONLY`] narrows it to, the smallest first so that a first failure shows soon.
fn ordered(paths: Vec<PathBuf>) -> Vec<PathBuf> {
    let only = std::env::var(ONLY).ok().map(|only| only.to_lowercase());
    let named = |path: &PathBuf| match (&only, path.file_name()) {
        (Some(only), Some(name)) => {
            let name = name.to_string_lossy().to_lowercase();
            only.split(',').any(|part| name.contains(part))
        }
        (Some(_), None) => false,
        (None, _) => true,
    };
    let mut paths: Vec<PathBuf> = paths.into_iter().filter(named).collect();
    paths.sort_by_cached_key(|path| {
        (
            std::fs::metadata(path).map_or(0, |meta| meta.len()),
            path.clone(),
        )
    });
    paths
}

fn is_listing(path: &Path) -> bool {
    path.to_string_lossy().ends_with(".ysc.cs")
}

/// The listings of the folder [`LISTINGS`] names; `None`, recorded as a skip, where it names none.
fn listings(what: &str) -> Option<Vec<PathBuf>> {
    let Some(dir) = std::env::var_os(LISTINGS) else {
        let detail = format!("set {LISTINGS} to a folder of lifted listings");
        or_test_support::skip_corpus(what, detail);
        return None;
    };
    let found = entries(LISTINGS, Path::new(&dir), is_listing);
    assert!(
        !found.is_empty(),
        "{LISTINGS} names a folder with no `.ysc.cs` file"
    );
    Some(ordered(found))
}

/// Every file of the folder [`PROGRAMS`] names and of the folders in it, whatever [`ONLY`] says; `None`, recorded as a skip, where it names none.
fn programs(what: &str) -> Option<Vec<PathBuf>> {
    let Some(dir) = std::env::var_os(PROGRAMS) else {
        let detail = format!("set {PROGRAMS} to a folder of deciphered compiled scripts");
        or_test_support::skip_install(what, detail);
        return None;
    };
    let dir = Path::new(&dir);
    let mut found = entries(PROGRAMS, dir, Path::is_file);
    for archive in entries(PROGRAMS, dir, Path::is_dir) {
        found.extend(entries(PROGRAMS, &archive, Path::is_file));
    }
    assert!(!found.is_empty(), "{PROGRAMS} names a folder with no file");
    Some(found)
}

/// The program a listing states in its head, read from the head alone.
fn program_of(listing: &Path) -> Option<u32> {
    use std::io::Read;
    // The head is the imports, a line each, and a few lines more.
    let mut head = Vec::new();
    let file = std::fs::File::open(listing).ok()?;
    file.take(64 << 10).read_to_end(&mut head).ok()?;
    let head = String::from_utf8_lossy(&head);
    let (_, stated) = head.split_once("[VmProgram(0x")?;
    u32::from_str_radix(stated.get(..8)?, 16).ok()
}

/// What a compiled program and its listing are both named by: the hash, without what each puts round it.
fn stem(path: &Path) -> String {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_lowercase());
    let name = name.unwrap_or_default();
    let name = name.strip_suffix(".ysc.cs").unwrap_or(&name);
    let bare = name.strip_prefix("0x").or(name.strip_prefix("hash_"));
    bare.unwrap_or(name).to_owned()
}

/// Hands `paths` to the workers and gathers what `work` makes of each, in the order of `paths`.
// ponytail: an input is one worker's work, so the largest listing bounds the wall; hand out
// functions instead when that is what a run waits for.
fn each<T: Send>(paths: &[PathBuf], work: impl Fn(&Path) -> T + Sync) -> Vec<T> {
    let next = AtomicUsize::new(0);
    let made: Mutex<Vec<(usize, T)>> = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..WORKERS {
            let worker = std::thread::Builder::new().stack_size(STACK);
            let spawned = worker.spawn_scoped(scope, || loop {
                let n = next.fetch_add(1, Ordering::Relaxed);
                let Some(path) = paths.get(n) else {
                    break;
                };
                let one = work(path);
                made.lock().expect("no worker panicked").push((n, one));
            });
            spawned.expect("a worker starts");
        }
    });
    let mut made = made.into_inner().expect("no worker panicked");
    made.sort_by_key(|(n, _)| *n);
    made.into_iter().map(|(_, one)| one).collect()
}

/// `run`, with a panic in it as `None` and not as the end of the suite.
fn caught<T>(run: impl FnOnce() -> T) -> Option<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)).ok()
}

/// Counts by what they count, and the first words on each thing that went wrong.
#[derive(Default)]
struct Found {
    counts: BTreeMap<&'static str, u64>,
    /// Where a lifted function and its listing's first part, by [`cause`].
    causes: BTreeMap<String, u64>,
    wrong: Vec<String>,
    /// Where something was counted that fails nothing, the first of each kind: a finding to read.
    noted: Vec<String>,
}

/// The parameter cells a project types by what every call hands them, and the ways the code of the listings shows into each such function.
// ⚠ Read off the code apart from the proof: what the check takes an argument to be is only what
// makes it, a few forms, so a cell it cannot say of is passed over, never held.
struct Handed<'a> {
    project: &'a Project,
    /// What a call through a slot runs, as the compiled programs' own tables say; `None` where no folder of them is named.
    dispatch: Option<&'a Dispatch>,
    /// The offsets reference stores through a base the check types nothing of write at.
    unresolved: Mutex<BTreeSet<u32>>,
}

/// What one table of a compiled program holds in a slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Entry {
    Empty,
    Function(FunctionKey),
    /// A method of the runtime's own type of this index.
    Runtime(u32),
}

/// One type as a compiled program's table states it, every id resolved.
#[derive(Clone, Debug)]
struct Row {
    key: TypeKey,
    /// Whether a value of it is held in place.
    value: bool,
    /// `None` where it states none; a key no table or the runtime holds stays as stated.
    base: Option<TypeKey>,
    /// Each type its base list states past its base, with the slot its methods begin at.
    listed: Vec<(TypeKey, u32)>,
    vtable: Vec<Entry>,
}

/// What a call through a slot runs, as the runtime finds it in the compiled programs' own tables: by the table of the object's type.
// ⚠ Apart from the project's proof: every table of every program, each home of a name its own.
struct Dispatch {
    rows: BTreeMap<TypeKey, Vec<Row>>,
    /// The slots of the runtime's object type: past the last slot any table holds one of its methods in.
    object_slots: u32,
    /// The tables, by key and place, that hold a function some cell of which the project types by the calls, under each type their object is: a call through it runs the slot of its number.
    by_class: BTreeMap<TypeKey, Vec<(TypeKey, usize)>>,
    /// The same, under each interface their type or an ancestor lists, with the slots its methods take.
    by_interface: BTreeMap<TypeKey, Vec<Landing>>,
    /// The same whose line no table states whole: a call through any type may run any slot of them.
    unknown: Vec<(TypeKey, usize)>,
    /// The same whose line runs up to a type of the runtime that may be of, or implement, any other of the runtime's: a call through such a type may run any slot of them.
    open: Vec<(TypeKey, usize)>,
    /// The functions some cell of which the project types by the calls.
    typed: BTreeSet<FunctionKey>,
    /// Every table, by key and place, under each type its object is, whatever it holds.
    every_by_class: BTreeMap<TypeKey, Vec<(TypeKey, usize)>>,
    /// Every table whose line no table states whole.
    every_unknown: Vec<(TypeKey, usize)>,
}

/// A table, by key and place, and the slots of it an interface's methods take.
type Landing = ((TypeKey, usize), std::ops::Range<u32>);

/// The runtime's object type and its value type, whose lines are known: the enum type may implement the runtime's interfaces.
const RUNTIME_ROOTS: [TypeKey; 2] = [TypeKey(0x8000_0000), TypeKey(0x8000_0001)];
