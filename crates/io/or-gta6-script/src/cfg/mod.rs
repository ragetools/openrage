//! The control-flow form the passes work on: basic blocks of simple statements, each ending in
//! one terminator, and the lowering of the structured form into it.

use std::collections::{HashMap, HashSet};

use super::ir::{Expr, Head, Stmt, TypeKey};
use super::tree::{self, Label};

mod lowering;
pub use lowering::{flat, lower, lower_body};

/// A block's index in [`Cfg::blocks`].
pub type BlockId = usize;

/// The block a function starts in.
pub const ENTRY: BlockId = 0;

/// How control leaves a block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Terminator {
    Jump(BlockId),
    /// To `then` when `cond` holds, else to `els`.
    Branch {
        cond: Expr,
        then: BlockId,
        els: BlockId,
    },
    /// To the block of the case `value` equals as an `int`, else to `default`.
    Switch {
        value: Expr,
        cases: Vec<(i64, BlockId)>,
        default: BlockId,
    },
    Return(Option<Expr>),
    /// The listing's `throw`: control that reaches the end of the block has fallen off the bytecode.
    Unreachable,
}

impl Terminator {
    /// The blocks control may go to, each once, in the order the terminator names them.
    pub fn successors(&self) -> Vec<BlockId> {
        let mut out = Vec::new();
        let mut add = |b: BlockId| {
            if !out.contains(&b) {
                out.push(b);
            }
        };
        match self {
            Terminator::Jump(b) => add(*b),
            Terminator::Branch { then, els, .. } => {
                add(*then);
                add(*els);
            }
            Terminator::Switch { cases, default, .. } => {
                for (_, b) in cases {
                    add(*b);
                }
                add(*default);
            }
            Terminator::Return(_) | Terminator::Unreachable => {}
        }
        out
    }

    /// Replaces every block the terminator names by what `f` maps it to.
    pub fn retarget(&mut self, f: impl Fn(BlockId) -> BlockId) {
        match self {
            Terminator::Jump(b) => *b = f(*b),
            Terminator::Branch { then, els, .. } => {
                *then = f(*then);
                *els = f(*els);
            }
            Terminator::Switch { cases, default, .. } => {
                for (_, b) in cases.iter_mut() {
                    *b = f(*b);
                }
                *default = f(*default);
            }
            Terminator::Return(_) | Terminator::Unreachable => {}
        }
    }

    /// The condition, switch value or returned value, where there is one.
    pub fn expr(&self) -> Option<&Expr> {
        match self {
            Terminator::Branch { cond: e, .. } | Terminator::Switch { value: e, .. } => Some(e),
            Terminator::Return(e) => e.as_ref(),
            Terminator::Jump(_) | Terminator::Unreachable => None,
        }
    }

    pub fn expr_mut(&mut self) -> Option<&mut Expr> {
        match self {
            Terminator::Branch { cond: e, .. } | Terminator::Switch { value: e, .. } => Some(e),
            Terminator::Return(e) => e.as_mut(),
            Terminator::Jump(_) | Terminator::Unreachable => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    /// The bytecode offset the block starts at, where a listing label states it.
    pub at: Option<u32>,
    pub stmts: Vec<Stmt>,
    pub term: Terminator,
}

/// A function's blocks, in source order; block 0 is the entry.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cfg {
    pub blocks: Vec<Block>,
}

impl Cfg {
    pub fn successors(&self, b: BlockId) -> Vec<BlockId> {
        self.blocks[b].term.successors()
    }

    /// Which blocks control can reach from the entry.
    pub fn reachable(&self) -> Vec<bool> {
        let mut seen = vec![false; self.blocks.len()];
        let mut stack = Vec::new();
        if !self.blocks.is_empty() {
            stack.push(ENTRY);
        }
        while let Some(b) = stack.pop() {
            if !std::mem::replace(&mut seen[b], true) {
                stack.extend(self.successors(b));
            }
        }
        seen
    }

    /// The blocks that jump to each block, each once; only blocks the entry reaches are listed.
    pub fn predecessors(&self) -> Vec<Vec<BlockId>> {
        let reachable = self.reachable();
        let mut preds = vec![Vec::new(); self.blocks.len()];
        for (b, block) in self.blocks.iter().enumerate() {
            if reachable[b] {
                for s in block.term.successors() {
                    preds[s].push(b);
                }
            }
        }
        preds
    }

    /// The blocks the entry reaches, each after every block that leads to it but for a back edge.
    pub fn reverse_post_order(&self) -> Vec<BlockId> {
        let mut order = Vec::with_capacity(self.blocks.len());
        if self.blocks.is_empty() {
            return order;
        }
        let mut seen = vec![false; self.blocks.len()];
        seen[ENTRY] = true;
        // A block, its successors, and how many of them were taken.
        let mut stack = vec![(ENTRY, self.successors(ENTRY), 0usize)];
        while let Some(top) = stack.last_mut() {
            let (b, taken) = (top.0, top.2);
            top.2 += 1;
            match top.1.get(taken).copied() {
                Some(s) if seen[s] => {}
                Some(s) => {
                    seen[s] = true;
                    stack.push((s, self.successors(s), 0));
                }
                None => {
                    order.push(b);
                    stack.pop();
                }
            }
        }
        order.reverse();
        order
    }

    /// Each block's immediate dominator: the entry's is itself, an unreached block's is `None`.
    pub fn dominators(&self) -> Vec<Option<BlockId>> {
        let n = self.blocks.len();
        let mut idom: Vec<Option<BlockId>> = vec![None; n];
        if n == 0 {
            return idom;
        }
        let order = self.reverse_post_order();
        let mut rank = vec![usize::MAX; n];
        for (i, b) in order.iter().enumerate() {
            rank[*b] = i;
        }
        let preds = self.predecessors();
        idom[ENTRY] = Some(ENTRY);
        let mut changed = true;
        while changed {
            changed = false;
            for b in order.iter().copied().skip(1) {
                let mut new: Option<BlockId> = None;
                for p in preds[b].iter().copied() {
                    if idom[p].is_some() {
                        new = Some(match new {
                            Some(q) => intersect(&idom, &rank, p, q),
                            None => p,
                        });
                    }
                }
                if new.is_some() && idom[b] != new {
                    idom[b] = new;
                    changed = true;
                }
            }
        }
        idom
    }

    /// The simple statements of every block.
    pub fn statements(&self) -> usize {
        self.blocks.iter().map(|b| b.stmts.len()).sum()
    }
}

/// The nearest block that dominates both `a` and `b`, by the dominators found so far.
fn intersect(idom: &[Option<BlockId>], rank: &[usize], mut a: BlockId, mut b: BlockId) -> BlockId {
    while a != b {
        while rank[a] > rank[b] {
            match idom[a] {
                Some(up) => a = up,
                None => return b,
            }
        }
        while rank[b] > rank[a] {
            match idom[b] {
                Some(up) => b = up,
                None => return a,
            }
        }
    }
    a
}

/// Whether every path from the entry to `b` passes through `a`, by [`Cfg::dominators`]' answer.
pub fn dominates(idom: &[Option<BlockId>], a: BlockId, mut b: BlockId) -> bool {
    loop {
        if a == b {
            return true;
        }
        match idom.get(b).copied().flatten() {
            Some(up) if up != b => b = up,
            _ => return false,
        }
    }
}

/// A function in the control-flow form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Function {
    pub head: Head,
    pub cfg: Cfg,
}

/// Why a structured body does not lower.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum LowerError {
    #[error("{0} is defined twice")]
    DuplicateLabel(Label),
    #[error("a goto names {0}, which the function does not define")]
    UnknownLabel(Label),
    #[error("a `break` outside a loop or a switch")]
    StrayBreak,
    #[error("a `continue` outside a loop")]
    StrayContinue,
}

/// A run of blocks whose faults go to a handler, as a compiled program's tables state it.
// ⚠ No terminator leads to a handler, so `successors` and all that is built on it see none: a
// function that has regions is carried beside them and given to no pass.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Region {
    pub kind: RegionKind,
    /// The blocks the region protects.
    pub blocks: Vec<BlockId>,
    /// The block control goes to when one of them faults.
    pub handler: BlockId,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegionKind {
    /// Takes faults of the type named, any fault for `None`.
    Catch(Option<TypeKey>),
    /// Runs however the region is left.
    Finally,
}

#[cfg(test)]
mod tests;
