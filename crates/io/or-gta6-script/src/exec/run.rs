//! A function's blocks run on made-up inputs, and two runs compared.

use super::*;

/// Runs a function's blocks on the inputs `seed` makes up.
pub(crate) fn run(f: &cfg::Function, seed: u64) -> Run {
    run_within(f, seed, Limits::DEFAULT)
}

/// [`run`], within `limits`.
pub(crate) fn run_within(f: &cfg::Function, seed: u64, limits: Limits) -> Run {
    run_in(f, seed, limits, Project::empty())
}

/// [`run_within`], with the signatures of `project` for the cells of a call that states none.
pub(crate) fn run_in(f: &cfg::Function, seed: u64, limits: Limits, project: &Project) -> Run {
    run_on(f, &Input::of(seed), &[], limits, project, &BTreeSet::new())
}

/// Runs a function's blocks on `input`, noting the cells that would turn a test towards a block `wanted` marks; `wanted` is empty, or as long as the blocks.
pub(crate) fn run_on(
    f: &cfg::Function,
    input: &Input,
    wanted: &[bool],
    limits: Limits,
    project: &Project,
    singles: &BTreeSet<u32>,
) -> Run {
    run_with(f, input, wanted, limits, project, singles, Proving::Nothing)
}

/// The parameter cells a run that holds the reach to the code gives addresses of their own, with the bytes the project says each reaches, and the receiver's type where the receiver is given one.
// ⚠ The receiver only where its type or a base declares a field the run holds: a `bool` or a reference.
pub(super) fn pointers_of(
    f: &cfg::Function,
    project: &Project,
) -> (BTreeMap<u32, Option<u32>>, Option<TypeKey>) {
    let own = FunctionKey::new(f.head.program, f.head.at);
    let mut pointers = BTreeMap::new();
    for (cell, reach) in project.reach.get(&own).into_iter().flatten() {
        if reach.bytes != UNBOUNDED && *cell < f.head.params {
            pointers.insert(*cell, Some(reach.bytes));
        }
    }
    let held = |kind: &Kind| matches!(kind, Kind::Bool | Kind::Object(_));
    let declares = |owner: TypeKey| {
        let mut ty = Some(owner);
        for _ in 0..BASES {
            let Some(at) = ty else {
                return false;
            };
            let fields = project.fields.get(&at);
            if fields.is_some_and(|fields| fields.iter().any(|field| held(&field.kind))) {
                return true;
            }
            ty = project.types.get(&at).and_then(|facts| facts.base);
        }
        false
    };
    let receiver = (project.members.get(&own))
        .filter(|member| !member.is_static && f.head.params > 0)
        .map(|member| member.owner)
        .filter(|owner| declares(*owner));
    if receiver.is_some() {
        pointers.entry(0).or_insert(None);
    }
    (pointers, receiver)
}

/// Runs a function's blocks on `input` as [`run_on`] does, making up what `proving` asks otherwise than the input says.
pub(super) fn run_with(
    f: &cfg::Function,
    input: &Input,
    wanted: &[bool],
    limits: Limits,
    project: &Project,
    singles: &BTreeSet<u32>,
    proving: Proving,
) -> Run {
    let (pointers, receiver) = match proving {
        Proving::Addresses => pointers_of(f, project),
        Proving::Nothing | Proving::Truths => (BTreeMap::new(), None),
    };
    let mut machine = Machine {
        f,
        project,
        seed: mix(input.seed),
        cells: HashMap::new(),
        widths: HashMap::new(),
        calls: 0,
        allocs: HashMap::new(),
        shown: HashMap::new(),
        temps: HashMap::new(),
        out_locals: BTreeSet::new(),
        singles,
        low_param: None,
        low_temps: BTreeMap::new(),
        run: Run {
            reached: vec![false; f.cfg.blocks.len()],
            ..Run::default()
        },
        steps: 0,
        limits,
        forced: &input.chosen,
        wanted,
        from: Cell::new(None),
        origins: HashMap::new(),
        tests: Vec::new(),
        noting: false,
        noted: vec![0; wanted.len()],
        proving,
        objects: HashMap::new(),
        pointers,
        receiver,
        builtins: HashMap::new(),
        refs: HashSet::new(),
        held: HashMap::new(),
        unveiling: Vec::new(),
        arrays: Vec::new(),
        array_slots: HashMap::new(),
        lengths: Vec::new(),
        written: HashMap::new(),
    };
    if f.head.locals > FRAME_CELLS || f.head.params > FRAME_CELLS {
        machine.unsupported("a frame of more cells than the oracle makes");
    } else if !f.cfg.blocks.is_empty() {
        machine.go();
    }
    machine.run
}

/// How two events differ, in words a tally can count.
fn differing(was: &Event, is: &Event) -> &'static str {
    let low = |a: &u64, b: &u64| *a as u32 == *b as u32;
    match (was, is) {
        (
            Event::Call {
                callee: a, args: x, ..
            },
            Event::Call {
                callee: b, args: y, ..
            },
        ) => match x.iter().zip(y).find(|(p, q)| p != q) {
            _ if a != b => "another callee",
            _ if x.len() != y.len() => "a call of other cells",
            Some((p, q)) if low(p, q) => "the upper half of an argument",
            Some(_) => "an argument",
            None => "what a callee can see of the frame",
        },
        (
            Event::Store {
                addr: a,
                bytes: m,
                value: v,
            },
            Event::Store {
                addr: b,
                bytes: n,
                value: w,
            },
        ) => match (a == b, m == n) {
            (false, _) => "a store elsewhere",
            (true, false) => "a store of other bytes",
            (true, true) if low(v, w) => "the upper half of a stored value",
            (true, true) => "a stored value",
        },
        (Event::Return(x), Event::Return(y)) if x.len() != y.len() => "a return of other cells",
        (Event::Return(x), Event::Return(y)) => match x.iter().zip(y).all(|(p, q)| low(p, q)) {
            true => "the upper half of a returned value",
            false => "a returned value",
        },
        (
            Event::Bound {
                object: a,
                target: x,
                ..
            },
            Event::Bound {
                object: b,
                target: y,
                ..
            },
        ) => match (a == b, x == y) {
            (false, _) => "another delegate shown",
            (true, false) => "a delegate bound to another target",
            (true, true) => "a delegate bound to another function",
        },
        (Event::Filled { array: a, .. }, Event::Filled { array: b, .. }) if a != b => {
            "another array shown"
        }
        (Event::Filled { .. }, Event::Filled { .. }) => "an array shown with other elements",
        _ => "another kind of event",
    }
}

/// Whether two runs did the same, as far as both went.
pub(crate) fn same(was: &Run, is: &Run) -> Result<(), String> {
    let shared = was.events.len().min(is.events.len());
    for n in 0..shared {
        if was.events[n] != is.events[n] {
            return Err(format!(
                "event {n}, {}: {:X?} became {:X?}",
                differing(&was.events[n], &is.events[n]),
                was.events[n],
                is.events[n]
            ));
        }
    }
    if !was.cut && !is.cut && was.events.len() != is.events.len() {
        return Err(format!(
            "{} event(s) became {}",
            was.events.len(),
            is.events.len()
        ));
    }
    Ok(())
}
