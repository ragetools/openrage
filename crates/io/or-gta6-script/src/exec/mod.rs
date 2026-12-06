//! An oracle for the passes: a function's blocks are run on made-up inputs before and after a
//! pass, and what the two runs did is compared.
//!
//! A run records every call with the cells it is given, every write through a pointer and what
//! is returned. A call yields made-up cells, changes all memory a pointer reaches and every frame
//! cell from one whose address was handed out on, which is the most a pass may assume of it.
//! ⚠ A load is no event: two loads may change places, and one nothing reads may go.
//!
//! Two things the runtime does are no call. A delegate the function makes and binds (a builtin
//! object handed, fresh, with a target and a function reference to a builtin of its own type) is
//! an object that holds the two, and an array the function makes is an object whose elements
//! `array_set_*` writes one at a time, `array_get_*` reads, `array_element_address` points into
//! and `array_length` is the length it was made with. While no event has shown such an object it
//! is the function's own, like a frame cell: binding it or writing an element is no event and
//! changes no other memory, and what is observable of it is what it holds when an event first
//! shows it (a call or a store handed it, it was returned, or a callee could see it in the frame),
//! as one event before that one. From then on a write of an element of the array is a call again.
//! ⚠ An element is held at its index and the byte in it, never at the address the runtime would
//! give it: a read of the array's own memory at an offset sees none of its elements.
//! An array it did not make keeps its length too: `array_length` of one reference gives one value.
//!
//! A source construct is run as the statements `desugar` gives for it, and a reading of an
//! expression as the expression read. ⚠ So of what the passes make, the check does not see:
//! - which construct statements were made into, nor the role a part was given: it runs the
//!   parts in their order and nesting, and only the printer reads the roles;
//! - the handlers of a `try` and what a `throw` raises: no fault is raised, the handlers are
//!   dropped and a `throw` is its statement and an end;
//! - what a `Hidden` hides: its statements run, and the readable form writes none of them;
//! - an `await` or a `yield` as the source means it: the state machine's dispatch is put back
//!   and run as the jumps it is;
//! - a reading of an expression: a method on its receiver, a field or a property by name, an
//!   operator, a lambda, `??`, `?.`, a concatenation, a conversion, `typeof`, `out`, `ref`, a tuple;
//! - a kind, a name, a parameter's place in a signature or the class a function is put under,
//!   where it changes no operator's width and no count of cells;
//! - a function with exception regions, one a front end left incomplete, and one that holds
//!   what the oracle does not run;
//! - a block no input enters, and what follows the place a run was cut at;
//! - the text the printer writes, which `reparse.rs` holds against the tree.

use super::cfg::{self, BlockId, Terminator};
use super::ir::{
    BinOp, Callee, Expr, FunctionKey, Kind, Returns, Scalar, Stmt, TypeKey, UnOp, Var, Width,
};
use super::listing::Listing;
use super::passes;
use super::project::reach::UNBOUNDED;
use super::project::signatures::native_key;
use super::project::{Param, Signature};
use super::tree;
use super::{Context, Level, Names, Options, Pass, Project, Stats};
use inputs::{Input, Origin, Side, Turn, Turned};
use std::cell::Cell;
use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::hash::{Hash, Hasher};

mod corpus;
mod inputs;
mod proofs;

mod calls;
mod check;
mod intrinsics;
mod memory;
mod operators;
mod proving;
mod run;
mod values;
mod walk;
pub(crate) use check::{agree, check_blocks, check_in, Agreed, Checked, SEEDS};
use check::{checked, proofs_held, read_high};
use intrinsics::{does, read_as, yields_as, Does};
use operators::{cast, converted, made_up, operated, widened};
use run::{pointers_of, run_with};
pub(crate) use run::{run, run_on, same};

const LOCALS: u64 = 0xA1 << 56;
const PARAMS: u64 = 0xA2 << 56;
const TEMPS: u64 = 0xA3 << 56;
const GLOBALS: u64 = 0xA4 << 56;
const STATICS: u64 = 0xA5 << 56;
const HEAP: u64 = 0xA6 << 56;
/// The bits of a temporary's address that say which of its cells, and which byte of it.
const TEMP_CELLS: u64 = 0xF_FFFF;
/// The addresses a run that holds the project's reach to the code hands its parameter cells: the cell in bits 40 to 55, and each at [`MIDDLE`] of its own space.
const POINTED: u64 = 0xA7 << 56;
/// Where a parameter cell's own address stands in its space: bytes before it are reached as much as bytes after.
const MIDDLE: u64 = 1 << 39;
/// The base types a check of what an object may stand for follows before it cannot say.
const BASES: usize = 64;
/// The addresses of the elements of the arrays a run made: the array's number in bits 40 to 55, the index in bits 16 to 39 and the byte of the element below.
const ELEMENTS: u64 = 0xA8 << 56;
/// The bits of an element's address under the array's number.
const ELEMENT_BITS: u64 = (1 << 40) - 1;
/// The most arrays a run gives elements of their own; one made past them is held as any object.
const ARRAYS: usize = 1 << 16;
/// The flag of a type id that says the runtime defines the type.
const BUILTIN_TYPE: u32 = 0x8000_0000;

/// The kinds of project-wide proof a function's own code is held to, as the first word of the failure of each.
pub(crate) const PROOFS: [&str; 9] = [
    "signature",
    "native truth",
    "slot result",
    "reach",
    "bool field",
    "typed field",
    "typed parameter",
    "typed result",
    "member",
];

/// What a run makes up otherwise than its input says, to hold a proof of the project to the code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Proving {
    /// The cells the input makes up, and no others.
    Nothing,
    /// The result of a native the project proves only ever tested for zero is 2 wherever its low byte is not zero.
    Truths,
    /// Each parameter cell the project gives a bounded reach, and a method's receiver, holds an address of its own.
    Addresses,
}

/// The address a run that holds the reach to the code hands parameter cell `cell`.
fn pointer_of(cell: u32) -> u64 {
    POINTED | (u64::from(cell & 0xFFFF) << 40) | MIDDLE
}

/// The parameter cell an address of [`pointer_of`] is moved from, and by how many bytes, where it is one.
fn pointed(addr: u64) -> Option<(u32, i64)> {
    if addr >> 56 != POINTED >> 56 {
        return None;
    }
    let cell = ((addr >> 40) & 0xFFFF) as u32;
    let at = (addr & ((1 << 40) - 1)) as i64 - MIDDLE as i64;
    Some((cell, at))
}

/// What a run may take: statements and jumps, events, the seeds past the first [`SEEDS`] that are tried for blocks none has entered, and the inputs then tried that are chosen to turn a test towards such a block.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Limits {
    pub steps: usize,
    pub events: usize,
    pub more: u64,
    pub turns: u64,
}

impl Limits {
    /// What a test written by hand runs at.
    pub(crate) const DEFAULT: Limits = Limits {
        steps: 3000,
        events: 200,
        more: 0,
        turns: 0,
    };
    /// What the suite over a folder runs at: a function there may hold more statements than a test written by hand is given.
    pub(crate) const CORPUS: Limits = Limits {
        steps: 20_000,
        events: 2000,
        more: 60,
        turns: 200,
    };
}

/// The seeds in a row that enter no new block before no more are tried.
const STALE: u64 = 8;

/// The most cells one value is made of, and the most a frame holds.
// ⚠ A count is what the input states: past these a run is recorded as not made, never sized.
const CELLS: u32 = 4096;
const FRAME_CELLS: u32 = 1 << 16;

fn mix(x: u64) -> u64 {
    let x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    let x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

fn mix2(a: u64, b: u64) -> u64 {
    mix(mix(a) ^ b)
}

fn text_hash(text: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

/// Whether an address is one of the function's own cells: a local's, a parameter's or a temporary's.
fn framed(addr: u64) -> bool {
    matches!(addr >> 56, 0xA1..=0xA3)
}

/// A cell as something that works on its value alone sees it: an object by its type and not by which it is.
fn typed(cell: u64) -> u64 {
    match cell >> 56 {
        0xA6 => cell & !0xFFFF_0000,
        _ => cell,
    }
}

/// A cell that is no address this oracle hands out.
fn plain(value: u64) -> u64 {
    match value >> 56 {
        0xA0..=0xAF => value & 0x00FF_FFFF_FFFF_FFFF,
        _ => value,
    }
}

/// A made-up cell: often zero or one, so that a test of it goes both ways over a few seeds.
fn made(h: u64) -> u64 {
    let v = mix(h);
    plain(match h % 16 {
        0..=3 => 0,
        4..=6 => 1,
        7 => 2 + v % 14,
        8 => u64::MAX,
        9 => 0xFFFF_FFFF,
        10 => v & 0xFFFF_FFFF,
        11 => v as i32 as i64 as u64,
        _ => v,
    })
}

/// What a run did that anything outside the function can see.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Event {
    /// A call, the cells passed, and a digest of the frame cells the callee can read.
    Call {
        callee: u64,
        args: Vec<u64>,
        seen: u64,
    },
    Store {
        addr: u64,
        bytes: u32,
        value: u64,
    },
    Return(Vec<u64>),
    Unreachable,
    /// A delegate the function made, as the event after this one first shows it: the object, the target it was bound to and the function.
    Bound {
        object: u64,
        target: u64,
        function: u64,
    },
    /// An array the function made, as the event after this one first shows it: the array, and each cell of its elements written, by where it is under the array.
    Filled {
        array: u64,
        elements: Vec<(u64, u64)>,
    },
}

/// An object the function made whose contents no event has shown.
enum Held {
    /// A delegate bound to a target and a function.
    Delegate { target: u64, function: u64 },
    /// An array, by its number among the arrays the run made.
    Array(u32),
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Run {
    pub events: Vec<Event>,
    /// The run was stopped before the function left.
    pub cut: bool,
    /// What the oracle could not run, where it met such a thing.
    pub unsupported: Option<String>,
    /// The blocks the run entered, by `BlockId`.
    pub reached: Vec<bool>,
    /// The first cell handed to a parameter the project proves an `int` widened by its sign that is none: the function, the cell of its parameters and what was handed.
    pub unwidened: Option<(FunctionKey, u32, u64)>,
    /// The cells handed back by script functions whose result the project gives no kind.
    // Such a function may return constants alone, whose range no table keeps: a function that
    // hands its result on is then proved of a kind the made-up cell need not be.
    pub unstated: HashSet<u64>,
    /// The cells that would have turned a test of the run towards a block it was asked to note.
    pub turns: Vec<Turn>,
    /// The first proof of the project the run found the code to deny: its kind, of [`PROOFS`], and what was seen.
    pub proof: Option<(&'static str, String)>,
}

enum Val {
    One(u64),
    Many(Vec<u64>),
}

impl Val {
    fn one(&self) -> u64 {
        match self {
            Val::One(cell) => *cell,
            Val::Many(cells) => cells.first().copied().unwrap_or(0),
        }
    }

    fn push_to(self, out: &mut Vec<u64>) {
        match self {
            Val::One(cell) => out.push(cell),
            Val::Many(cells) => out.extend(cells),
        }
    }
}

fn callee_id(callee: &Callee) -> u64 {
    match callee {
        Callee::Local { at, .. } => mix2(1, u64::from(*at)),
        Callee::Import { program, at, .. } => mix2(mix2(2, u64::from(*program)), u64::from(*at)),
        Callee::Native { hash, .. } => mix2(3, *hash),
        Callee::Builtin { ty, method, .. } => mix2(mix2(4, u64::from(*ty)), u64::from(*method)),
        Callee::Virtual { ty, slot, .. } => mix2(mix2(5, text_hash(ty)), u64::from(*slot)),
        Callee::Intrinsic { name, ty, .. } => {
            let ty = ty.as_ref().map_or(0, |ty| text_hash(&ty.name));
            mix2(mix2(6, text_hash(name)), ty)
        }
    }
}

fn var_addr(var: Var) -> u64 {
    match var {
        Var::Local(n) => LOCALS + 8 * u64::from(n),
        Var::Param(n) => PARAMS + 8 * u64::from(n),
        Var::Value { at, index } => TEMPS | (u64::from(at) << 28) | (u64::from(index & 0x7F) << 20),
        Var::Stack { at, index } => {
            TEMPS | (1 << 55) | (u64::from(at) << 28) | (u64::from(index & 0x7F) << 20)
        }
        Var::Global {
            program,
            offset,
            statics,
        } => {
            let space = if statics { STATICS } else { GLOBALS };
            space | (u64::from(program) << 24) | u64::from(offset)
        }
    }
}

struct Machine<'f> {
    f: &'f cfg::Function,
    /// What states the cells a script function returns where a call of it does not.
    project: &'f Project,
    seed: u64,
    /// The cells written, by address; one never written reads as its default.
    cells: HashMap<u64, u64>,
    /// The cells each temporary of several cells was last given, by its address.
    widths: HashMap<u64, usize>,
    /// The calls made, which is also how often memory changed under the function.
    calls: u64,
    allocs: HashMap<u64, u64>,
    /// The objects an event has shown, numbered as they were first shown.
    // ⚠ Two allocations may change places, so an object is known by where it first went, not by when it was made.
    shown: HashMap<u64, u64>,
    /// The temporaries an event has shown, numbered as they were first shown.
    // ⚠ Two forms of one function name their temporaries apart (a listing numbers values the
    // lifter leaves unnamed), so a temporary's address is known by where it first went.
    temps: HashMap<u64, u64>,
    /// The locals whose address was handed out, the lowest such parameter, and the lowest cell of each temporary.
    out_locals: BTreeSet<u64>,
    /// The locals proved one cell wide on the form read: an address handed out stops before the next of them.
    // ⚠ The same set for the run before and the run after, as `passes::values::widths` declares it
    // on the form a front end made; empty, a handed-out local reaches every local after it.
    singles: &'f BTreeSet<u32>,
    low_param: Option<u64>,
    low_temps: BTreeMap<u64, u64>,
    run: Run,
    steps: usize,
    limits: Limits,
    /// The draws that are given a chosen cell in place of the one made up.
    forced: &'f HashMap<u64, u64>,
    /// The blocks a test is noted for, by `BlockId`: empty where the run notes none.
    wanted: &'f [bool],
    /// The draw the value last evaluated is, where it is one, and what was added to it.
    // ⚠ Kept only while the run notes tests: with none wanted it is whatever was last set.
    from: Cell<Option<Origin>>,
    /// The draw each frame cell holds, by the cell's address.
    origins: HashMap<u64, Origin>,
    /// The cells that would turn the test being evaluated, until the way it went is known.
    tests: Vec<(u64, u64, Turned)>,
    noting: bool,
    /// How often each block's test was noted in this run.
    noted: Vec<u8>,
    /// What the run makes up otherwise than the input says.
    proving: Proving,
    /// The type of each object the function made, by the object's address.
    objects: HashMap<u64, TypeKey>,
    /// The parameter cells that hold an address of their own, with the bytes the project says each reaches; `None` for the receiver, given one only to know what its fields are.
    pointers: BTreeMap<u32, Option<u32>>,
    /// The type of the receiver, where it holds an address of its own.
    receiver: Option<TypeKey>,
    /// The objects the function made of a type the runtime defines, by address, with the index of the type.
    builtins: HashMap<u64, u32>,
    /// The cells a function reference evaluated to.
    refs: HashSet<u64>,
    /// The objects the function made whose contents no event has shown, by address.
    held: HashMap<u64, Held>,
    /// The objects shown since the last event whose contents are still to be shown, by address.
    unveiling: Vec<u64>,
    /// The arrays the function made, by their number, and the number of each by its address.
    arrays: Vec<u64>,
    array_slots: HashMap<u64, u32>,
    /// The length each array was made with, by its number.
    lengths: Vec<u64>,
    /// The cells of elements written while no event had shown the array, by the array's number.
    written: HashMap<u32, BTreeSet<u64>>,
}

mod tests;
