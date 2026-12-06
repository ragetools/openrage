//! What a call through a slot runs, as the compiled programs' own tables say.

use super::*;

impl Dispatch {
    /// The tables of every compiled program of the folder [`PROGRAMS`] names, the types of `project` naming what each imports.
    pub(super) fn of(paths: &[PathBuf], project: &Project, handed: &Handed<'_>) -> Dispatch {
        use crate::program::SlotRow;
        let mut rows: BTreeMap<TypeKey, Vec<Row>> = BTreeMap::new();
        let mut object_slots = 0u32;
        for path in paths {
            let bytes = std::fs::read(path).expect("a compiled program reads");
            let Ok(program) = Program::read(&bytes) else {
                continue;
            };
            let key_of = |id: u32| -> Option<TypeKey> {
                if id & 0x8000_0000 != 0 {
                    return Some(TypeKey(u64::from(id)));
                }
                let own = program
                    .imports
                    .iter()
                    .all(|import| !import.types.contains(&id));
                match own {
                    true => program.types.get(id as usize).map(|row| TypeKey(row.name)),
                    false => project.type_key(program.program, id),
                }
            };
            for row in &program.types {
                let vtable = row.vtable.iter().map(|slot| match slot {
                    SlotRow::Empty => Entry::Empty,
                    SlotRow::Function { import, at, .. } => match program.imported(*import) {
                        Some(of) => Entry::Function(FunctionKey::new(of, *at)),
                        None => Entry::Empty,
                    },
                    SlotRow::Builtin { ty, .. } => Entry::Runtime(*ty),
                });
                let vtable: Vec<Entry> = vtable.collect();
                for (slot, entry) in (1u32..).zip(&vtable) {
                    if *entry == Entry::Runtime(0) {
                        object_slots = object_slots.max(slot);
                    }
                }
                // A base or a listed type no table resolves is one nothing is known of.
                let unknown = TypeKey(u64::MAX);
                let base = row.base.map(|id| key_of(id).unwrap_or(unknown));
                let listed = (row.interfaces.iter().zip(&row.first_slots))
                    .map(|(id, first)| (key_of(*id).unwrap_or(unknown), *first));
                let read = Row {
                    key: TypeKey(row.name),
                    value: row.flags & 0x1C != 0,
                    base,
                    listed: listed.collect(),
                    vtable,
                };
                rows.entry(read.key).or_default().push(read);
            }
        }
        let mut dispatch = Dispatch {
            rows,
            object_slots,
            by_class: BTreeMap::new(),
            by_interface: BTreeMap::new(),
            unknown: Vec::new(),
            open: Vec::new(),
            typed: handed.project.handed.keys().copied().collect(),
            every_by_class: BTreeMap::new(),
            every_unknown: Vec::new(),
        };
        let mut every_by_class: BTreeMap<TypeKey, Vec<(TypeKey, usize)>> = BTreeMap::new();
        let mut every_unknown = Vec::new();
        for (key, held) in &dispatch.rows {
            for (n, row) in held.iter().enumerate() {
                match dispatch.line(row) {
                    Some(line) => {
                        for ty in line {
                            every_by_class.entry(ty).or_default().push((*key, n));
                        }
                    }
                    None => every_unknown.push((*key, n)),
                }
            }
        }
        dispatch.every_by_class = every_by_class;
        dispatch.every_unknown = every_unknown;
        let mut by_class: BTreeMap<TypeKey, Vec<(TypeKey, usize)>> = BTreeMap::new();
        let mut by_interface: BTreeMap<TypeKey, Vec<Landing>> = BTreeMap::new();
        let (mut unknown, mut open) = (Vec::new(), Vec::new());
        for (key, held) in &dispatch.rows {
            for (n, row) in held.iter().enumerate() {
                let typed = row.vtable.iter().any(|entry| match entry {
                    Entry::Function(function) => handed.any(function),
                    _ => false,
                });
                if !typed {
                    continue;
                }
                let at = (*key, n);
                let Some(line) = dispatch.line(row) else {
                    unknown.push(at);
                    continue;
                };
                // An interface's methods begin where the type's base list, or an ancestor's, says.
                let mut firsts: BTreeMap<TypeKey, u32> = BTreeMap::new();
                let above = line[1..].iter().filter_map(|key| dispatch.rows.get(key));
                for table in std::iter::once(row).chain(above.flatten()) {
                    for (listed, first) in &table.listed {
                        firsts.entry(*listed).or_insert(*first);
                    }
                }
                // An interface's methods run up to where the next one's begin, or the table ends.
                let mut starts: Vec<u32> = firsts.values().copied().collect();
                starts.push(row.vtable.len() as u32);
                for (listed, first) in firsts {
                    let end = starts.iter().copied().filter(|start| *start > first).min();
                    let run = first..end.unwrap_or(first);
                    by_interface.entry(listed).or_default().push((at, run));
                }
                let top = line.last().copied();
                if top.is_some_and(|top| top.builtin().is_some() && !RUNTIME_ROOTS.contains(&top)) {
                    open.push(at);
                }
                // A line that states no base at its top is still of the runtime's object type.
                if top.is_some_and(|top| top.builtin().is_none()) {
                    by_class.entry(TypeKey(0x8000_0000)).or_default().push(at);
                }
                // A value type's line is of the runtime's object type too, an enum's of its value type.
                let mut line = line;
                match top {
                    Some(TypeKey(0x8000_0001)) => line.push(TypeKey(0x8000_0000)),
                    Some(TypeKey(0x8000_0029)) => {
                        line.extend([TypeKey(0x8000_0001), TypeKey(0x8000_0000)]);
                    }
                    _ => {}
                }
                for ty in line {
                    by_class.entry(ty).or_default().push(at);
                }
            }
        }
        dispatch.by_class = by_class;
        dispatch.by_interface = by_interface;
        dispatch.unknown = unknown;
        dispatch.open = open;
        dispatch
    }

    pub(super) fn row(&self, (key, n): (TypeKey, usize)) -> Option<&Row> {
        self.rows.get(&key)?.get(n)
    }

    /// The types an object of `row`'s type is, up to the runtime's type its line runs up to, that one included; `None` where some table of the line states it otherwise than another, or not at all.
    pub(super) fn line(&self, row: &Row) -> Option<Vec<TypeKey>> {
        let mut line = vec![row.key];
        let mut base = row.base;
        for _ in 0..64 {
            let Some(at) = base else {
                return Some(line);
            };
            if line.contains(&at) {
                return None;
            }
            line.push(at);
            if at.builtin().is_some() {
                return Some(line);
            }
            let rows = self.rows.get(&at)?;
            let first = rows.first()?;
            if rows.iter().any(|other| other.base != first.base) {
                return None;
            }
            base = first.base;
        }
        None
    }

    /// The functions a call through slot `slot` of `ty` may run, of those some cell of which the project types by the calls; any slot's of any table where `ty` is not said.
    pub(super) fn runs(&self, ty: Option<TypeKey>, slot: u32) -> Vec<FunctionKey> {
        let mut found: BTreeSet<FunctionKey> = BTreeSet::new();
        let mut take = |at: (TypeKey, usize), slot: Option<u32>| {
            let Some(row) = self.row(at) else {
                return;
            };
            let entries: Vec<&Entry> = match slot {
                Some(slot) => row.vtable.get(slot as usize).into_iter().collect(),
                None => row.vtable.iter().collect(),
            };
            for entry in entries {
                if let Entry::Function(function) = entry {
                    if self.typed.contains(function) {
                        found.insert(*function);
                    }
                }
            }
        };
        let Some(ty) = ty else {
            for at in self.by_class.values().flatten().chain(&self.unknown) {
                take(*at, None);
            }
            return found.into_iter().collect();
        };
        for at in self.by_class.get(&ty).into_iter().flatten() {
            take(*at, Some(slot));
        }
        for (at, run) in self.by_interface.get(&ty).into_iter().flatten() {
            let landed = run.start.saturating_add(slot);
            if run.contains(&landed) {
                take(*at, Some(landed));
            }
        }
        for at in &self.unknown {
            take(*at, None);
        }
        // A type of the runtime, or one no table states, may be one an open line is of.
        if ty.builtin().is_some() || !self.rows.contains_key(&ty) {
            for at in &self.open {
                take(*at, None);
            }
        }
        found.into_iter().collect()
    }

    /// What each table a call through slot `slot` of the class `ty` may run holds in the slot: every table under `ty`, and every one whose line no table states whole.
    pub(super) fn entries(&self, ty: TypeKey, slot: u32) -> Vec<Entry> {
        let under = self.every_by_class.get(&ty).into_iter().flatten();
        let tables = under.chain(&self.every_unknown);
        let held = tables.filter_map(|at| self.row(*at)?.vtable.get(slot as usize).copied());
        let mut entries: Vec<Entry> = held.collect();
        entries.sort_unstable();
        entries.dedup();
        entries
    }

    /// Why the runtime itself may call what `row`'s table holds in `slot`; `None` where it never does.
    pub(super) fn reaches(&self, row: &Row, slot: u32) -> Option<String> {
        let Some(line) = self.line(row) else {
            return Some("of a type whose line the tables do not state whole".to_owned());
        };
        if row.value || line.last() != Some(&TypeKey(0x8000_0000)) {
            return Some(format!("of a type whose line runs up to {:?}", line.last()));
        }
        if slot < self.object_slots {
            return Some("a slot of the runtime's object type".to_owned());
        }
        let mut starts: Vec<u32> = row.listed.iter().map(|(_, first)| *first).collect();
        starts.push(row.vtable.len() as u32);
        starts.sort_unstable();
        // The runtime calls through its own interfaces; a script's is called through by script code alone.
        for (listed, first) in &row.listed {
            let past = starts.iter().copied().find(|start| start > first);
            let runtime = listed.builtin().is_some() || !self.rows.contains_key(listed);
            if (*first..past.unwrap_or(u32::MAX)).contains(&slot) && runtime {
                return Some(format!(
                    "a slot of {listed}, an interface of the runtime the type implements"
                ));
            }
        }
        None
    }
}
