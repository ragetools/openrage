//! A call: the cells it is handed, what it changes and what it yields.

use super::*;

impl<'f> Machine<'f> {
    /// What the project states of the script function a call reaches.
    pub(super) fn signature(&self, callee: &Callee) -> Option<&'f Signature> {
        let key = match callee {
            Callee::Local { at, .. } => FunctionKey::new(self.f.head.program, *at),
            Callee::Import { program, at, .. } => FunctionKey::new(*program, *at),
            _ => return None,
        };
        self.project.signatures.get(&key)
    }

    pub(super) fn call(&mut self, callee: &Callee, args: &[Expr], returns: Option<u32>) -> Val {
        // ⚠ A call that states no cells yields those its callee's signature states: a pass that
        // writes them into the call must find the run it is held against made of the same cells.
        let stated = self.signature(callee);
        let returns = returns.or_else(|| stated.map(|held| held.returns));
        self.from.set(None);
        if returns.is_some_and(|cells| !self.sized(cells)) {
            return Val::One(0);
        }
        let mut cells = Vec::with_capacity(args.len());
        for arg in args {
            match (arg, self.eval(arg)) {
                // A call that states no count is passed where one cell goes.
                (Expr::Call { returns: None, .. }, value) => cells.push(value.one()),
                (_, value) => value.push_to(&mut cells),
            }
        }
        // What the call yields is its own draw, or none: never the last of its arguments'.
        self.from.set(None);
        let id = callee_id(callee);
        // What the project says of where each cell lands, held before the runtime reads any of them.
        let project = self.project;
        let script = match callee {
            Callee::Local { at, .. } => Some(FunctionKey::new(self.f.head.program, *at)),
            Callee::Import { program, at, .. } => Some(FunctionKey::new(*program, *at)),
            _ => None,
        };
        for (n, cell) in cells.iter().enumerate() {
            match (script, u32::try_from(n)) {
                (Some(to), Ok(n)) => self.handed_on(*cell, to, n),
                _ => self.kept(
                    *cell,
                    "handed to a callee the project follows no address into",
                ),
            }
        }
        // A call through a slot hands its cells to the function the slot holds on the type named, as a call by name does.
        let held = match callee {
            Callee::Virtual { ty, slot, .. } => {
                TypeKey::of_name(ty).and_then(|ty| project.slot(ty, *slot))
            }
            _ => script,
        };
        if let Some((to, signature)) = held.and_then(|to| Some((to, project.signatures.get(&to)?)))
        {
            let to = format!("func_{:06X} of program {:08X}", to.at(), to.program());
            self.typed_arguments(signature, &cells, &to);
        }
        // And to what every function of the slot's line states of the cells it passes.
        if let (Callee::Virtual { .. }, Some(to)) = (callee, held) {
            if let Some(params) = project.slot_params.get(&to) {
                let to = format!(
                    "the line of the slot func_{:06X} of program {:08X} fills",
                    to.at(),
                    to.program()
                );
                self.typed_cells(params, &cells, &to);
            }
        }
        // ⚠ A call by name only: a slot of an interface may hold the method of any type that
        // implements it, whatever type the project says the one it names is a member of.
        if let Some(to) = script {
            self.received_by(to, &cells);
        }
        if let Callee::Intrinsic { name, .. } = callee {
            // An intrinsic sees of each cell what the runtime reads of it, whatever it then does.
            for (n, cell) in cells.iter_mut().enumerate() {
                if let Some(ty) = read_as(name, n) {
                    *cell = cast(ty, *cell);
                }
            }
            if let Some(done) = self.on_array(name, &cells, returns) {
                return done;
            }
            // A conversion between integers is what the runtime computes of the cell, and nothing made up.
            if let Some(exact) = converted(name, cells.first().copied()) {
                return Val::One(exact);
            }
            let of_args = cells.iter().fold(id, |h, cell| mix2(h, typed(*cell)));
            // What the runtime computes comes out as the type it computed at.
            let shaped = |value: Val| match (yields_as(name), value) {
                (Some(ty), Val::One(cell)) => Val::One(cast(ty, cell)),
                (_, value) if name.starts_with("bytes_equal_") => Val::One(value.one() & 1),
                (_, value) => value,
            };
            match does(name) {
                Does::Works => return shaped(self.yielded(of_args, returns)),
                Does::Reads if name.starts_with("try_cast") => {
                    let given = cells.first().copied().unwrap_or(0);
                    // ⚠ The runtime yields the object only where it is of the type cast to: an
                    // object the run made is held to that, any other kept or not by the seed.
                    let to = name
                        .strip_prefix("try_cast<")
                        .and_then(|ty| ty.strip_suffix('>'));
                    let kept = match (self.object_type(given), to.and_then(TypeKey::of_name)) {
                        (Some(made), Some(to)) => self.fits(made, to),
                        _ => mix(of_args) & 1 == 1,
                    };
                    return Val::One(if kept { given } else { 0 });
                }
                // An array's length is fixed when it is made, so it is what the reference alone gives.
                Does::Reads if name == "array_length" => {
                    return shaped(self.yielded(of_args, returns))
                }
                Does::Reads => return shaped(self.yielded(mix2(of_args, self.calls), returns)),
                Does::Allocates => return Val::One(self.alloc(id)),
                Does::Calls => {}
            }
        }
        // A delegate bound is no call: what it holds is shown where it goes.
        if let Some((object, bound)) = self.binds(callee, &cells) {
            self.held.insert(object, bound);
            return self.yielded(mix2(mix2(self.seed, id), self.calls), returns);
        }
        for cell in &cells {
            if framed(*cell) {
                self.escape(*cell);
            }
        }
        let key = match callee {
            Callee::Local { at, .. } => Some(FunctionKey::new(self.f.head.program, *at)),
            Callee::Import { program, at, .. } => Some(FunctionKey::new(*program, *at)),
            _ => None,
        };
        if let Some(key) = key {
            let proved = self.project.widened_cells(&key);
            let off = |(cell, kind): &(&u32, &Kind)| {
                (cells.get(**cell as usize)).is_some_and(|v| widened(kind, *v) != *v)
            };
            if let (None, Some((cell, _))) = (self.run.unwidened, proved.iter().find(off)) {
                let handed = cells.get(*cell as usize).copied().unwrap_or_default();
                self.run.unwidened = Some((key, *cell, handed));
            }
        }
        let cells: Vec<u64> = cells.into_iter().map(|cell| self.stated(cell)).collect();
        let mut exposed: Vec<(u64, u64)> = (self.exposed().into_iter())
            .map(|addr| (self.shown_at(addr), addr))
            .collect();
        // In the order of the addresses as stated: two forms hold their temporaries in other places.
        exposed.sort_unstable();
        let mut seen = 0;
        for (at, addr) in &exposed {
            let cell = self.cell(*addr);
            seen = mix2(mix2(seen, *at), self.stated(cell));
        }
        self.run.events.push(Event::Call {
            callee: id,
            args: cells,
            seen,
        });
        let n = self.calls;
        self.calls += 1;
        let (shown, held, arrays) = (&self.shown, &self.held, &self.arrays);
        // What the function made and no event has shown is out of every callee's reach.
        let own = |addr: u64| match addr >> 56 {
            0xA6 => !shown.contains_key(&(addr & !0xFFFF)),
            0xA8 => (arrays.get(((addr >> 40) & 0xFFFF) as usize))
                .is_some_and(|array| held.contains_key(array)),
            _ => false,
        };
        self.cells.retain(|addr, _| framed(*addr) || own(*addr));
        for (at, addr) in exposed {
            let h = mix2(mix2(self.seed ^ 0xC10B, at), n);
            let new = self.draw(h);
            self.cells.insert(addr, new);
            self.holds_draw(addr, Some((h, 0)));
        }
        // ⚠ A function whose own code proves what its one cell is returns a cell widened as
        // that: a pass may read `f() != 0` as `f()`, or `as_u32(f())` as `f()`, on that proof,
        // which a made-up cell of any bits would deny. `check_blocks` holds the proof to the code.
        // So does a virtual call where every function its slot may reach proves the same.
        // ⚠ Not what only a natives list states: its word proves nothing a run may make up.
        let slot = match callee {
            Callee::Virtual { ty, slot, .. } => TypeKey::of_name(ty)
                .and_then(|ty| self.project.slot_target(ty, *slot))
                .and_then(|held| {
                    (!self.project.stated.slots.contains(&held))
                        .then(|| self.project.slot_results.get(&held))
                        .flatten()
                        .or_else(|| self.project.slot_widths.get(&held))
                })
                .cloned(),
            _ => None,
        };
        let stated =
            stated.filter(|_| script.is_none_or(|key| !self.project.stated.results.contains(&key)));
        let result_width = script.and_then(|key| self.project.result_widths.get(&key));
        // ⚠ The result of a native proved only ever tested for zero is another nonzero cell where
        // a run holds that proof to the code: a function that reads more of it does otherwise.
        let truth = self.proving == Proving::Truths
            && native_key(callee).is_some_and(|key| self.project.native_truths.contains(&key));
        match (stated, self.yielded(mix2(mix2(self.seed, id), n), returns)) {
            (Some(stated), Val::One(cell)) if stated.result != Kind::Unknown => {
                Val::One(widened(&stated.result, cell))
            }
            (_, Val::One(cell)) if result_width.is_some() => {
                Val::One(result_width.map_or(cell, |kind| widened(kind, cell)))
            }
            (None, Val::One(cell)) if slot.is_some() => {
                Val::One(slot.map_or(cell, |kind| widened(&kind, cell)))
            }
            (_, Val::One(cell)) if truth && cell as u8 != 0 => Val::One(2),
            (_, Val::One(cell)) => {
                if matches!(callee, Callee::Local { .. } | Callee::Import { .. }) {
                    self.run.unstated.insert(cell);
                }
                Val::One(cell)
            }
            (_, made) => made,
        }
    }

    /// The cells something yields: as many as it states, four where it states none.
    pub(super) fn yielded(&self, h: u64, returns: Option<u32>) -> Val {
        match returns {
            Some(1) => Val::One(self.draw(mix2(h, 0))),
            Some(cells) => Val::Many(
                (0..u64::from(cells))
                    .map(|k| self.draw(mix2(h, k)))
                    .collect(),
            ),
            None => Val::Many((0..4).map(|k| self.draw(mix2(h, k))).collect()),
        }
    }
}
