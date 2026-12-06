//! The holds of results, of calls through a slot and of stores into fields, and the census of the fields reference stores reach.

use super::*;

impl Handed<'_> {
    /// Holds every `return` of `f` to the plain kind the rounds type its result, where they do and not on a natives list's word.
    fn plain_returns(&self, f: &cfg::Function, found: &mut Found, at: &str) {
        let own = FunctionKey::new(f.head.program, f.head.at);
        let project = self.project;
        let held = project
            .signatures
            .get(&own)
            .filter(|held| held.returns == 1);
        let rounds = project.returned.contains(&own) && !project.stated.results.contains(&own);
        let Some(want) = held
            .map(|held| &held.result)
            .filter(|kind| rounds && plain_kind(kind))
        else {
            return;
        };
        let changed = changed(f);
        for block in &f.cfg.blocks {
            let Terminator::Return(value) = &block.term else {
                continue;
            };
            found.count("returns of results the rounds type a plain kind", 1);
            let why = match value {
                None => Some("returns no value".to_owned()),
                Some(value) => self.unlike(f, &changed, value, want),
            };
            if let Some(why) = why {
                let why = format!("{why}, where the project types its result {want:?}");
                found.wrong(
                    "values of another kind handed back as results the rounds type a plain kind",
                    at,
                    &why,
                );
            }
        }
    }

    /// Holds every `return` of `f` to each type the project says its result is: a constant other than null, or an object the code proves of another type, fails.
    pub(super) fn returns(&self, f: &cfg::Function, found: &mut Found, at: &str) {
        self.plain_returns(f, found, at);
        let own = FunctionKey::new(f.head.program, f.head.at);
        let wants = self.result_types(&own);
        if wants.is_empty() {
            return;
        }
        found.count("functions whose result the project types an object", 1);
        let changed = changed(f);
        for block in &f.cfg.blocks {
            let Terminator::Return(value) = &block.term else {
                continue;
            };
            found.count("returns of results the project types", 1);
            let Some(value) = value else {
                found.wrong(
                    "results the project types, handed back another way",
                    at,
                    "returns no value",
                );
                continue;
            };
            if let Some(bits) = constant(value).filter(|bits| *bits != 0) {
                let why = format!("returns {bits:#X}, where the project types its result");
                found.wrong(
                    "constants handed back as results the project types",
                    at,
                    &why,
                );
                continue;
            }
            let Some(made) = self.made(f, &changed, value, 0) else {
                continue;
            };
            for want in &wants {
                match self.fits(made, exact(value), *want) {
                    Fit::Held => {
                        found.count("objects handed back as results the project types, held", 1)
                    }
                    Fit::Open => found.count(
                        "objects handed back as results the project types, of a type some objects under which are of it",
                        1,
                    ),
                    Fit::Not => {
                        let why = format!("returns an object of {made}, where the project types its result {want}");
                        found.wrong(
                            "objects of another type handed back as results the project types",
                            at,
                            &why,
                        );
                    }
                }
            }
        }
    }

    /// Holds each call through a slot whose line the project types the result of: every function the tables say the call may run hands back an object of that type, and the runtime's own runs none.
    pub(super) fn slot_calls(&self, f: &cfg::Function, found: &mut Found, at: &str) {
        let project = self.project;
        let mut note = |e: &Expr| {
            let Expr::Call {
                callee: Callee::Virtual { ty, slot, .. },
                returns: None | Some(1),
                ..
            } = e
            else {
                return;
            };
            let Some(ty) = TypeKey::of_name(ty) else {
                return;
            };
            let Some(want) = project
                .slot_result(ty, *slot)
                .and_then(|kind| self.object(kind))
            else {
                return;
            };
            found.count(
                "calls through a slot whose line's result the project types",
                1,
            );
            let Some(dispatch) = self.dispatch else {
                found.wrong(
                    "calls through a slot whose line's result the project types, unheld",
                    at,
                    "no compiled programs say what the call may run",
                );
                return;
            };
            for entry in dispatch.entries(ty, *slot) {
                let why = match entry {
                    // No object is of a type whose table leaves the slot empty.
                    Entry::Empty => continue,
                    Entry::Runtime(of) => {
                        format!("through slot {slot} of {ty}, which may run a method of the runtime's type {of}")
                    }
                    Entry::Function(g) => {
                        let types = self.result_types(&g);
                        if types.iter().any(|held| project.is_a(*held, want)) {
                            found.count("functions a call through such a slot may run, held", 1);
                            continue;
                        }
                        format!("through slot {slot} of {ty}, which may run func_{:06X} of program {:08X}, whose result the project does not type {want}", g.at(), g.program())
                    }
                };
                found.wrong(
                    "calls through a slot whose line's result the project types that may run another",
                    at,
                    &why,
                );
            }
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

    /// Holds each store of a reference through a base the check types to the type the project says the field it lands in holds; counts those through a base it types nothing of.
    pub(super) fn stores(&self, f: &cfg::Function, found: &mut Found, at: &str) {
        let project = self.project;
        let changed = changed(f);
        for stmt in f.cfg.blocks.iter().flat_map(|block| &block.stmts) {
            let Stmt::Store {
                kind: StoreKind::Ref,
                addr,
                offset,
                value,
            } = stmt
            else {
                continue;
            };
            found.count("reference stores", 1);
            let Some((base, offset)) = folded(addr, *offset) else {
                found.count(
                    "reference stores through an address moved by what is no constant",
                    1,
                );
                continue;
            };
            let Some(ty) = self.made(f, &changed, base, 0) else {
                found.count(
                    "reference stores through a base the check types nothing of",
                    1,
                );
                if let Ok(mut offsets) = self.unresolved.lock() {
                    offsets.insert(offset);
                }
                continue;
            };
            found.count("reference stores through a base the check types", 1);
            let field = project.field(ty, offset).filter(|field| field.bytes == 8);
            let Some(want) = field.and_then(|field| self.object(&field.kind)) else {
                continue;
            };
            found.count("reference stores to a field the project types", 1);
            if let Some(bits) = constant(value).filter(|bits| *bits != 0) {
                let why = format!(
                    "stores {bits:#X} at {offset:#X} of {ty}, a field the project types {want}"
                );
                found.wrong("constants stored to fields the project types", at, &why);
                continue;
            }
            let Some(made) = self.made(f, &changed, value, 0) else {
                continue;
            };
            match self.fits(made, exact(value), want) {
                Fit::Held => found.count("objects stored to fields the project types, held", 1),
                Fit::Open => found.count(
                    "objects stored to fields the project types, of a type some objects under which are of it",
                    1,
                ),
                Fit::Not => {
                    let why = format!("stores an object of {made} at {offset:#X} of {ty}, a field the project types {want}");
                    found.wrong(
                        "objects of another type stored to fields the project types",
                        at,
                        &why,
                    );
                }
            }
        }
    }

    /// Whether an object the code proves of `made` is of `want`: held where `made` is one; where the code proves only that it is of `made` or a type under it, open where a type under `made` may be one, being under a class `want` is under or `want` being an interface.
    pub(super) fn fits(&self, made: TypeKey, exact: bool, want: TypeKey) -> Fit {
        if self.project.is_a(made, want) {
            return Fit::Held;
        }
        let interface = (self.project.types.get(&want)).is_some_and(|facts| facts.base.is_none());
        match !exact && (interface || self.project.is_a(want, made)) {
            true => Fit::Open,
            false => Fit::Not,
        }
    }

    /// Counts the reference fields the project holds, and those at an offset some reference store through a base the check types nothing of writes.
    pub(super) fn fields_census(&self, found: &mut Found) {
        let offsets = match self.unresolved.lock() {
            Ok(offsets) => offsets.clone(),
            Err(_) => return,
        };
        for field in self.project.fields.values().flatten() {
            if field.bytes != 8 {
                continue;
            }
            let hit = offsets.contains(&field.offset);
            match (&field.kind, hit) {
                (Kind::Pointer, false) => found.count("fields of no type of reference", 1),
                (Kind::Pointer, true) => found.count("fields of no type of reference, at an offset a store through an untyped base writes", 1),
                (Kind::Object(_), false) => found.count("fields typed an object", 1),
                (Kind::Object(_), true) => found.count("fields typed an object, at an offset a store through an untyped base writes", 1),
                _ => {}
            }
        }
        found.count(
            "offsets reference stores through an untyped base write at",
            offsets.len() as u64,
        );
    }
}
