//! A run through the blocks: each statement in turn, each test, and where control goes next.

use super::*;

impl<'f> Machine<'f> {
    pub(super) fn stmt(&mut self, stmt: &Stmt) {
        match stmt {
            Stmt::Assign { target, value } => {
                let value = self.eval(value);
                let from = self.from.get();
                self.assign(*target, value, from);
            }
            Stmt::AssignMany { targets, values } => {
                let mut held = Vec::with_capacity(values.len());
                for value in values {
                    let value = self.eval(value);
                    held.push((value, self.from.get()));
                }
                for (target, (value, from)) in targets.iter().zip(held) {
                    self.assign(*target, value, from);
                }
            }
            Stmt::Store {
                kind,
                addr,
                offset,
                value,
            } => {
                let addr = self.eval(addr).one().wrapping_add(u64::from(*offset));
                let excused = made_up(value);
                let value = self.eval(value).one();
                let from = self.from.get();
                self.fields_written(addr, value, kind.bytes(), excused);
                self.write(addr, value, kind.bytes());
                // A frame cell stored to from its first byte holds the draw stored.
                if framed(addr) && addr & 7 == 0 {
                    self.holds_draw(addr, from);
                }
            }
            Stmt::StoreBytes {
                addr,
                offset,
                bytes,
                value,
            } => {
                if !self.sized(bytes.div_ceil(8)) {
                    return;
                }
                let addr = self.eval(addr).one().wrapping_add(u64::from(*offset));
                let excused = made_up(value);
                let mut cells = Vec::new();
                self.eval(value).push_to(&mut cells);
                for n in 0..bytes.div_ceil(8) {
                    let cell = cells.get(n as usize).copied().unwrap_or(0);
                    let at = addr.wrapping_add(8 * u64::from(n));
                    self.fields_written(at, cell, (*bytes - 8 * n).min(8), excused);
                    self.write(
                        addr.wrapping_add(8 * u64::from(n)),
                        cell,
                        (*bytes - 8 * n).min(8),
                    );
                }
            }
            Stmt::StoreF32Slots {
                addr,
                offset,
                value,
            } => {
                let addr = self.eval(addr).one().wrapping_add(u64::from(*offset));
                let mut cells = Vec::new();
                self.eval(value).push_to(&mut cells);
                for (n, cell) in cells.into_iter().enumerate() {
                    self.write(addr.wrapping_add(4 * n as u64), cell, 4);
                }
            }
            Stmt::ZeroBytes { addr, bytes } => {
                if !self.sized(bytes.div_ceil(8)) {
                    return;
                }
                let addr = self.eval(addr).one();
                for n in 0..bytes.div_ceil(8) {
                    self.write(
                        addr.wrapping_add(8 * u64::from(n)),
                        0,
                        (*bytes - 8 * n).min(8),
                    );
                }
            }
            Stmt::StepI32 { addr, offset, down } => {
                let addr = self.eval(addr).one().wrapping_add(u64::from(*offset));
                let old = self.read(addr, 4) as i32;
                let new = if *down {
                    old.wrapping_sub(1)
                } else {
                    old.wrapping_add(1)
                };
                self.write(addr, new as u32 as u64, 4);
            }
            Stmt::Eval(e) => {
                self.eval(e);
            }
        }
    }

    /// Whether the test a block ends in holds; a run that notes tests is left with the cells that would turn this one.
    pub(super) fn tested(&mut self, cond: &Expr) -> bool {
        self.tests.clear();
        if !self.tracks() {
            return self.truth(cond);
        }
        // The truth of a truth is that of what it tests, and the truth of a `!` its opposite.
        let (mut e, mut not) = (cond, false);
        loop {
            match e {
                Expr::Truth(inner) | Expr::Sugar { e: inner, .. } => e = &**inner,
                Expr::Unary {
                    op: UnOp::Not,
                    e: inner,
                } => {
                    not = !not;
                    e = &**inner;
                }
                _ => break,
            }
        }
        self.noting = true;
        let cell = self.eval(e).one();
        self.noting = false;
        // A draw tested as it is: zero turns it one way and one the other.
        if let Some((h, add)) = self.from.get() {
            let turned = u64::from(cell == 0);
            let chosen = plain(turned.wrapping_sub(add));
            self.tests.push((h, chosen, Turned::Zero));
        }
        (cell != 0) != not
    }

    /// Whether a turn towards `block` is one to note: a block that is wanted and that this run has not entered.
    pub(super) fn open(&self, block: BlockId) -> bool {
        let wanted = self.wanted.get(block) == Some(&true);
        wanted && self.run.reached.get(block) == Some(&false)
    }

    /// Whether the test of block `b` may be noted once more in this run, which is then counted.
    pub(super) fn notes(&mut self, b: BlockId) -> bool {
        match self.noted.get_mut(b) {
            Some(noted) if *noted < inputs::NOTES => {
                *noted += 1;
                true
            }
            _ => false,
        }
    }

    /// Keeps the cells noted for the test of block `b`, where the way it did not go is to a block wanted.
    fn turns_to(&mut self, b: BlockId, other: BlockId) {
        let tests = std::mem::take(&mut self.tests);
        if tests.is_empty() || !self.open(other) || !self.notes(b) {
            return;
        }
        for (draw, cell, by) in tests {
            if self.run.turns.len() < inputs::TURNS {
                self.run.turns.push(Turn {
                    to: other,
                    draw,
                    cell,
                    by,
                });
            }
        }
    }

    /// Notes, for a switch on the draw `from` that went to `to`, the cell that chooses each other case that is wanted.
    // ⚠ Every case is read each time: `notes` holds that to a few times a block a run.
    fn cases_to(
        &mut self,
        b: BlockId,
        from: Origin,
        cases: &[(i64, BlockId)],
        default: BlockId,
        to: BlockId,
    ) {
        if !self.notes(b) {
            return;
        }
        let (draw, add) = from;
        let mut last = to;
        for (value, block) in cases {
            if self.run.turns.len() >= inputs::TURNS {
                return;
            }
            // Cases side by side that go to one block are one turn.
            if *block != last && self.open(*block) {
                last = *block;
                self.run.turns.push(Turn {
                    to: *block,
                    draw,
                    cell: plain((*value as u64).wrapping_sub(add)),
                    by: Turned::Case,
                });
            }
        }
        // The default is chosen by a value past the greatest case.
        let past = cases.iter().map(|case| case.0).max();
        let past = past.map_or(0, |most| most.wrapping_add(1));
        let free = i64::from(past as i32) == past && cases.iter().all(|case| case.0 != past);
        if default != to && free && self.open(default) && self.run.turns.len() < inputs::TURNS {
            self.run.turns.push(Turn {
                to: default,
                draw,
                cell: plain((past as u64).wrapping_sub(add)),
                by: Turned::Case,
            });
        }
    }

    pub(super) fn go(&mut self) {
        let blocks = &self.f.cfg.blocks;
        let mut b = cfg::ENTRY;
        loop {
            let Some(block) = blocks.get(b) else {
                self.unsupported("a jump to no block");
                return;
            };
            if let Some(entered) = self.run.reached.get_mut(b) {
                *entered = true;
            }
            for stmt in &block.stmts {
                self.stmt(stmt);
                self.steps += 1;
            }
            self.steps += 1;
            let limits = self.limits;
            let over = self.steps > limits.steps || self.run.events.len() > limits.events;
            if over || self.run.unsupported.is_some() {
                self.run.cut = true;
                return;
            }
            match &block.term {
                Terminator::Jump(to) => b = *to,
                Terminator::Branch { cond, then, els } => {
                    let (to, other) = match self.tested(cond) {
                        true => (*then, *els),
                        false => (*els, *then),
                    };
                    self.turns_to(b, other);
                    b = to;
                }
                Terminator::Switch {
                    value,
                    cases,
                    default,
                } => {
                    let value = self.eval(value).one();
                    let from = self.from.get().filter(|_| self.tracks());
                    let value = i64::from(value as i32);
                    let case = cases.iter().find(|case| case.0 == value);
                    let to = case.map_or(*default, |case| case.1);
                    if let Some(from) = from {
                        self.cases_to(b, from, cases, *default, to);
                    }
                    b = to;
                }
                Terminator::Return(value) => {
                    let mut cells = Vec::new();
                    if let Some(value) = value {
                        match (self.f.head.returns, self.eval(value)) {
                            (Returns::Cell, value) => cells.push(value.one()),
                            (_, value) => value.push_to(&mut cells),
                        }
                    }
                    for cell in &cells {
                        self.kept(*cell, "returned");
                    }
                    if let [cell] = cells.as_slice() {
                        self.returned_object(*cell);
                    }
                    let cells = cells.into_iter().map(|cell| self.stated(cell)).collect();
                    self.run.events.push(Event::Return(cells));
                    return;
                }
                Terminator::Unreachable => {
                    self.run.events.push(Event::Unreachable);
                    return;
                }
            }
        }
    }
}
