//! The ways into a function the calls type: the calls that reach it, a compiled program's functions, and the slots that may run it.

use super::*;

impl Handed<'_> {
    /// [`Handed::held`], of the calls too where `calls`.
    pub(super) fn reached(&self, f: &cfg::Function, calls: bool, found: &mut Found, at: &str) {
        let program = f.head.program;
        let changed = changed(f);
        let mut note = |e: &Expr| match e {
            Expr::FunctionRef { program, at: to } => {
                let key = FunctionKey::new(*program, *to);
                if self.any(&key) {
                    let why = format!("takes a reference to func_{to:06X}, a parameter of which the project types by its calls");
                    found.wrong("parameters the calls type, reached another way", at, &why);
                }
            }
            Expr::VirtualFunctionRef { ty, slot, .. } => {
                for key in self.runs(TypeKey::of(ty), *slot, found) {
                    let why = format!("takes a delegate of slot {slot}, which may run func_{:06X}, a parameter of which the project types by its calls", key.at());
                    found.wrong("parameters the calls type, reached another way", at, &why);
                }
            }
            Expr::Call { callee, args, .. } if calls => {
                let keys = match (project::signatures::key_of(program, callee), callee) {
                    (Some(key), _) => vec![key],
                    (None, Callee::Virtual { ty, slot, .. }) => {
                        let runs = self.runs(TypeKey::of_name(ty), *slot, found);
                        if !runs.is_empty() {
                            found.count(
                                "calls through a slot that may run a function the calls type",
                                1,
                            );
                        }
                        runs
                    }
                    _ => return,
                };
                for key in keys.into_iter().filter(|key| self.any(key)) {
                    self.call(f, &changed, key, args, found, at);
                }
            }
            _ => {}
        };
        for block in &f.cfg.blocks {
            for stmt in &block.stmts {
                stmt.each_expr(&mut |top| top.walk(&mut note));
            }
            if let Some(e) = block.term.expr() {
                e.walk(&mut note);
            }
        }
    }

    /// Holds every function of the compiled program at `path` as the index reads it: lifted, and taken through the first two passes where no fault leads to a handler; one that does not lift by what its instructions name.
    pub(super) fn compiled(&self, path: &Path) -> Found {
        let mut found = Found::default();
        let bytes = std::fs::read(path).expect("the file reads");
        if !bytes.starts_with(&[0; 4]) {
            found.count("files that are no program", 1);
            return found;
        }
        let stem = stem(path);
        let Some(Ok(program)) = caught(|| lift::read(&bytes, self.project)) else {
            found.wrong("programs refused", &stem, "does not read");
            return found;
        };
        let own = |at: u32| FunctionKey::new(program.program, at);
        let engine = program.entries.iter().map(|entry| entry.at);
        for at in engine.chain(program.main).chain(program.initialize) {
            if self.any(&own(at)) {
                let why = format!("the engine runs func_{at:06X}");
                found.wrong(
                    "parameters the calls type, reached another way",
                    &stem,
                    &why,
                );
            }
        }
        let Some(lifted) = caught(|| lift::program_in(&program, self.project)) else {
            found.wrong("panics", &stem, "the lifter panicked");
            return found;
        };
        let names = Names::default();
        let cx = Context::baseline(&names);
        for (row, one) in program.functions.iter().zip(lifted) {
            let at = format!("{stem}: func_{:06X}", row.at);
            let Ok(one) = one else {
                found.count("functions not lifted", 1);
                self.unlifted(&program, row, &mut found, &at);
                continue;
            };
            // ⚠ A reference a pass takes off as dead was still taken by the code as it is.
            self.reached(&one.function, false, &mut found, &at);
            let mut f = one.function;
            if one.regions.is_empty() {
                let mut stats = Stats::default();
                passes::values::run_in(&mut f, &cx, &mut stats);
                passes::types::run_in(&mut f, &cx, &mut stats);
            }
            found.count("functions lifted", 1);
            self.held(&f, &mut found, &at);
            self.returns(&f, &mut found, &at);
            self.slot_calls(&f, &mut found, &at);
            self.stores(&f, &mut found, &at);
        }
        found.keep(SHOWN);
        found
    }

    /// Holds a function that does not lift by what its instructions name: a function the calls type, or a slot that may run one, is reached by what no call read shows.
    fn unlifted(&self, program: &Program, row: &FunctionRow, found: &mut Found, at: &str) {
        let own = FunctionKey::new(program.program, row.at);
        if !self.result_types(&own).is_empty() {
            found.wrong(
                "results the project types, handed back another way",
                at,
                "does not lift",
            );
        }
        let what = "parameters the calls type, reached another way";
        let Ok(insns) = decode::function_in(program, self.project, row) else {
            let mut programs: Vec<u32> = program
                .imports
                .iter()
                .map(|import| import.program)
                .collect();
            programs.push(program.program);
            if self
                .project
                .handed
                .keys()
                .any(|key| programs.contains(&key.program()))
            {
                found.wrong(
                    what,
                    at,
                    "does not decode, and may call a function the calls type",
                );
            }
            return;
        };
        let mut named: Vec<FunctionKey> = Vec::new();
        let node = |e: &Expr, named: &mut Vec<FunctionKey>, found: &mut Found| match e {
            Expr::FunctionRef { program, at } => named.push(FunctionKey::new(*program, *at)),
            Expr::VirtualFunctionRef { ty, slot, .. } => {
                named.extend(self.runs(TypeKey::of(ty), *slot, found))
            }
            _ => {}
        };
        for op in insns.iter().flat_map(|insn| &insn.ops) {
            match op {
                Op::Call { callee, .. } | Op::Unsized { callee, .. } => {
                    named.extend(project::signatures::key_of(program.program, callee));
                    if let Callee::Virtual { ty, slot, .. } = callee {
                        named.extend(self.runs(TypeKey::of_name(ty), *slot, found));
                    }
                }
                Op::VirtualFunctionRef { ty, slot } => {
                    named.extend(self.runs(TypeKey::of(ty), *slot, found))
                }
                Op::Push { e, .. } => e.walk(&mut |e| node(e, &mut named, found)),
                _ => {}
            }
        }
        if let Some(key) = named.into_iter().find(|key| self.any(key)) {
            let why = format!("does not lift, and names func_{:06X}, a parameter of which the project types by its calls", key.at());
            found.wrong(what, at, &why);
        }
    }

    /// The functions a call through slot `slot` of `ty` may run that the project types a cell of by the calls; with no tables to say, a slot of a type the project holds is held as no way in.
    pub(super) fn runs(
        &self,
        ty: Option<TypeKey>,
        slot: u32,
        found: &mut Found,
    ) -> Vec<FunctionKey> {
        match self.dispatch {
            Some(dispatch) => dispatch.runs(ty, slot),
            None => {
                let held = ty.and_then(|ty| self.project.slot(ty, slot));
                if held.is_some_and(|key| self.any(&key)) {
                    found.wrong(
                        "parameters the calls type, reached another way",
                        "a call through a slot",
                        "may run a function the calls type, and no compiled programs say what else",
                    );
                }
                Vec::new()
            }
        }
    }

    /// Holds the arguments of one call that may run `key`, a function the project types a cell of by the calls.
    pub(super) fn call(
        &self,
        f: &cfg::Function,
        changed: &BTreeSet<u32>,
        key: FunctionKey,
        args: &[Expr],
        found: &mut Found,
        at: &str,
    ) {
        let mut cell = Some(0u32);
        for arg in args {
            let Some(start) = cell else {
                let why = format!(
                    "calls func_{:06X} with arguments whose cells are not said",
                    key.at()
                );
                found.wrong("parameters the calls type, reached another way", at, &why);
                break;
            };
            let width = print::cells_of(arg, &f.head);
            cell = width.and_then(|width| start.checked_add(width));
            if width != Some(1) {
                let parts = start..start.saturating_add(width.unwrap_or(0));
                if parts.clone().any(|part| self.typed(&key, part).is_some()) {
                    let why = format!(
                        "hands func_{:06X} part of a value of several cells",
                        key.at()
                    );
                    found.wrong("arguments the calls type a cell of no type", at, &why);
                }
                continue;
            }
            let Some(want) = self.typed(&key, start) else {
                if let Some(want) = self.plain(&key, start) {
                    found.count(
                        "arguments handed to parameters the calls type a plain kind",
                        1,
                    );
                    if let Some(why) = self.unlike(f, changed, arg, &want) {
                        let why = format!(
                            "hands func_{:06X} cell {start} {why}, where the project types it {want:?}",
                            key.at()
                        );
                        found.wrong(
                            "values of another kind handed to parameters the calls type a plain kind",
                            at,
                            &why,
                        );
                    }
                }
                continue;
            };
            found.count("arguments handed to parameters the calls type", 1);
            let refused = match arg {
                Expr::Const(c) if c.bits != 0 => Some("a constant"),
                Expr::Var(Var::Param(n)) if changed.contains(n) => {
                    Some("a parameter its function changes")
                }
                _ => None,
            };
            if let Some(what) = refused {
                let why = format!("hands func_{:06X} cell {start} {what}", key.at());
                found.wrong("arguments the calls type a cell of no type", at, &why);
                continue;
            }
            let Some(made) = self.made(f, changed, arg, 0) else {
                continue;
            };
            match self.project.is_a(made, want) {
                true => found.count("objects handed to parameters the calls type, held", 1),
                false => {
                    let why = format!("hands func_{:06X} cell {start} an object of {made}, which the project types {want}", key.at());
                    found.wrong(
                        "objects of another type handed to parameters the calls type",
                        at,
                        &why,
                    );
                }
            }
        }
        let given = cell.unwrap_or(u32::MAX);
        let mut cells = self.project.handed.get(&key).into_iter().flatten();
        if let Some(left) = cells.find(|n| **n >= given) {
            let why = format!("calls func_{:06X} with {given} cell(s), and the project types cell {left} by its calls", key.at());
            found.wrong("parameters the calls type, reached another way", at, &why);
        }
    }

    /// Holds each function a type's table holds in a slot that the project types a cell of by the calls: only in a slot the runtime itself never calls.
    // ⚠ The runtime calls a slot through a type of its own: any of its object type's, any of a
    // class of its own a line runs up through, and an interface's. Read off the tables apart from
    // the proof: the object type's slots are those any table holds one of the runtime's own
    // methods of the object type in.
    pub(super) fn slots(&self, found: &mut Found) {
        let Some(dispatch) = self.dispatch else {
            for (ty, facts) in &self.project.types {
                for (slot, function) in &facts.slots {
                    if self.any(function) {
                        let why = format!("fills slot {slot} with func_{:06X}, a parameter of which the project types by its calls, and no compiled programs say how the runtime reaches it", function.at());
                        found.wrong(
                            "parameters the calls type, reached another way",
                            &format!("{ty}"),
                            &why,
                        );
                    }
                }
            }
            return;
        };
        found.count(
            "slots of the runtime's object type, by its tables",
            u64::from(dispatch.object_slots),
        );
        for rows in dispatch.rows.values() {
            for row in rows {
                for (slot, held) in (0u32..).zip(&row.vtable) {
                    let Entry::Function(function) = held else {
                        continue;
                    };
                    if !self.any(function) {
                        continue;
                    }
                    found.count("slots holding a function the calls type", 1);
                    let place = format!("{}", row.key);
                    let why = match dispatch.reaches(row, slot) {
                        Some(how) => how,
                        None => continue,
                    };
                    let why = format!("holds func_{:06X} in slot {slot}, {why}", function.at());
                    found.wrong(
                        "parameters the calls type, reached by the runtime",
                        &place,
                        &why,
                    );
                }
            }
        }
    }
}
