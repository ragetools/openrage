//! What a run holds the project's proofs to: the objects it hands on, the types of their fields and the cells a callee is given.

use super::*;

impl<'f> Machine<'f> {
    pub(super) fn unsupported(&mut self, what: &str) {
        if self.run.unsupported.is_none() {
            self.run.unsupported = Some(what.to_owned());
        }
    }

    /// Notes that the code denies a proof of the project, where the run has noted none yet.
    fn disproved(&mut self, what: &'static str, why: String) {
        if self.run.proof.is_none() {
            self.run.proof = Some((what, why));
        }
    }

    /// Holds an access of `bytes` bytes at `addr` to the reach the project gives the parameter cell the address is moved from, where it is one.
    pub(super) fn touched(&mut self, addr: u64, bytes: u32) {
        let Some((cell, at)) = pointed(addr) else {
            return;
        };
        let Some(Some(reach)) = self.pointers.get(&cell).copied() else {
            return;
        };
        let end = at + i64::from(bytes);
        if at < 0 || end > i64::from(reach) {
            let why = format!(
                "bytes {at} to {end} from the address in parameter cell {cell} are touched, where the project says {reach} are reached"
            );
            self.disproved("reach", why);
        }
    }

    /// Notes that `value` went `how`, where it is an address the project says reaches a bound: no such address leaves the function's reading.
    pub(super) fn kept(&mut self, value: u64, how: &str) {
        let Some((cell, _)) = pointed(value) else {
            return;
        };
        if let Some(Some(reach)) = self.pointers.get(&cell).copied() {
            let why = format!(
                "the address in parameter cell {cell}, which the project says reaches {reach} bytes, is {how}"
            );
            self.disproved("reach", why);
        }
    }

    /// Holds the address an argument hands a script function on to what the project says that function reaches through the cell it lands in.
    pub(super) fn handed_on(&mut self, value: u64, to: FunctionKey, cell: u32) {
        let Some((own, at)) = pointed(value) else {
            return;
        };
        let Some(Some(reach)) = self.pointers.get(&own).copied() else {
            return;
        };
        let theirs = self
            .project
            .reach(to, cell)
            .filter(|bytes| *bytes != UNBOUNDED);
        let within =
            theirs.is_some_and(|bytes| at >= 0 && at + i64::from(bytes) <= i64::from(reach));
        if !within {
            let why = format!(
                "the address in parameter cell {own}, which the project says reaches {reach} bytes, is handed {at} bytes on to cell {cell} of func_{:06X} of program {:08X}, which reaches {theirs:?}",
                to.at(),
                to.program()
            );
            self.disproved("reach", why);
        }
    }

    /// The type of the object `value` refers to, where the function made it.
    pub(super) fn object_type(&self, value: u64) -> Option<TypeKey> {
        let whole = value >> 56 == HEAP >> 56 && value & 0xFFFF == 0;
        whole.then(|| self.objects.get(&value).copied()).flatten()
    }

    /// The type of the object `addr` is in and the byte of it, where the run knows the type: an object the function made, or the receiver given an address of its own.
    fn object_at(&self, addr: u64) -> Option<(TypeKey, u32)> {
        if let Some((cell, at)) = pointed(addr) {
            let ty = self.receiver.filter(|_| cell == 0)?;
            return Some((ty, u32::try_from(at).ok()?));
        }
        if addr >> 56 != HEAP >> 56 {
            return None;
        }
        let ty = self.objects.get(&(addr & !0xFFFF))?;
        Some((*ty, (addr & 0xFFFF) as u32))
    }

    /// Whether an object of type `made` may stand where `want` is declared: it is `want`, derives from it or implements it; `true` where the project cannot say.
    // ⚠ An interface is followed two deep, and a generic type or one the project holds no facts
    // of is never held against anything.
    pub(super) fn fits(&self, made: TypeKey, want: TypeKey) -> bool {
        let types = &self.project.types;
        if types.get(&want).is_none_or(|facts| facts.generic.is_some()) {
            return true;
        }
        let mut ty = made;
        for _ in 0..BASES {
            if ty == want {
                return true;
            }
            let Some(facts) = types.get(&ty) else {
                return true;
            };
            let implements = facts.interfaces.iter().any(|iface| {
                *iface == want
                    || types.get(iface).is_none_or(|above| {
                        above.interfaces.contains(&want) || above.base == Some(want)
                    })
            });
            if facts.generic.is_some() || implements {
                return true;
            }
            match facts.base {
                Some(base) => ty = base,
                None => return false,
            }
        }
        true
    }

    /// Holds a write of the low `bytes` bytes of `value` at `addr` to the fields the project declares there: a `bool` holds 0 or 1, a reference an object of its type.
    // ⚠ Only where the run knows the object's type. A `bool` is not held where what is stored is
    // a variable or a load (`excused`): those hold bits the run made up, which the kinds the
    // project proves of them say nothing of here.
    pub(super) fn fields_written(&mut self, addr: u64, value: u64, bytes: u32, excused: bool) {
        let Some((ty, at)) = self.object_at(addr) else {
            return;
        };
        let project = self.project;
        let bytes = bytes.min(8);
        for i in 0..bytes {
            let Some(offset) = at.checked_add(i) else {
                break;
            };
            let Some(field) = project.field(ty, offset) else {
                continue;
            };
            match &field.kind {
                // ⚠ A `bool` of more than one byte is held through the bytes this write covers:
                // the rest are another write's to say.
                Kind::Bool if (1..=8).contains(&field.bytes) && !excused => {
                    let covered = field.bytes.min(bytes - i);
                    let bits = (value >> (8 * i)) & (u64::MAX >> (64 - 8 * covered));
                    if bits > 1 {
                        let why =
                            format!("{bits:#X} is written to the bool at byte {offset:#X} of {ty}");
                        self.disproved("bool field", why);
                    }
                }
                Kind::Object(name) if i == 0 && bytes == 8 => {
                    let want = TypeKey::of_name(name);
                    if let (Some(made), Some(want)) = (self.object_type(value), want) {
                        if !self.fits(made, want) {
                            let why = format!(
                                "an object of {made} is written to the field at byte {offset:#X} of {ty}, which the project says holds a {want}"
                            );
                            self.disproved("typed field", why);
                        }
                    }
                }
                _ => {}
            }
        }
    }

    /// Holds the objects a call hands a script function to the types the project says its parameters are.
    pub(super) fn typed_arguments(&mut self, signature: &Signature, cells: &[u64], to: &str) {
        self.typed_cells(&signature.params, cells, to);
    }

    /// Holds the objects a call hands to the types `params` says the cells they land in are.
    pub(super) fn typed_cells(&mut self, params: &[Param], cells: &[u64], to: &str) {
        let mut at = 0usize;
        for param in params {
            if let (Kind::Object(name), Some(cell)) = (&param.kind, cells.get(at)) {
                let want = TypeKey::of_name(name);
                if let (Some(made), Some(want)) = (self.object_type(*cell), want) {
                    if !self.fits(made, want) {
                        let why = format!(
                            "an object of {made} is handed to cell {at} of {to}, which the project says takes a {want}"
                        );
                        self.disproved("typed parameter", why);
                    }
                }
            }
            at = at.saturating_add(param.cells as usize);
        }
    }

    /// Holds the receiver a call hands a function the project says is a member of a type to that type, where the receiver is an object the function made.
    pub(super) fn received_by(&mut self, to: FunctionKey, cells: &[u64]) {
        let project = self.project;
        let Some(member) = project.members.get(&to).filter(|member| !member.is_static) else {
            return;
        };
        let Some(made) = cells.first().and_then(|cell| self.object_type(*cell)) else {
            return;
        };
        if !self.fits(made, member.owner) {
            let why = format!(
                "an object of {made} is handed as the receiver of func_{:06X} of program {:08X}, which the project says is a member of {}",
                to.at(),
                to.program(),
                member.owner
            );
            self.disproved("member", why);
        }
    }

    /// Holds the one cell the function returns to the type the project says it returns, where that is an object's.
    pub(super) fn returned_object(&mut self, cell: u64) {
        let own = FunctionKey::new(self.f.head.program, self.f.head.at);
        let project = self.project;
        if let Some(Kind::Object(name)) = project.signatures.get(&own).map(|held| &held.result) {
            if let (Some(made), Some(want)) = (self.object_type(cell), TypeKey::of_name(name)) {
                if !self.fits(made, want) {
                    let why = format!(
                        "an object of {made} is returned, where the project says a {want} is"
                    );
                    self.disproved("typed result", why);
                }
            }
        }
        // A call through a slot of the function's line yields what the line is said to.
        if let Some(Kind::Object(name)) = project.slot_results.get(&own) {
            if let (Some(made), Some(want)) = (self.object_type(cell), TypeKey::of_name(name)) {
                if !self.fits(made, want) {
                    let why = format!(
                        "an object of {made} is returned, where the project says every function of the slot's line returns a {want}"
                    );
                    self.disproved("slot result", why);
                }
            }
        }
    }
}
