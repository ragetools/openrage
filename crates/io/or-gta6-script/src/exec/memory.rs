//! The memory a run reads and writes: frame cells, the made-up cells behind addresses, the function's own arrays and what an event shows of them.

use super::*;

impl<'f> Machine<'f> {
    /// The cell made up for draw `h`: the one chosen for it, where one is.
    // ⚠ A chosen cell is as much an input as a made-up one: every form is run on the same.
    pub(super) fn draw(&self, h: u64) -> u64 {
        self.from.set(Some((h, 0)));
        match self.forced.get(&h) {
            Some(cell) => *cell,
            None => made(h),
        }
    }

    /// Whether the run notes the cells that would turn its tests.
    pub(super) fn tracks(&self) -> bool {
        !self.wanted.is_empty()
    }

    /// Says that frame cell `addr` now holds `from`, or nothing a draw made.
    pub(super) fn holds_draw(&mut self, addr: u64, from: Option<Origin>) {
        if !self.tracks() {
            return;
        }
        match from {
            Some(from) => self.origins.insert(addr, from),
            None => self.origins.remove(&addr),
        };
    }

    /// Whether a value of `cells` cells is made; one of more than [`CELLS`] is what the oracle does not run.
    pub(super) fn sized(&mut self, cells: u32) -> bool {
        if cells > CELLS {
            self.unsupported("a value of more cells than the oracle makes");
        }
        cells <= CELLS
    }

    pub(super) fn cell(&self, addr: u64) -> u64 {
        if let Some(cell) = self.cells.get(&addr) {
            return *cell;
        }
        match addr >> 56 {
            0xA1 | 0xA3 => 0,
            // ⚠ A parameter the project proves every caller hands an `int` widened by its sign is
            // one: each caller is held to that where its own run is checked.
            0xA2 => {
                let own = u32::try_from((addr - PARAMS) / 8).ok();
                let pointer = own.filter(|n| addr & 7 == 0 && self.pointers.contains_key(n));
                if let Some(n) = pointer {
                    return pointer_of(n);
                }
                let cell = self.draw(mix2(self.seed, addr));
                match self.widened_param(addr) {
                    Some(kind) => widened(&kind, cell),
                    None => cell,
                }
            }
            // A new object is zeroes until a callee has had it.
            0xA6 => match self.shown.get(&(addr & !0xFFFF)) {
                Some(id) => self.draw(mix2(
                    mix2(self.seed, HEAP | (id << 16) | (addr & 0xFFFF)),
                    self.calls,
                )),
                None => 0,
            },
            // An element of an array is zero until a callee has had the array.
            0xA8 => {
                let array = self.arrays.get(((addr >> 40) & 0xFFFF) as usize);
                match array.and_then(|array| self.shown.get(array)) {
                    Some(id) => {
                        let at = ELEMENTS | ((id & 0xFFFF) << 40) | (addr & ELEMENT_BITS);
                        self.draw(mix2(mix2(self.seed, at), self.calls))
                    }
                    None => 0,
                }
            }
            _ => self.draw(mix2(mix2(self.seed, addr), self.calls)),
        }
    }

    /// The number of the array `addr` is an element of, where it is one no event has shown.
    pub(super) fn held_element(&self, addr: u64) -> Option<u32> {
        if addr >> 56 != ELEMENTS >> 56 {
            return None;
        }
        let slot = ((addr >> 40) & 0xFFFF) as u32;
        let array = self.arrays.get(slot as usize)?;
        self.held.contains_key(array).then_some(slot)
    }

    /// The address of element `index` of the array numbered `slot`, where the index is one an element is held at.
    pub(super) fn element(&self, slot: u32, index: u64) -> Option<u64> {
        let index = index as i64;
        let held = (0..1 << 24).contains(&index);
        held.then(|| ELEMENTS | (u64::from(slot) << 40) | ((index as u64) << 16))
    }

    /// Notes the cells a write of `bytes` bytes at `addr` touched in the array numbered `slot`.
    pub(super) fn wrote(&mut self, slot: u32, addr: u64, bytes: u32) {
        let last = addr.wrapping_add(u64::from(bytes.max(1)) - 1);
        let cells = self.written.entry(slot).or_default();
        cells.insert(addr & !7);
        cells.insert(last & !7);
    }

    /// What an intrinsic does to an array the function made, where that is held otherwise than as a call: `None` where it is not.
    // ⚠ A write of an element is held only while no event has shown the array: once a callee may
    // hold it, another reference to it may be any cell, so the write is a call again.
    pub(super) fn on_array(
        &mut self,
        name: &str,
        cells: &[u64],
        returns: Option<u32>,
    ) -> Option<Val> {
        let base = name.split('<').next().unwrap_or(name);
        let slot = *self.array_slots.get(cells.first()?)?;
        if base == "array_length" {
            let length = self.lengths.get(slot as usize).copied();
            return length
                .filter(|_| cells.len() == 1 && returns == Some(1))
                .map(Val::One);
        }
        let at = self.element(slot, *cells.get(1)?)?;
        if base == "array_element_address" {
            return (cells.len() == 2 && returns == Some(1)).then_some(Val::One(at));
        }
        if base == "array_get_value" {
            let n = returns.filter(|n| *n >= 1 && cells.len() == 2)?;
            let read = (0..u64::from(n)).map(|k| self.read(at.wrapping_add(8 * k), 8));
            return Some(Val::Many(read.collect()));
        }
        if let Some(ty) = base.strip_prefix("array_get_").and_then(Scalar::from_name) {
            let one = cells.len() == 2 && returns == Some(1);
            return one.then(|| Val::One(cast(ty, self.read(at, ty.bytes()))));
        }
        let kind = base.strip_prefix("array_set_")?;
        let values = cells.get(2..)?;
        let bytes = match (kind, values.len()) {
            ("u8", 1) => 1,
            ("u16", 1) => 2,
            ("u32", 1) => 4,
            ("u64" | "ref", 1) => 8,
            ("slots", n) if n >= 1 => 8,
            _ => return None,
        };
        // An address of the frame's, or one a proof follows, kept in the array would leave unseen.
        let addresses = values
            .iter()
            .any(|value| framed(*value) || pointed(*value).is_some());
        if returns != Some(0) || addresses || self.held_element(at).is_none() {
            return None;
        }
        for (k, value) in (0u64..).zip(values) {
            let addr = at.wrapping_add(8 * k);
            self.put(addr, *value, bytes);
            self.wrote(slot, addr, bytes);
        }
        Some(Val::Many(Vec::new()))
    }

    /// The delegate a call of a builtin binds and what it is bound to, where the call is the constructor of a delegate the function made and nothing has shown.
    // No name is asked: an object of a builtin type, handed fresh with a target and a function
    // reference to a builtin of that same type, is what only the runtime's delegate is made by.
    pub(super) fn binds(&self, callee: &Callee, cells: &[u64]) -> Option<(u64, Held)> {
        let Callee::Builtin { ty, .. } = callee else {
            return None;
        };
        let [object, target, function] = cells else {
            return None;
        };
        let fresh = !self.shown.contains_key(object) && !self.held.contains_key(object);
        let own = self.builtins.get(object) == Some(ty);
        // A target that is an address of the frame's would reach a callee unseen.
        let target_kept = !framed(*target) && pointed(*target).is_none();
        let bound = fresh && own && target_kept && self.refs.contains(function);
        bound.then_some((
            *object,
            Held::Delegate {
                target: *target,
                function: *function,
            },
        ))
    }

    /// Whether `addr` is the cell of a parameter the project proves every caller hands an `int` widened by its sign.
    fn widened_param(&self, addr: u64) -> Option<Kind> {
        let own = FunctionKey::new(self.f.head.program, self.f.head.at);
        let cell = u32::try_from((addr - PARAMS) / 8).ok()?;
        let mut proved = self.project.widened_cells(&own);
        (addr & 7 == 0).then(|| proved.remove(&cell))?
    }

    /// A cell as an event states it: an object, an element of an array or a temporary's address, by the order it was first shown in; an object of the function's it first shows has what it holds shown as an event of its own.
    pub(super) fn stated(&mut self, cell: u64) -> u64 {
        let stated = self.numbered(cell);
        self.unveil();
        stated
    }

    /// [`stated`](Self::stated), leaving the contents of what it first shows to [`unveil`](Self::unveil).
    pub(super) fn numbered(&mut self, cell: u64) -> u64 {
        match cell >> 56 {
            0xA6 => {
                let base = cell & !0xFFFF;
                let next = self.shown.len() as u64 + 1;
                let fresh = !self.shown.contains_key(&base);
                let id = *self.shown.entry(base).or_insert(next);
                if fresh && self.held.contains_key(&base) {
                    self.unveiling.push(base);
                }
                HEAP | (id << 16) | (cell & 0xFFFF)
            }
            0xA3 => {
                let next = self.temps.len() as u64 + 1;
                let id = *self.temps.entry(cell & !TEMP_CELLS).or_insert(next);
                TEMPS | (id << 20) | (cell & TEMP_CELLS)
            }
            // An element's address shows the array it is in.
            0xA8 => match self.arrays.get(((cell >> 40) & 0xFFFF) as usize).copied() {
                Some(array) => {
                    let id = (self.numbered(array) >> 16) & 0xFFFF;
                    ELEMENTS | (id << 40) | (cell & ELEMENT_BITS)
                }
                None => cell,
            },
            _ => cell,
        }
    }

    /// Pushes, for each object of the function's that was just shown for the first time, what it holds, as an event before the one that shows it.
    fn unveil(&mut self) {
        // Each object leaves `held` as it is taken, and none goes back: the loop ends.
        while let Some(base) = self.unveiling.pop() {
            let Some(held) = self.held.remove(&base) else {
                continue;
            };
            let object = self.numbered(base);
            let event = match held {
                Held::Delegate { target, function } => Event::Bound {
                    object,
                    target: self.numbered(target),
                    function,
                },
                Held::Array(slot) => {
                    let written = self.written.remove(&slot).unwrap_or_default();
                    let mut elements = Vec::with_capacity(written.len());
                    for addr in written {
                        let cell = self.cell(addr);
                        elements.push((addr & ELEMENT_BITS, self.numbered(cell)));
                    }
                    Event::Filled {
                        array: object,
                        elements,
                    }
                }
            };
            self.run.events.push(event);
        }
    }

    /// A frame address as an event would state it, where one has shown it; else as it is.
    pub(super) fn shown_at(&self, addr: u64) -> u64 {
        match (addr >> 56, self.temps.get(&(addr & !TEMP_CELLS))) {
            (0xA3, Some(id)) => TEMPS | (id << 20) | (addr & TEMP_CELLS),
            _ => addr,
        }
    }

    pub(super) fn read(&self, addr: u64, bytes: u32) -> u64 {
        if addr & 7 == 0 && bytes == 8 {
            return self.cell(addr);
        }
        let mut bits = 0u64;
        for i in 0..u64::from(bytes.min(8)) {
            let at = addr.wrapping_add(i);
            let byte = (self.cell(at & !7) >> ((at & 7) * 8)) & 0xFF;
            bits |= byte << (i * 8);
        }
        // Bytes of two made-up cells must not come together as an address of the frame's.
        match framed(addr) {
            true => bits,
            false => plain(bits),
        }
    }

    /// Writes the low `bytes` bytes of `value`; a write outside the frame is an event.
    pub(super) fn write(&mut self, addr: u64, value: u64, bytes: u32) {
        let bytes = bytes.min(8);
        // An element of an array no event has shown is the function's own, as a frame cell is,
        // until an address that must not leave unseen is written to it.
        if let Some(slot) = self.held_element(addr) {
            let address = framed(value) || pointed(value).is_some();
            if !(bytes == 8 && address) {
                self.put(addr, value, bytes);
                self.wrote(slot, addr, bytes);
                return;
            }
            if let Some(array) = self.arrays.get(slot as usize).copied() {
                self.stated(array);
            }
        }
        self.touched(addr, bytes);
        if !framed(addr) && bytes == 8 {
            self.kept(value, "stored");
        }
        if framed(addr) && self.tracks() {
            self.origins.remove(&(addr & !7));
            let last = addr.wrapping_add(u64::from(bytes.max(1)) - 1);
            self.origins.remove(&(last & !7));
        }
        if !framed(addr) {
            let value = match bytes {
                8 => value,
                n => value & ((1u64 << (n * 8)) - 1),
            };
            if framed(value) && bytes == 8 {
                self.escape(value);
            }
            let (addr, value) = (self.stated(addr), self.stated(value));
            self.run.events.push(Event::Store { addr, bytes, value });
        }
        self.put(addr, value, bytes);
    }

    /// Writes the low `bytes` bytes of `value` at `addr`, as no event.
    pub(super) fn put(&mut self, addr: u64, value: u64, bytes: u32) {
        if addr & 7 == 0 && bytes == 8 {
            self.cells.insert(addr, value);
            return;
        }
        for i in 0..u64::from(bytes.min(8)) {
            let at = addr.wrapping_add(i);
            let shift = (at & 7) * 8;
            let old = self.cell(at & !7);
            let new = (old & !(0xFF << shift)) | (((value >> (i * 8)) & 0xFF) << shift);
            self.cells.insert(at & !7, new);
        }
    }

    /// Notes that an address of the frame's went where a callee may find it.
    pub(super) fn escape(&mut self, addr: u64) {
        let lower = |low: &mut Option<u64>, n: u64| *low = Some(low.map_or(n, |old| old.min(n)));
        match addr >> 56 {
            0xA1 => {
                self.out_locals.insert((addr - LOCALS) / 8);
            }
            0xA2 => lower(&mut self.low_param, (addr - PARAMS) / 8),
            0xA3 => {
                let base = addr & !TEMP_CELLS;
                let cell = (addr & TEMP_CELLS) / 8;
                let low = self.low_temps.entry(base).or_insert(cell);
                *low = (*low).min(cell);
            }
            _ => {}
        }
    }

    /// The frame cells a callee can reach.
    pub(super) fn exposed(&self) -> Vec<u64> {
        let mut cells = Vec::new();
        let frame = u64::from(self.f.head.locals);
        let mut reached = 0;
        for out in &self.out_locals {
            // A local proved one cell wide is reached alone; any other up to the next such local.
            let single = u32::try_from(*out).is_ok_and(|n| self.singles.contains(&n));
            let above = u32::try_from(*out + 1).ok();
            let next = above.and_then(|above| self.singles.range(above..).next().copied());
            let end = match (single, next) {
                (true, _) => *out + 1,
                (false, Some(next)) => u64::from(next).min(frame),
                (false, None) => frame,
            };
            cells.extend(((*out).max(reached)..end).map(|n| LOCALS + 8 * n));
            reached = reached.max(end);
        }
        if let Some(low) = self.low_param {
            cells.extend((low..u64::from(self.f.head.params)).map(|n| PARAMS + 8 * n));
        }
        for (base, low) in &self.low_temps {
            let width = self.widths.get(base).copied().unwrap_or(1) as u64;
            cells.extend((*low..width.max(*low + 1)).map(|n| base + 8 * n));
        }
        cells
    }

    pub(super) fn width(&self, var: Var) -> Option<usize> {
        let info = self.f.head.vars.get(&var)?;
        let temporary = var.is_temporary();
        match (&info.kind, info.width) {
            (_, Width::Cells) if temporary => {
                Some(self.widths.get(&var_addr(var)).copied().unwrap_or(1))
            }
            (Kind::Aggregate(cells), _) => Some((*cells).min(CELLS) as usize),
            // A struct held in place, a parameter as much as a local.
            (Kind::Value { cells, .. }, Width::Cells) => Some((*cells).min(CELLS) as usize),
            (Kind::Vector | Kind::Handle, Width::Cells) => Some(2),
            _ => None,
        }
    }

    /// Gives `target` the value `value`, which is the draw `from` where it is one.
    pub(super) fn assign(&mut self, target: Var, value: Val, from: Option<Origin>) {
        let addr = var_addr(target);
        if matches!(target, Var::Global { .. }) {
            self.write(addr, value.one(), 8);
            return;
        }
        if self.width(target).is_none() {
            self.cells.insert(addr, value.one());
            self.holds_draw(addr, from);
            return;
        }
        let cells = match value {
            Val::One(cell) => vec![cell],
            Val::Many(cells) => cells,
        };
        if target.is_temporary() {
            self.widths.insert(addr, cells.len());
        }
        for (n, cell) in cells.into_iter().enumerate() {
            self.cells.insert(addr + 8 * n as u64, cell);
            self.holds_draw(addr + 8 * n as u64, None);
        }
    }

    pub(super) fn alloc(&mut self, what: u64) -> u64 {
        let count = self.allocs.entry(what).or_insert(0);
        *count += 1;
        HEAP | ((what & 0xFF_FFFF) << 32) | ((*count & 0xFFFF) << 16)
    }
}
