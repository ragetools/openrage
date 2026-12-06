//! An expression's value: what each operator and intrinsic makes of its operands' cells.

use super::*;

impl<'f> Machine<'f> {
    pub(super) fn truth(&mut self, e: &Expr) -> bool {
        self.eval(e).one() != 0
    }

    /// The value of `e`; a run that notes tests is left knowing which draw the value is, where it is one.
    pub(super) fn eval(&mut self, e: &Expr) -> Val {
        if !self.tracks() {
            return self.value(e);
        }
        let held = match e {
            Expr::Var(Var::Global { .. }) => None,
            Expr::Var(var) => self.origins.get(&var_addr(*var)).copied(),
            _ => None,
        };
        if matches!(e, Expr::Var(_)) {
            self.from.set(None);
        }
        let value = self.value(e);
        let from = match (e, &value) {
            (_, Val::Many(_)) => None,
            (Expr::Var(_), _) => held.or(self.from.get()),
            // A reading, a load, the one cell of a call and a sum over a draw hand the draw on.
            (
                Expr::Cast { .. }
                | Expr::Sugar { .. }
                | Expr::Load { .. }
                | Expr::Call { .. }
                | Expr::Binary { .. }
                | Expr::Select { .. },
                _,
            ) => self.from.get(),
            _ => None,
        };
        self.from.set(from);
        value
    }

    pub(super) fn value(&mut self, e: &Expr) -> Val {
        Val::One(match e {
            Expr::Const(c) => c.bits,
            Expr::Var(var) => match (self.width(*var), var) {
                (_, Var::Global { .. }) => self.read(var_addr(*var), 8),
                (Some(width), _) => {
                    let addr = var_addr(*var);
                    return Val::Many((0..width as u64).map(|n| self.cell(addr + 8 * n)).collect());
                }
                (None, _) => self.cell(var_addr(*var)),
            },
            Expr::GuidEmpty => return Val::Many(vec![0, 0]),
            // A source reading changes nothing of what is evaluated.
            Expr::Sugar { e, .. } => return self.eval(e),
            Expr::Cell { base, index } => match self.eval(base) {
                Val::One(cell) if *index == 0 => cell,
                Val::One(_) => 0,
                Val::Many(cells) => cells.get(*index as usize).copied().unwrap_or(0),
            },
            Expr::Cells(items) => {
                let mut cells = Vec::with_capacity(items.len());
                for item in items {
                    self.eval(item).push_to(&mut cells);
                }
                return Val::Many(cells);
            }
            Expr::Cast { to, e } => cast(*to, self.eval(e).one()),
            Expr::Truth(e) => u64::from(self.truth(e)),
            Expr::Unary { op, e: inner } => {
                let kind = inner.listed_kind();
                let v = self.eval(inner).one();
                match (op, kind) {
                    (UnOp::Not, _) => u64::from(v == 0),
                    (UnOp::BitNot, Kind::I8 | Kind::U8 | Kind::I16 | Kind::U16 | Kind::I32) => {
                        !(v as i32) as i64 as u64
                    }
                    (UnOp::BitNot, Kind::U32) => u64::from(!(v as u32)),
                    (UnOp::BitNot, Kind::I64 | Kind::U64) => !v,
                    (UnOp::Neg, Kind::I8 | Kind::U8 | Kind::I16 | Kind::U16 | Kind::I32) => {
                        (v as i32).wrapping_neg() as i64 as u64
                    }
                    (UnOp::Neg, Kind::U32) => (-(i64::from(v as u32))) as u64,
                    (UnOp::Neg, Kind::I64) => (v as i64).wrapping_neg() as u64,
                    (UnOp::Neg, Kind::F32) => u64::from(v as u32 ^ (1 << 31)),
                    (UnOp::Neg, Kind::F64) => v ^ (1 << 63),
                    _ => {
                        self.unsupported("a unary operator over an untyped operand");
                        0
                    }
                }
            }
            Expr::Binary { op, at, l, r } => self.binary(*op, at, l, r),
            Expr::Select { cond, then, els } => {
                return match self.truth(cond) {
                    true => self.eval(then),
                    false => self.eval(els),
                }
            }
            Expr::Call {
                callee,
                args,
                returns,
            } => return self.call(callee, args, *returns),
            Expr::Load { ty, addr, offset } => {
                let addr = self.eval(addr).one().wrapping_add(u64::from(*offset));
                self.touched(addr, ty.bytes());
                // A load hands on the draw of the cell it reads from the cell's first byte, and no other.
                self.from.set(None);
                let raw = self.read(addr, ty.bytes());
                if addr & 7 != 0 {
                    self.from.set(None);
                } else if framed(addr) && self.from.get().is_none() {
                    self.from.set(self.origins.get(&addr).copied());
                }
                match ty {
                    Scalar::I8 => raw as i8 as i64 as u64,
                    Scalar::I16 => raw as i16 as i64 as u64,
                    Scalar::I32 => raw as i32 as i64 as u64,
                    _ => raw,
                }
            }
            Expr::LoadBytes {
                addr,
                offset,
                bytes,
            } => {
                let addr = self.eval(addr).one().wrapping_add(u64::from(*offset));
                let cells = bytes.div_ceil(8);
                if !self.sized(cells) {
                    return Val::One(0);
                }
                self.touched(addr, *bytes);
                let load = |n: u32| {
                    self.read(addr.wrapping_add(8 * u64::from(n)), (*bytes - 8 * n).min(8))
                };
                return Val::Many((0..cells).map(load).collect());
            }
            Expr::ExtractBytes {
                value,
                offset,
                bytes,
            } => {
                if !self.sized(bytes.div_ceil(8)) {
                    return Val::One(0);
                }
                let mut cells = Vec::new();
                self.eval(value).push_to(&mut cells);
                let byte = |at: u32| -> u64 {
                    let cell = cells.get(at as usize / 8).copied().unwrap_or(0);
                    (cell >> ((at % 8) * 8)) & 0xFF
                };
                let out = (0..bytes.div_ceil(8)).map(|n| {
                    let take = (*bytes - 8 * n).min(8);
                    (0..take).fold(0, |bits, i| {
                        bits | (byte(offset.wrapping_add(8 * n + i)) << (i * 8))
                    })
                });
                return Val::Many(out.collect());
            }
            Expr::ByteOffset { addr, offset } => {
                let base = self.eval(addr).one();
                base.wrapping_add(self.eval(offset).one())
            }
            Expr::AddrOf { var, cell } => var_addr(*var).wrapping_add(8 * u64::from(*cell)),
            Expr::ZeroSlots(cells) => {
                return match self.sized(*cells) {
                    true => Val::Many(vec![0; *cells as usize]),
                    false => Val::One(0),
                }
            }
            Expr::Vector3(parts) => {
                let x = self.eval(&parts[0]).one() & 0xFFFF_FFFF;
                let y = self.eval(&parts[1]).one() & 0xFFFF_FFFF;
                let z = self.eval(&parts[2]).one() & 0xFFFF_FFFF;
                return Val::Many(vec![x | (y << 32), z]);
            }
            Expr::NewObject(ty) => {
                let object = self.alloc(text_hash(&ty.name));
                if let Some(key) = TypeKey::of(ty) {
                    self.objects.insert(object, key);
                }
                if ty.id & BUILTIN_TYPE != 0 {
                    self.builtins.insert(object, ty.id & !BUILTIN_TYPE);
                }
                object
            }
            Expr::NewArray { ty, len, .. } => {
                let length = cast(Scalar::I32, self.eval(len).one());
                let array = self.alloc(mix2(7, text_hash(&ty.name)));
                if self.arrays.len() < ARRAYS && !self.array_slots.contains_key(&array) {
                    let slot = self.arrays.len() as u32;
                    self.arrays.push(array);
                    self.array_slots.insert(array, slot);
                    self.lengths.push(length);
                    self.held.insert(array, Held::Array(slot));
                }
                array
            }
            Expr::FunctionRef { program, at } => {
                let function = plain(mix2(mix2(8, u64::from(*program)), u64::from(*at)));
                self.refs.insert(function);
                function
            }
            Expr::BuiltinFunctionRef { ty, method } => {
                let function = plain(mix2(mix2(9, u64::from(*ty)), u64::from(*method)));
                self.refs.insert(function);
                function
            }
            Expr::VirtualFunctionRef { receiver, ty, slot } => {
                let receiver = self.eval(receiver).one();
                let function = plain(mix2(
                    mix2(mix2(10, typed(receiver)), text_hash(&ty.name)),
                    u64::from(*slot),
                ));
                self.refs.insert(function);
                function
            }
            Expr::StringConstant { program, offset } => {
                plain(mix2(mix2(11, u64::from(*program)), u64::from(*offset)))
            }
            Expr::BuiltinGlobal(n) => {
                let h = mix2(12, u64::from(*n));
                return Val::Many(vec![plain(mix2(h, 0)), plain(mix2(h, 1))]);
            }
        })
    }

    pub(super) fn binary(&mut self, op: BinOp, at: &Kind, l: &Expr, r: &Expr) -> u64 {
        match op {
            BinOp::LogicalAnd => {
                let both = self.truth(l) && self.truth(r);
                self.from.set(None);
                return u64::from(both);
            }
            BinOp::LogicalOr => {
                let either = self.truth(l) || self.truth(r);
                self.from.set(None);
                return u64::from(either);
            }
            _ => {}
        }
        let a = self.eval(l).one();
        let from_l = self.from.get();
        let b = self.eval(r).one();
        let from_r = self.from.get();
        let done = operated(op, at, a, b);
        // A sum of a draw and another cell is that draw with the cell added.
        let sums = done.is_some() && inputs::sums(at);
        self.from.set(match (op, from_l, from_r) {
            (BinOp::Add, Some((h, add)), _) if sums => Some((h, add.wrapping_add(b))),
            (BinOp::Sub, Some((h, add)), _) if sums => Some((h, add.wrapping_sub(b))),
            (BinOp::Add, None, Some((h, add))) if sums => Some((h, add.wrapping_add(a))),
            _ => None,
        });
        if self.noting && op.is_comparison() && self.tests.len() < inputs::NOTED {
            let left = Side {
                cell: a,
                from: from_l,
                constant: inputs::constant(l),
            };
            let right = Side {
                cell: b,
                from: from_r,
                constant: inputs::constant(r),
            };
            self.tests.extend(inputs::turning(op, at, left, right));
        }
        match done {
            Some(cell) => cell,
            None => {
                self.unsupported("an operator at a kind the oracle does not work at");
                0
            }
        }
    }
}
