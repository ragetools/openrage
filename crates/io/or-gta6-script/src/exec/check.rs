//! A function run before and after the passes, and what the project proves of it held to its runs.

use super::*;

/// The seeds each function is run on.
pub(crate) const SEEDS: u64 = 4;

/// What checking one function came to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Checked {
    /// The function held something the oracle does not run: nothing was compared.
    pub skipped: bool,
    /// The inputs every form of the function was run on: the seeds, and those chosen to turn a test.
    pub seeds: u32,
    /// The blocks of the form read that an input entered, and the blocks it has.
    // ⚠ A statement no input reaches is compared by nothing.
    pub reached: u32,
    pub blocks: u32,
    /// The blocks entered first by an input of each kind, at the place of the kind in [`Turned::ALL`].
    pub entered: [u32; Turned::ALL.len()],
    /// The blocks no input entered, by what stands before each, at its place in [`inputs::LEFT`].
    pub left: [u32; inputs::LEFT.len()],
    /// The parameter cells the function's signature states 32 bits of that were held to their low halves.
    pub stated_low: u32,
    /// Whether turning the upper half of one of them over changed what the function does.
    // ⚠ Counted and failed by nothing: such a kind may be one every caller's code keeps, which no
    // run of this function says.
    pub read_high: bool,
}

/// Runs a function as it was read and after the passes, by the four first and then by every one; `Err` names the pass whose result does otherwise.
pub(crate) fn check(f: tree::Function, names: &Names) -> Result<Checked, String> {
    let done = check_in(f.clone(), &Context::baseline(names), Limits::DEFAULT)?;
    let every = Context::new(names, Project::empty(), Options::default());
    check_in(f, &every, Limits::DEFAULT)?;
    Ok(done)
}

/// [`check_blocks`] of a function in the structured form, as a listing reads.
pub(crate) fn check_in(
    f: tree::Function,
    cx: &Context<'_>,
    limits: Limits,
) -> Result<Checked, String> {
    if f.head.incomplete.is_some() {
        return Ok(Checked {
            skipped: true,
            ..Checked::default()
        });
    }
    let read = cfg::lower(f).map_err(|e| format!("does not lower: {e}"))?;
    check_blocks(&read, cx, limits)
}

/// `run` with the one cell it returns, where it returns one, as whether that is zero, and with no call's view of the frame: what is held of a result proved only ever tested.
// ⚠ A callee is taken to see every local from one whose address it was given up to the next one
// cell wide, which says nothing of whether it reads them: what it sees is left out.
fn tested(run: &Run) -> Run {
    let mut run = run.clone();
    for event in &mut run.events {
        match event {
            Event::Return(cells) => {
                if let [cell] = cells.as_mut_slice() {
                    *cell = u64::from(*cell != 0);
                }
            }
            Event::Call { seen, .. } => *seen = 0,
            Event::Store { .. }
            | Event::Unreachable
            | Event::Bound { .. }
            | Event::Filled { .. } => {}
        }
    }
    run
}

/// Whether `f` calls a native the project proves only ever tested for zero.
fn calls_a_truth(f: &cfg::Function, project: &Project) -> bool {
    if project.native_truths.is_empty() {
        return false;
    }
    let mut found = false;
    let mut look = |top: &Expr| {
        top.walk(&mut |e| {
            if let Expr::Call { callee, .. } = e {
                found |= native_key(callee).is_some_and(|key| project.native_truths.contains(&key));
            }
        });
    };
    for block in &f.cfg.blocks {
        for stmt in &block.stmts {
            stmt.each_expr(&mut look);
        }
        if let Some(e) = block.term.expr() {
            look(e);
        }
    }
    found
}

/// Holds what the project proves of `read`, and of what it calls and hands its cells to, to the runs `was` made of it and to runs that make up what each proof asks; `Some` names the kind of the first proof the code denies, of [`PROOFS`], and what was seen.
// ⚠ As far as the inputs go, and through the code of the function read alone: a proof is held
// in every function the suites read, each holding its own part. Not held: what a delegate's
// target is handed, and a `bool` field written with a variable or a load (`fields_written`).
pub(super) fn proofs_held(
    read: &cfg::Function,
    was: &[(Input, Run)],
    limits: Limits,
    project: &Project,
    singles: &BTreeSet<u32>,
) -> Option<String> {
    // The objects the function made, and where each went: a field, a parameter, its result.
    for (input, run) in was {
        if let Some((what, why)) = &run.proof {
            return Some(format!("{what}, {input}: {why}"));
        }
    }
    // A call through a slot yields what every function of the slot's line is said to return.
    let own = FunctionKey::new(read.head.program, read.head.at);
    let slot = (!project.stated.slots.contains(&own))
        .then(|| project.slot_results.get(&own))
        .flatten()
        .or_else(|| project.slot_widths.get(&own));
    if let Some(kind) = slot {
        for (input, run) in was {
            let one = run.events.iter().find_map(|event| match event {
                Event::Return(cells) if cells.len() == 1 => cells.first().copied(),
                _ => None,
            });
            let off = |cell: &u64| widened(kind, *cell) != *cell && !run.unstated.contains(cell);
            if let Some(cell) = one.filter(off) {
                return Some(format!(
                    "slot result, {input}: {cell:X} is returned, where the project says every function of the slot's line returns a {kind:?}"
                ));
            }
        }
    }
    // ⚠ The result of such a native that the function returns is held as a truth: whether every
    // caller only tests the function's result is the project's, and no run of this function says it.
    if calls_a_truth(read, project) {
        for (input, run) in was {
            let is = run_with(read, input, &[], limits, project, singles, Proving::Truths);
            if is.unsupported.is_some() {
                continue;
            }
            if let Err(why) = same(&tested(run), &tested(&is)) {
                return Some(format!(
                    "native truth, {input}: a native the project proves only ever tested for zero is read for more: {why}"
                ));
            }
        }
    }
    if !pointers_of(read, project).0.is_empty() {
        for (input, _) in was {
            let run = run_with(
                read,
                input,
                &[],
                limits,
                project,
                singles,
                Proving::Addresses,
            );
            if run.unsupported.is_some() {
                continue;
            }
            if let Some((what, why)) = run.proof {
                return Some(format!("{what}, {input}: {why}"));
            }
        }
    }
    None
}

/// The parameter cells of `f` its signature states a 32-bit kind of and no caller is proved to widen: what the function does is held to their low halves alone.
fn stated_low(f: &cfg::Function, project: &Project) -> Vec<u32> {
    let own = FunctionKey::new(f.head.program, f.head.at);
    let Some(signature) = project.signatures.get(&own) else {
        return Vec::new();
    };
    let widened = project.widened_cells(&own);
    let mut cells = Vec::new();
    let mut at = 0u32;
    for param in &signature.params {
        let narrow = matches!(param.kind, Kind::I32 | Kind::U32 | Kind::F32);
        let caller = widened.contains_key(&at);
        if param.cells == 1 && narrow && !caller {
            cells.push(at);
        }
        at = at.saturating_add(param.cells);
    }
    // A signature of other cells than the function takes is another function's.
    match at == f.head.params {
        true => cells,
        false => Vec::new(),
    }
}

/// `input` with the upper half of each parameter cell of `cells` turned over.
fn upper_turned(input: &Input, cells: &[u32]) -> Input {
    let seed = mix(input.seed);
    let mut turned = input.clone();
    for cell in cells {
        let h = mix2(seed, PARAMS + 8 * u64::from(*cell));
        let was = input.chosen.get(&h).copied().unwrap_or_else(|| made(h));
        turned.chosen.insert(h, plain(was ^ 0x5A5A_5A5A_0000_0000));
    }
    turned
}

/// `run` with only the low half of each cell handed to a call.
// ⚠ A parameter of 32 bits handed on whole is read by the callee for what the callee reads: the
// low half here, and the callee's own check for the rest.
fn handed_low(run: &Run) -> Run {
    let mut run = run.clone();
    for event in &mut run.events {
        if let Event::Call { args, .. } = event {
            for arg in args.iter_mut() {
                *arg &= 0xFFFF_FFFF;
            }
        }
    }
    run
}

/// The first parameter cell `stated_low` gives of `read` whose upper half changes what the function does on an input of `was`, and how.
// ⚠ Every such cell is turned over at once, so a run that differs names the first of them and
// not the one that differs; a store or a return of the cell whole, a test of all its bits and
// its address handed out all differ.
pub(super) fn read_high(
    read: &cfg::Function,
    was: &[(Input, Run)],
    limits: Limits,
    project: &Project,
    singles: &BTreeSet<u32>,
) -> Option<String> {
    let cells = stated_low(read, project);
    let first = cells.first()?;
    for (input, run) in was {
        let turned = upper_turned(input, &cells);
        let is = run_with(
            read,
            &turned,
            &[],
            limits,
            project,
            singles,
            Proving::Nothing,
        );
        if is.unsupported.is_some() || run.unsupported.is_some() {
            continue;
        }
        if let Err(why) = same(&handed_low(run), &handed_low(&is)) {
            return Some(format!(
                "parameter cell {first} or another the signature states 32 bits, {input}: {why}"
            ));
        }
    }
    None
}

/// Runs a function's blocks as a front end made them and after the passes `cx` asks; `Err` names the pass that makes the runs differ once it is switched on after those before it.
// ⚠ The way back from a source construct is `cfg::lower`, which writes each as the statements
// it holds: a construct made wrongly differs here like any other rewrite.
pub(crate) fn check_blocks(
    read: &cfg::Function,
    cx: &Context<'_>,
    limits: Limits,
) -> Result<Checked, String> {
    // The inputs are chosen on the form read, once: every other form is run on exactly those.
    // ⚠ The passes take an address handed out to stop before a local the form read proves one
    // cell wide (`escape`), so both runs are made on that reach: the passes are never narrower.
    let singles = match cx.options.on(Pass::Escape) && read.head.incomplete.is_none() {
        true => passes::values::single_locals(read),
        false => BTreeSet::new(),
    };
    let singles = &singles;
    let chosen = inputs::choose(&[read], limits, cx.project, singles, None)?;
    let Some(chosen) = chosen else {
        return Ok(Checked {
            skipped: true,
            ..Checked::default()
        });
    };
    let reached = chosen.reached.first().cloned().unwrap_or_default();
    let (entered, left) = (chosen.entered, inputs::left(read, &reached));
    let runs = chosen.kept.into_iter();
    let was: Vec<(Input, Run)> = runs
        .filter_map(|(input, mut runs)| Some((input, runs.pop()?)))
        .collect();
    let mut checked = Checked {
        skipped: was.iter().any(|(_, run)| run.unsupported.is_some()),
        seeds: was.len() as u32,
        reached: reached.iter().filter(|entered| **entered).count() as u32,
        blocks: reached.len() as u32,
        entered,
        left,
        ..Checked::default()
    };
    if checked.skipped {
        return Ok(checked);
    }
    // ⚠ A parameter the project proves an `int`, or of a plain kind the calls type, is made up
    // as one, so each call of such a function is held to what its arguments are: a proof that is
    // wrong is found here.
    let handed = |(input, run): &(Input, Run)| Some((input.clone(), run.unwidened?));
    if let Some((input, (key, cell, value))) = was.iter().find_map(handed) {
        return Err(format!(
            "signature, {input}: a parameter the project proves every call widens as its kind is handed another cell: cell {cell} of func_{:06X} of program {:08X} is handed {value:#X}",
            key.at(), key.program()
        ));
    }
    // ⚠ A callee's result is made up as its signature says it widens, so the signature of this
    // function is held to what its own code returned: a proof that is wrong is found here.
    let own = FunctionKey::new(read.head.program, read.head.at);
    let result_kind = (!cx.project.stated.results.contains(&own))
        .then(|| cx.project.signatures.get(&own))
        .flatten()
        .map(|s| &s.result)
        .filter(|k| **k != Kind::Unknown)
        .or_else(|| cx.project.result_widths.get(&own));
    if let Some(kind) = result_kind {
        for (input, run) in &was {
            let one = run.events.iter().find_map(|event| match event {
                Event::Return(cells) if cells.len() == 1 => cells.first().copied(),
                _ => None,
            });
            let told = |cell: &u64| widened(kind, *cell) == *cell;
            if let Some(cell) = one.filter(|cell| !told(cell) && !run.unstated.contains(cell)) {
                return Err(format!(
                    "signature, {input}: {cell:X} is returned, and is no {kind:?}"
                ));
            }
        }
    }
    if let Some(why) = proofs_held(read, &was, limits, cx.project, singles) {
        return Err(why);
    }
    checked.stated_low = stated_low(read, cx.project).len() as u32;
    checked.read_high = read_high(read, &was, limits, cx.project, singles).is_some();
    // `Err` where a run differs, `Ok(false)` where the passes left what the oracle does not run.
    let holds = |options: Options| -> Result<bool, String> {
        let cx = Context::new(cx.names, cx.project, options);
        let mut done = super::super::blocks_in(read.clone(), &cx, &mut Stats::default());
        // A void function returns by running off its end, which the blocks must say.
        if done.head.returns == Returns::Void {
            done.body.push(tree::Stmt::Return(None));
        }
        let back = cfg::lower(done).map_err(|e| format!("does not lower: {e}"))?;
        for (input, was) in &was {
            let is = run_on(&back, input, &[], limits, cx.project, singles);
            // A chosen input enters what no seed did: where the oracle does not run what the
            // passes left there, the seeds still say what they said.
            if is.unsupported.is_some() && !input.chosen.is_empty() {
                continue;
            }
            if is.unsupported.is_some() {
                return Ok(false);
            }
            same(was, &is).map_err(|why| format!("{input}: {why}"))?;
        }
        Ok(true)
    };
    if let Ok(ran) = holds(cx.options) {
        checked.skipped = !ran;
        return Ok(checked);
    }
    // The passes switched on one after another, in their order: the first set that differs
    // ends in the pass to read. With none on, the blocks only go to labels and jumps and back.
    let mut some = Options {
        level: cx.options.level,
        ..Options::at(Level::Lifted)
    };
    holds(some).map_err(|why| format!("no pass, {why}"))?;
    for pass in cx.options.passes.iter() {
        some = some.with(pass);
        holds(some).map_err(|why| format!("{}, {why}", pass.name()))?;
    }
    Err("the passes do not give the same result twice".to_owned())
}

/// What holding two forms of one function against each other came to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Agreed {
    /// Either form holds what the oracle does not run: nothing was compared.
    pub skipped: bool,
    /// Every block of both forms was entered by an input.
    // ⚠ Without it the two do the same only as far as the inputs went: a block none entered is compared by nothing.
    pub whole: bool,
}

/// Whether two forms of one function do the same on every input, with the signatures of `project`; more seeds are tried while one enters a block of either form that none had, and then inputs chosen to turn a test of either.
pub(crate) fn agree(
    a: &cfg::Function,
    b: &cfg::Function,
    limits: Limits,
    project: &Project,
) -> Result<Agreed, String> {
    let mut held = |input: &Input, runs: &[Run]| match runs {
        [was, is] => same(was, is).map_err(|why| format!("{input}: {why}")),
        _ => Ok(()),
    };
    let chosen = inputs::choose(&[a, b], limits, project, &BTreeSet::new(), Some(&mut held))?;
    Ok(match chosen {
        Some(chosen) => Agreed {
            skipped: false,
            whole: chosen.reached.iter().flatten().all(|entered| *entered),
        },
        None => Agreed {
            skipped: true,
            whole: false,
        },
    })
}

/// Checks every function of a listing written by hand.
pub(super) fn checked(text: &str) -> Result<(), String> {
    let listing = Listing::open(text).map_err(|e| e.to_string())?;
    for f in listing.functions() {
        let f = f.map_err(|e| e.to_string())?;
        let name = f.head.name.clone();
        let done = check(f, &Names::default()).map_err(|why| format!("{name}: {why}"))?;
        if done.skipped {
            return Err(format!("{name}: the oracle does not run it"));
        }
    }
    Ok(())
}
