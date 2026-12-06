//! What the project types a cell, a result or a field by the calls, held to what the code hands it.

use super::*;

mod calls;
mod results;

/// The parameter cells `f` assigns, or takes the address of, and every cell from the lowest whose address it takes on: none holds for certain what a call handed.
fn changed(f: &cfg::Function) -> BTreeSet<u32> {
    let mut changed = BTreeSet::new();
    let mut lowest: Option<u32> = None;
    let mut note = |e: &Expr| {
        if let Expr::AddrOf {
            var: Var::Param(n), ..
        } = e
        {
            changed.insert(*n);
            lowest = Some(lowest.map_or(*n, |low| low.min(*n)));
        }
    };
    let mut assigned = BTreeSet::new();
    for block in &f.cfg.blocks {
        for stmt in &block.stmts {
            for target in stmt.targets() {
                if let Var::Param(n) = target {
                    assigned.insert(*n);
                }
            }
            stmt.each_expr(&mut |top| top.walk(&mut note));
        }
        if let Some(e) = block.term.expr() {
            e.walk(&mut note);
        }
    }
    changed.extend(assigned);
    if let Some(low) = lowest {
        changed.extend(low..f.head.params.max(low));
    }
    changed
}

/// What [`Handed::fits`] finds of an object and a type.
enum Fit {
    Held,
    /// The code proves no more than a type some objects under which are of it.
    Open,
    Not,
}

/// Whether `e`, under the readings that hand on its whole cell, is an object made there, of its own type and no other.
fn exact(e: &Expr) -> bool {
    let mut at = e;
    for _ in 0..16 {
        match at {
            Expr::Sugar { e: inner, .. }
            | Expr::Cast {
                to: Scalar::I64 | Scalar::U64,
                e: inner,
            } => at = &**inner,
            Expr::NewObject(_) => return true,
            _ => return false,
        }
    }
    false
}

/// The bits of a constant `e` is, under the readings that hand on its whole cell.
fn constant(e: &Expr) -> Option<u64> {
    let mut at = e;
    for _ in 0..16 {
        match at {
            Expr::Sugar { e: inner, .. }
            | Expr::Cast {
                to: Scalar::I64 | Scalar::U64,
                e: inner,
            } => at = &**inner,
            Expr::Const(c) => return Some(c.bits),
            _ => return None,
        }
    }
    None
}

/// The base an address is moved from by constants, and the offset that makes with `offset`; `None` where it is moved by what is no constant.
fn folded(addr: &Expr, offset: u32) -> Option<(&Expr, u32)> {
    let (mut addr, mut offset) = (addr, offset);
    for _ in 0..16 {
        let Expr::ByteOffset {
            addr: inner,
            offset: by,
        } = addr
        else {
            return Some((addr, offset));
        };
        let Expr::Const(c) = &**by else {
            return None;
        };
        offset = offset.checked_add(u32::try_from(c.bits).ok()?)?;
        addr = &**inner;
    }
    None
}

/// Whether `kind` is one the rounds type a cell or a result with by what every way in hands it.
fn plain_kind(kind: &Kind) -> bool {
    matches!(
        kind,
        Kind::Bool
            | Kind::I8
            | Kind::U8
            | Kind::I16
            | Kind::U16
            | Kind::I32
            | Kind::U32
            | Kind::Hash
            | Kind::F32
    )
}

/// Whether a cell of these bits is one a value of `kind` widens to.
fn bits_fit(bits: u64, kind: &Kind) -> bool {
    let signed = bits as i64;
    let within = |least: i64, most: i64| least <= signed && signed <= most;
    match kind {
        Kind::Bool => bits <= 1,
        Kind::I8 => within(i8::MIN.into(), i8::MAX.into()),
        Kind::U8 => bits <= u8::MAX.into(),
        Kind::I16 => within(i16::MIN.into(), i16::MAX.into()),
        Kind::U16 => bits <= u16::MAX.into(),
        Kind::I32 => within(i32::MIN.into(), i32::MAX.into()),
        Kind::U32 | Kind::Hash | Kind::F32 => bits <= u32::MAX.into(),
        _ => true,
    }
}

impl Handed<'_> {
    /// The object type the parameter cell `cell` of `key` is, where the project types it by the calls.
    pub(super) fn typed(&self, key: &FunctionKey, cell: u32) -> Option<TypeKey> {
        if !self.project.handed.get(key)?.contains(&cell) {
            return None;
        }
        let held = self.project.signatures.get(key)?;
        let param = held
            .params
            .get(project::signatures::param_at(held, cell)?)?;
        match &param.kind {
            Kind::Object(name) => TypeKey::of_name(name),
            _ => None,
        }
    }

    /// The plain kind the parameter cell `cell` of `key` is, where the project types it so by the calls, and not on a natives list's word.
    pub(super) fn plain(&self, key: &FunctionKey, cell: u32) -> Option<Kind> {
        if !self.project.handed.get(key)?.contains(&cell) {
            return None;
        }
        let stated = self.project.stated.cells.get(key);
        let held = self.project.signatures.get(key)?;
        let param = held
            .params
            .get(project::signatures::param_at(held, cell)?)?;
        let listed = stated.is_some_and(|cells| cells.contains(&cell));
        (plain_kind(&param.kind) && !listed).then(|| param.kind.clone())
    }

    /// What shows that `e`, a value `f` hands or hands back where the project says `want`, is of another kind: `None` where its form is of it, or says nothing.
    // ⚠ Read off the form apart from the proof, a few forms: one it cannot say of is passed over.
    fn unlike(
        &self,
        f: &cfg::Function,
        changed: &BTreeSet<u32>,
        e: &Expr,
        want: &Kind,
    ) -> Option<String> {
        let mut e = e;
        while let Expr::Sugar { e: inner, .. }
        | Expr::Cast {
            to: Scalar::I64 | Scalar::U64,
            e: inner,
        } = e
        {
            e = inner;
        }
        let kind = match e {
            Expr::Const(c) => {
                return (!bits_fit(c.bits, want)).then(|| format!("the constant {:#X}", c.bits))
            }
            Expr::Truth(_) => Kind::Bool,
            Expr::Binary { op, .. } if op.is_logical() => Kind::Bool,
            Expr::Binary { at, .. } => at.clone(),
            Expr::Load {
                ty: Scalar::I64 | Scalar::U64,
                ..
            } => return Some("a whole cell loaded".to_owned()),
            Expr::Load { ty, .. } | Expr::Cast { to: ty, .. } => {
                let wide = ty.kind();
                let fits = wide == *want || passes::types::widens(&wide, want);
                return (!fits).then(|| format!("a cell widened as {wide:?}"));
            }
            Expr::Var(Var::Param(n)) if changed.contains(n) => {
                return Some("a parameter its function changes".to_owned())
            }
            Expr::Var(Var::Param(n)) => {
                let own = FunctionKey::new(f.head.program, f.head.at);
                let widened =
                    (self.project.widened.get(&own)).is_some_and(|cells| cells.contains(n));
                match self.plain(&own, *n) {
                    Some(kind) => kind,
                    None if widened && *want == Kind::I32 => return None,
                    None => return Some(format!("its parameter {n}, which nothing types plain")),
                }
            }
            Expr::Call {
                callee,
                returns: None | Some(1),
                ..
            } => {
                let key = project::signatures::key_of(f.head.program, callee)?;
                let held = self.project.signatures.get(&key);
                let listed = self.project.stated.results.contains(&key);
                match held.filter(|held| held.returns == 1 && !listed) {
                    Some(held) if plain_kind(&held.result) => held.result.clone(),
                    _ => {
                        return Some(format!(
                            "the result of func_{:06X}, which nothing types plain",
                            key.at()
                        ))
                    }
                }
            }
            _ => return None,
        };
        (kind != *want).then(|| format!("a value of {kind:?}"))
    }

    pub(super) fn any(&self, key: &FunctionKey) -> bool {
        self.project
            .handed
            .get(key)
            .is_some_and(|cells| !cells.is_empty())
    }

    /// The script object type `kind` names, where the project holds it.
    pub(super) fn object(&self, kind: &Kind) -> Option<TypeKey> {
        let Kind::Object(name) = kind else {
            return None;
        };
        TypeKey::of_name(name).filter(|ty| self.project.types.contains_key(ty))
    }

    /// The type of the object `e` is by what makes it, in `f`, whose parameters in `changed` may hold another than was handed.
    pub(super) fn made(
        &self,
        f: &cfg::Function,
        changed: &BTreeSet<u32>,
        e: &Expr,
        depth: u32,
    ) -> Option<TypeKey> {
        if depth > 16 {
            return None;
        }
        let project = self.project;
        match e {
            Expr::Sugar { e: inner, .. }
            | Expr::Cast {
                to: Scalar::I64 | Scalar::U64,
                e: inner,
            } => self.made(f, changed, inner, depth + 1),
            Expr::NewObject(ty) => TypeKey::of(ty).filter(|ty| project.types.contains_key(ty)),
            Expr::Var(Var::Param(n)) if !changed.contains(n) => {
                let own = FunctionKey::new(f.head.program, f.head.at);
                let member = project.members.get(&own).filter(|member| !member.is_static);
                if let (0, Some(member)) = (*n, member) {
                    return Some(member.owner);
                }
                let held = project.signatures.get(&own)?;
                let param = held.params.get(project::signatures::param_at(held, *n)?)?;
                self.object(&param.kind)
            }
            Expr::Load {
                ty: Scalar::U64,
                addr,
                offset,
            } => {
                let base = self.made(f, changed, addr, depth + 1)?;
                let field = project
                    .field(base, *offset)
                    .filter(|field| field.bytes == 8)?;
                self.object(&field.kind)
            }
            Expr::Call {
                callee,
                returns: Some(1),
                ..
            } => match (project::signatures::key_of(f.head.program, callee), callee) {
                (Some(key), _) => {
                    let held = project
                        .signatures
                        .get(&key)
                        .filter(|held| held.returns == 1)?;
                    self.object(&held.result)
                }
                (None, Callee::Virtual { ty, slot, .. }) => {
                    self.object(project.slot_result(TypeKey::of_name(ty)?, *slot)?)
                }
                _ => None,
            },
            _ => None,
        }
    }

    /// Holds each argument `f`'s calls hand a cell the project types by the calls, and each way `f` shows into a function so typed: by name, through a slot, by a reference or a delegate.
    pub(super) fn held(&self, f: &cfg::Function, found: &mut Found, at: &str) {
        self.reached(f, true, found, at);
    }

    /// The object types the project says the one cell `key` hands back is of: by its signature, and by the line of a slot that holds it.
    fn result_types(&self, key: &FunctionKey) -> Vec<TypeKey> {
        let held = self
            .project
            .signatures
            .get(key)
            .filter(|held| held.returns == 1);
        let own = held.and_then(|held| self.object(&held.result));
        let line = (self.project.slot_results.get(key)).and_then(|kind| self.object(kind));
        own.into_iter().chain(line).collect()
    }
}

mod tests;
