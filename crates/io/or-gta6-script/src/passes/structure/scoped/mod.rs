//! Scoped: no `goto` enters a block from outside it, as C# lets none.
//!
//! A label is in scope in the block that holds it and the blocks inside that one, and the bodies
//! of one `switch` are one block. Where a `goto` stands outside the block of its label, the
//! construct around that block, in the innermost block that holds both, is written as the jumps
//! it stands for, and this goes on until every `goto` is in scope.

use crate::tree::{self, Case, Label, Stmt, Sugar};

use super::{cond, ends, exits};

/// The constructs one function may have written as jumps.
const ROUNDS: usize = 512;

#[cfg(test)]
mod tests;

/// Where a statement stands: its index in its list, and which list of it the next step goes into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Step {
    stmt: usize,
    inner: usize,
}

/// A block: the steps to the statement whose list it is, and that list, where every body of a `switch` is the list `0`.
type Block = (Vec<Step>, usize);

/// A label or a `goto` found: the steps to it, and the blocks it stands in, the outermost first.
struct Found {
    label: Label,
    steps: Vec<Step>,
    blocks: Vec<Block>,
}

/// Writes each construct a `goto` enters from outside as the jumps it stands for, until each `goto` is in scope or the construct is one no jump stands for; returns how many it wrote so.
pub(crate) fn scoped(body: &mut Vec<Stmt>) -> usize {
    let mut next = fresh(body);
    let mut made = 0;
    for _ in 0..ROUNDS {
        let Some(steps) = entered(body) else {
            break;
        };
        let (list, at) = list_at(body, &steps);
        match flattened(list[at].clone(), &mut next) {
            Some(jumps) => {
                list.splice(at..=at, jumps);
                made += 1;
            }
            None => break,
        }
    }
    made
}

/// The steps to the outermost construct a `goto` enters from outside, where that construct can be written as jumps.
fn entered(body: &[Stmt]) -> Option<Vec<Step>> {
    let (mut labels, mut gotos) = (Vec::new(), Vec::new());
    walk(
        body,
        &mut Vec::new(),
        &mut vec![(Vec::new(), 0)],
        &mut |found, goto| match goto {
            true => gotos.push(found),
            false => labels.push(found),
        },
    );
    let mut best: Option<Vec<Step>> = None;
    for goto in &gotos {
        for label in labels.iter().filter(|label| label.label == goto.label) {
            let shared = (label.blocks.iter())
                .zip(&goto.blocks)
                .take_while(|(a, b)| a == b)
                .count();
            if shared == label.blocks.len() {
                continue;
            }
            // The construct whose block holds the label, in the innermost block holding both.
            let steps = label.steps[..shared].to_vec();
            if !writable(body, &steps) {
                continue;
            }
            if best.as_ref().is_none_or(|best| steps.len() < best.len()) {
                best = Some(steps);
            }
        }
    }
    best
}

/// Whether the statement at `steps` is a construct [`flattened`] writes as jumps.
fn writable(body: &[Stmt], steps: &[Step]) -> bool {
    let mut list = body;
    for (n, step) in steps.iter().enumerate() {
        let Some(stmt) = list.get(step.stmt) else {
            return false;
        };
        if n + 1 == steps.len() {
            return matches!(
                stmt,
                Stmt::If { .. }
                    | Stmt::While { .. }
                    | Stmt::DoWhile { .. }
                    | Stmt::For { .. }
                    | Stmt::Switch { .. }
            );
        }
        let Some(inner) = nested(stmt).into_iter().nth(step.inner) else {
            return false;
        };
        list = inner;
    }
    false
}

/// Calls `f` on each label (`false`) and each `goto` (`true`) of `list`, with where it stands.
fn walk(
    list: &[Stmt],
    steps: &mut Vec<Step>,
    blocks: &mut Vec<Block>,
    f: &mut impl FnMut(Found, bool),
) {
    for (n, stmt) in list.iter().enumerate() {
        let found = |label: Label| Found {
            label,
            steps: steps.clone(),
            blocks: blocks.clone(),
        };
        match stmt {
            Stmt::Label(label) => f(found(*label), false),
            Stmt::Goto(label) => f(found(*label), true),
            _ => {}
        }
        let switch = matches!(stmt, Stmt::Switch { .. });
        for (inner, held) in nested(stmt).into_iter().enumerate() {
            let one = if switch { 0 } else { inner };
            let mut key = steps.clone();
            key.push(Step {
                stmt: n,
                inner: one,
            });
            let key = (key, one);
            steps.push(Step { stmt: n, inner });
            blocks.push(key);
            walk(held, steps, blocks, f);
            blocks.pop();
            steps.pop();
        }
    }
}

/// The lists of statements in `stmt`, in the order of [`tree::nested_mut`].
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

/// The list the last of `steps` stands in, and its index there.
fn list_at<'b>(body: &'b mut Vec<Stmt>, steps: &[Step]) -> (&'b mut Vec<Stmt>, usize) {
    let mut list = body;
    let (last, path) = match steps.split_last() {
        Some(split) => split,
        None => return (list, 0),
    };
    for step in path {
        let stmt = &mut list[step.stmt];
        list = match tree::nested_mut(stmt).into_iter().nth(step.inner) {
            Some(inner) => inner,
            // `entered` only names a path it walked.
            None => unreachable!("a step into a list the statement holds"),
        };
    }
    (list, last.stmt)
}

/// One past the highest `block_N` of `body`, where new labels are numbered from.
fn fresh(body: &[Stmt]) -> u32 {
    let mut high = 0u32;
    walk(body, &mut Vec::new(), &mut Vec::new(), &mut |found, _| {
        if let Label::Block(n) = found.label {
            high = high.max(n.saturating_add(1));
        }
    });
    high
}

/// The jumps a construct stands for: an `if` as a jump past its arm, a loop as jumps back to its head, a `switch` as one whose bodies jump to their statements after it.
fn flattened(stmt: Stmt, next: &mut u32) -> Option<Vec<Stmt>> {
    let mut label = || {
        let made = Label::Block(*next);
        *next = next.checked_add(1)?;
        Some(made)
    };
    let end = label()?;
    let mut out: Vec<Stmt> = Vec::new();
    match stmt {
        Stmt::If { cond, then, els } => {
            let other = match els.is_empty() {
                true => end,
                false => label()?,
            };
            let ran_off = !ends(&then);
            out.push(goes_if(cond::negate(cond), other));
            out.extend(then);
            if !els.is_empty() {
                if ran_off {
                    out.push(Stmt::Goto(end));
                }
                out.push(Stmt::Label(other));
                out.extend(els);
            }
        }
        Stmt::While { cond, mut body } => {
            let top = label()?;
            retarget(&mut body, Some(end), Some(top));
            out.push(Stmt::Label(top));
            if !exits::forever(&cond) {
                out.push(goes_if(cond::negate(cond), end));
            }
            back(&mut out, body, top);
        }
        Stmt::DoWhile { mut body, cond } => {
            let (top, test) = (label()?, label()?);
            retarget(&mut body, Some(end), Some(test));
            out.push(Stmt::Label(top));
            out.extend(body);
            out.push(Stmt::Label(test));
            out.push(goes_if(cond, top));
        }
        Stmt::For {
            init,
            cond,
            step,
            mut body,
        } => {
            let (top, stepped) = (label()?, label()?);
            retarget(&mut body, Some(end), Some(stepped));
            out.extend(init.map(|init| Stmt::Simple(*init)));
            out.push(Stmt::Label(top));
            if let Some(cond) = cond {
                out.push(goes_if(cond::negate(cond), end));
            }
            out.extend(body);
            out.push(Stmt::Label(stepped));
            out.extend(step.map(|step| Stmt::Simple(*step)));
            out.push(Stmt::Goto(top));
        }
        Stmt::Switch { value, cases } => {
            let mut heads = Vec::with_capacity(cases.len());
            let mut bodies = Vec::with_capacity(cases.len());
            let defaulted = cases.iter().any(|case| case.labels.contains(&None));
            for case in cases {
                let head = label()?;
                let mut body = case.body;
                retarget(&mut body, Some(end), None);
                heads.push(Case {
                    labels: case.labels,
                    body: vec![Stmt::Goto(head)],
                });
                bodies.push((head, body));
            }
            out.push(Stmt::Switch {
                value,
                cases: heads,
            });
            if !defaulted {
                out.push(Stmt::Goto(end));
            }
            for (head, body) in bodies {
                out.push(Stmt::Label(head));
                out.extend(body);
            }
        }
        _ => return None,
    }
    out.push(Stmt::Label(end));
    // A label made here that no jump names is not written.
    let named = |label: &Label| {
        let mut found = false;
        walk(&out, &mut Vec::new(), &mut Vec::new(), &mut |at, goto| {
            found |= goto && at.label == *label;
        });
        found
    };
    let unnamed: Vec<Label> = (out.iter())
        .filter_map(|stmt| match stmt {
            Stmt::Label(label @ Label::Block(n)) if *n >= end_number(end) => Some(*label),
            _ => None,
        })
        .filter(|label| !named(label))
        .collect();
    out.retain(|stmt| !matches!(stmt, Stmt::Label(label) if unnamed.contains(label)));
    Some(out)
}

/// The number of the first label [`flattened`] made.
fn end_number(end: Label) -> u32 {
    match end {
        Label::Block(n) => n,
        Label::At(_) => u32::MAX,
    }
}

/// `if (cond) goto label;`.
fn goes_if(cond: crate::ir::Expr, label: Label) -> Stmt {
    Stmt::If {
        cond,
        then: vec![Stmt::Goto(label)],
        els: Vec::new(),
    }
}

/// A loop's body and the jump back to its head where it runs off its end.
fn back(out: &mut Vec<Stmt>, body: Vec<Stmt>, top: Label) {
    let ran_off = !ends(&body);
    out.extend(body);
    if ran_off {
        out.push(Stmt::Goto(top));
    }
}

/// Writes each `break` and `continue` of `list` that leaves the construct `list` is a body of as a `goto` to `brk` and `cont`.
// ⚠ A loop takes both, a `switch` its `break`s, and a `foreach` both: those are left as they are.
fn retarget(list: &mut [Stmt], brk: Option<Label>, cont: Option<Label>) {
    for stmt in list {
        match stmt {
            Stmt::Break => {
                if let Some(brk) = brk {
                    *stmt = Stmt::Goto(brk);
                }
            }
            Stmt::Continue => {
                if let Some(cont) = cont {
                    *stmt = Stmt::Goto(cont);
                }
            }
            Stmt::If { then, els, .. } => {
                retarget(then, brk, cont);
                retarget(els, brk, cont);
            }
            Stmt::Switch { cases, .. } => {
                for case in cases {
                    retarget(&mut case.body, None, cont);
                }
            }
            Stmt::Sugar(sugar) => match &mut **sugar {
                Sugar::Group { .. } | Sugar::Throw(_) | Sugar::Foreach { .. } => {}
                other => {
                    for body in other.parts_mut().bodies {
                        retarget(body, brk, cont);
                    }
                }
            },
            _ => {}
        }
    }
}
