//! Folds: a `goto` to where control runs on to anyway goes, and an `if` whose arm jumps to where
//! the statements after it run on to takes those statements as its other arm.
//!
//! `if (c) { a; goto L; } b; L:` is `if (c) { a; } else { b; } L:`, and `goto L` at the end of an
//! arm whose `if` is followed by `L` is nothing. Where control stands is followed through labels,
//! a `goto`, and the end of an arm to the statement after its `if`; never round a loop or into
//! the next body of a `switch`. Statements move into an arm only where no `goto` from outside them
//! names a label among them, so no `goto` comes to enter a block. A `goto` in a loop or a switch
//! to where control goes once it leaves that construct is its `break`.

use std::collections::HashMap;

use crate::tree::{Label, Stmt};

use super::{ends, leaves};

/// The sweeps over a body: a fold may lay bare the next one further out.
const ROUNDS: usize = 16;

/// Folds `body` until no rule applies; whether anything changed.
pub(super) fn folded(body: &mut Vec<Stmt>) -> bool {
    let mut any = false;
    for _ in 0..ROUNDS {
        let named = named(body);
        if !fold(body, &[], &named) {
            break;
        }
        any = true;
    }
    any
}

/// Gives each run of labels one label, the first that names a listing's offset or else the first; whether a `goto` was renamed.
pub(super) fn merged(body: &mut Vec<Stmt>) -> bool {
    let mut same: HashMap<Label, Label> = HashMap::new();
    let mut work: Vec<&[Stmt]> = vec![body.as_slice()];
    while let Some(list) = work.pop() {
        let mut i = 0;
        while i < list.len() {
            let run = list[i..]
                .iter()
                .map_while(|stmt| match stmt {
                    Stmt::Label(label) => Some(*label),
                    _ => None,
                })
                .collect::<Vec<_>>();
            if run.len() > 1 {
                let kept = (run.iter())
                    .find(|label| matches!(label, Label::At(_)))
                    .unwrap_or(&run[0]);
                for label in &run {
                    same.insert(*label, *kept);
                }
            }
            i += run.len().max(1);
        }
        for stmt in list {
            work.extend(nested(stmt));
        }
    }
    if same.is_empty() {
        return false;
    }
    let mut work: Vec<&mut Vec<Stmt>> = vec![body];
    while let Some(list) = work.pop() {
        for stmt in list.iter_mut() {
            if let Stmt::Goto(label) = stmt {
                if let Some(kept) = same.get(label) {
                    *label = *kept;
                }
            }
        }
        // The labels a run no longer needs go: no `goto` names them.
        list.retain(|stmt| match stmt {
            Stmt::Label(label) => same.get(label).is_none_or(|kept| kept == label),
            _ => true,
        });
        for stmt in list.iter_mut() {
            work.extend(crate::tree::nested_mut(stmt));
        }
    }
    true
}

/// The labels of `body`, at any depth, in the order they stand.
pub(super) fn labels(body: &[Stmt]) -> Vec<Label> {
    fn walk(list: &[Stmt], out: &mut Vec<Label>) {
        for stmt in list {
            if let Stmt::Label(label) = stmt {
                out.push(*label);
            }
            for inner in nested(stmt) {
                walk(inner, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(body, &mut out);
    out
}

/// How many `goto`s of `body` name each label, at any depth.
pub(super) fn named(body: &[Stmt]) -> HashMap<Label, u32> {
    let mut named = HashMap::new();
    count(body, &mut named, &mut Vec::new());
    named
}

/// Counts the `goto`s of `list` by label into `named`, and gathers its labels into `labels`.
fn count(list: &[Stmt], named: &mut HashMap<Label, u32>, labels: &mut Vec<Label>) {
    let mut work: Vec<&[Stmt]> = vec![list];
    while let Some(list) = work.pop() {
        for stmt in list {
            match stmt {
                Stmt::Goto(label) => *named.entry(*label).or_insert(0) += 1,
                Stmt::Label(label) => labels.push(*label),
                _ => {}
            }
            work.extend(nested(stmt));
        }
    }
}

/// The lists of statements nested in `stmt`, a source construct's included.
fn nested(stmt: &Stmt) -> Vec<&[Stmt]> {
    match stmt {
        Stmt::If { then, els, .. } => vec![then, els],
        Stmt::While { body, .. } | Stmt::DoWhile { body, .. } | Stmt::For { body, .. } => {
            vec![body]
        }
        Stmt::Switch { cases, .. } => cases.iter().map(|case| case.body.as_slice()).collect(),
        Stmt::Sugar(sugar) => sugar.parts().bodies,
        _ => Vec::new(),
    }
}

/// The labels control stands at once it comes to `list[at]`, where it comes to `after` past the end of `list`: the labels there, and the label a `goto` there names.
fn follow(list: &[Stmt], at: usize, after: &[Label]) -> Vec<Label> {
    let mut out = Vec::new();
    let mut j = at;
    while let Some(Stmt::Label(label)) = list.get(j) {
        out.push(*label);
        j += 1;
    }
    match list.get(j) {
        None => out.extend_from_slice(after),
        Some(Stmt::Goto(label)) => out.push(*label),
        Some(_) => {}
    }
    out
}

/// Whether every way off the end of `list` is a `goto label` at its end, at least one is, and every other way leaves.
fn jumps_only_to(list: &[Stmt], label: Label) -> bool {
    let mut found = false;
    let mut open = vec![list];
    while let Some(list) = open.pop() {
        match list.last() {
            Some(Stmt::Goto(to)) if *to == label => found = true,
            Some(stmt) if leaves(stmt) => {}
            Some(Stmt::If { then, els, .. }) if !then.is_empty() && !els.is_empty() => {
                open.push(then);
                open.push(els);
            }
            _ => return false,
        }
    }
    found
}

/// Drops each `goto label` that [`jumps_only_to`] found at an end of `list`.
fn strip(list: &mut Vec<Stmt>, label: Label) {
    match list.last_mut() {
        Some(Stmt::Goto(to)) if *to == label => {
            list.pop();
        }
        Some(Stmt::If { then, els, .. }) => {
            strip(then, label);
            strip(els, label);
        }
        _ => {}
    }
}

/// Whether `moved` may go into an arm: it holds no construct of a pass, and no label a `goto` outside it names.
fn movable(moved: &[Stmt], named: &HashMap<Label, u32>) -> bool {
    if moved.iter().any(|stmt| matches!(stmt, Stmt::Sugar(_))) {
        return false;
    }
    let (mut inside, mut labels) = (HashMap::new(), Vec::new());
    count(moved, &mut inside, &mut labels);
    labels.iter().all(|label| {
        named.get(label).copied().unwrap_or(0) <= inside.get(label).copied().unwrap_or(0)
    })
}

/// One sweep of the folds over `list`, which runs on to the labels `after` past its end; whether anything changed.
fn fold(list: &mut Vec<Stmt>, after: &[Label], named: &HashMap<Label, u32>) -> bool {
    let mut changed = false;
    // The lists inside first: what they fold away lays bare an arm that ends in a `goto`.
    for i in 0..list.len() {
        let next = follow(list, i + 1, after);
        match &mut list[i] {
            Stmt::If { then, els, .. } => {
                changed |= fold(then, &next, named);
                changed |= fold(els, &next, named);
            }
            Stmt::While { body, .. } | Stmt::DoWhile { body, .. } | Stmt::For { body, .. } => {
                changed |= broken(body, &next);
                changed |= fold(body, &[], named);
            }
            Stmt::Switch { cases, .. } => {
                for case in cases {
                    changed |= broken(&mut case.body, &next);
                    changed |= fold(&mut case.body, &[], named);
                }
            }
            _ => {}
        }
    }
    let mut i = 0;
    while i < list.len() {
        // A `goto` to where control goes on to anyway.
        if let Stmt::Goto(label) = list[i] {
            if follow(list, i + 1, after).contains(&label) {
                list.remove(i);
                changed = true;
                continue;
            }
        }
        let mut found = foldable(list, i, after, named);
        // `if (c) goto A; goto B;` ending an arm is `if (!c) goto B; goto A;`, which may fold on `A`.
        if found.is_none() {
            let kept = list[i].clone();
            if turned(&mut list[i]) {
                found = foldable(list, i, after, named);
                if found.is_none() {
                    list[i] = kept;
                }
            }
        }
        if let Some((k, label, then_jumps)) = found {
            let moved: Vec<Stmt> = list.drain(i + 1..k).collect();
            if let Stmt::If { then, els, .. } = &mut list[i] {
                let (jumps, other) = match then_jumps {
                    true => (then, els),
                    false => (els, then),
                };
                strip(jumps, label);
                other.extend(moved);
            }
            changed = true;
        }
        i += 1;
    }
    changed
}

/// Turns each arm of the `if` `stmt` that ends in `if (c) goto A; goto B;` into `if (!c) goto B; goto A;`; whether one was.
fn turned(stmt: &mut Stmt) -> bool {
    let Stmt::If { then, els, .. } = stmt else {
        return false;
    };
    let mut changed = false;
    for arm in [then, els] {
        let n = arm.len();
        if n < 2 {
            continue;
        }
        let (head, last) = arm.split_at_mut(n - 1);
        let (Some(Stmt::If { cond, then, els }), Stmt::Goto(b)) = (head.last_mut(), &mut last[0])
        else {
            continue;
        };
        let [Stmt::Goto(a)] = then.as_mut_slice() else {
            continue;
        };
        if !els.is_empty() {
            continue;
        }
        std::mem::swap(a, b);
        let test = std::mem::replace(cond, crate::ir::Expr::GuidEmpty);
        *cond = super::cond::negate(test);
        changed = true;
    }
    changed
}

/// Writes each `goto` of the body `list` of a loop or a switch to a label of `after`, where control goes once it leaves that construct, as a `break`; whether one was.
// Not in a loop or a switch inside it, whose `break` that would be.
fn broken(list: &mut [Stmt], after: &[Label]) -> bool {
    let mut changed = false;
    for stmt in list {
        match stmt {
            Stmt::Goto(label) if after.contains(label) => {
                *stmt = Stmt::Break;
                changed = true;
            }
            Stmt::If { then, els, .. } => {
                changed |= broken(then, after);
                changed |= broken(els, after);
            }
            _ => {}
        }
    }
    changed
}

/// Where the `if` at `list[i]` takes the statements after it as an arm: the end of those statements, the label its other arm jumps to, and whether that arm is `then`.
fn foldable(
    list: &[Stmt],
    i: usize,
    after: &[Label],
    named: &HashMap<Label, u32>,
) -> Option<(usize, Label, bool)> {
    let Stmt::If { then, els, .. } = &list[i] else {
        return None;
    };
    // The arm that jumps, and the other, which must run off its end into what moves.
    let found = [(then, els, true), (els, then, false)]
        .into_iter()
        .find_map(|(jumps, other, is_then)| {
            let label = match jumps.last() {
                Some(Stmt::Goto(label)) => *label,
                Some(Stmt::If { .. }) => last_goto(jumps)?,
                _ => return None,
            };
            jumps_only_to(jumps, label).then_some((label, is_then, other))
        })?;
    let (label, then_jumps, other) = found;
    let k = (i + 1..=list.len()).find(|&k| follow(list, k, after).contains(&label))?;
    // What moves runs only where the other arm runs off its end.
    let runs_on = k == i + 1 || other.is_empty() || !ends(other);
    (runs_on && movable(&list[i + 1..k], named)).then_some((k, label, then_jumps))
}

/// The label of the first `goto` at an end of `list`, through the last arms of `if`s.
fn last_goto(list: &[Stmt]) -> Option<Label> {
    match list.last()? {
        Stmt::Goto(label) => Some(*label),
        Stmt::If { then, els, .. } => last_goto(then).or_else(|| last_goto(els)),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
