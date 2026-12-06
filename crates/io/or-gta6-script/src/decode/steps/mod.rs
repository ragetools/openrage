//! What each instruction does, as steps on the stack: the decoder's reading of an opcode's row,
//! with every token resolved against the program's tables and, past them, the project's.
//!
//! ⚠ The steps spell what a lifted listing spells for the same instruction (`as_T` around each
//! operand of a typed operator, a negated opposite for an ordered float test), so that both front
//! ends hand the passes one form. Four things are stated more exactly than a listing has them:
//! a scalar taken out of a value keeps its own width, an array store of eight bytes that are no
//! reference is `array_set_u64`, a cast says by its mode whether it must hold, and the token of a
//! type is that type.

use super::super::ir::{
    BinOp, Callee, Const, Expr, FunctionKey, Kind, Scalar, TypeKey, UnOp, Var, VmType,
};
use super::super::opcode::{self, Act, Frame, Op, Spec, Status, Type};
use super::super::program::{Program, SlotRow};
use super::super::project::Project;
use super::{DisasmError, Raw};

mod acts;
pub(super) use acts::of;

/// Where a token of the code is looked up: the program's own tables first, the project's for what another program defines.
pub(super) struct Tables<'a> {
    pub program: &'a Program,
    pub project: &'a Project,
}

impl Tables<'_> {
    /// The hash of the program an instruction names by its place in the import table, 0 being the program itself.
    fn import(&self, at: u32, index: u32) -> Result<u32, DisasmError> {
        self.program.imported(index).ok_or_else(|| {
            let what = format!("import {index} is past the program's import table");
            malformed(at, what)
        })
    }

    /// The type an instruction names: a builtin by its index, any other by its id in this program.
    fn ty(&self, at: u32, id: u32, builtin: bool) -> Result<VmType, DisasmError> {
        if builtin || id & 0x8000_0000 != 0 {
            return Ok(builtin_type(id & 0x7FFF_FFFF));
        }
        if let Some(row) = self.program.types.get(id as usize) {
            return Ok(VmType {
                name: TypeKey(row.name).to_string(),
                byte_size: row.byte_size,
                id,
                flags: row.flags,
            });
        }
        // Another program's type: its name and size are in that program, by the id it has there.
        let imported = || {
            let mut imports = self.program.imports.iter();
            let import = imports.find(|row| row.types.contains(&id))?;
            let home = self.project.programs.get(&import.program)?;
            let key = *home.types.get(&(id - import.types.start))?;
            Some((key, self.project.types.get(&key)?))
        };
        let Some((key, facts)) = imported() else {
            let what = format!("type {id} is another program's, and the project does not hold it");
            return Err(malformed(at, what));
        };
        Ok(VmType {
            name: key.to_string(),
            byte_size: facts.byte_size,
            id,
            flags: facts.flags,
        })
    }

    /// The cells a function takes and the cells it returns, where a table states them.
    fn signature(&self, program: u32, at: u32) -> Option<(u32, u32)> {
        let own = (program == self.program.program).then(|| self.program.function(at));
        if let Some(row) = own.flatten() {
            return Some((row.params, row.returns));
        }
        let known = self
            .project
            .signatures
            .get(&FunctionKey::new(program, at))?;
        let cells = known.params.iter().map(|param| param.cells);
        Some((cells.fold(0, u32::saturating_add), known.returns))
    }

    /// The cells a call of virtual slot `slot` of a script type returns, where a table states what fills the slot.
    // The one method record a type has for the slot states the cells itself, and is all there is
    // for an interface the engine implements. Else they are the cells of what the type's own slot
    // holds; for a type of another program, those of the function the project resolves the slot to.
    fn slot_returns(&self, ty: &VmType, slot: u32) -> Option<u32> {
        let returns = |program: u32, at: u32| self.signature(program, at).map(|cells| cells.1);
        if let Some(row) = self.program.types.get(ty.id as usize) {
            let own = row.methods.start as usize..row.methods.end as usize;
            let records = self.program.methods.get(own).unwrap_or(&[]);
            let mut stated = records.iter().filter(|method| method.slot == Some(slot));
            if let (Some(method), None) = (stated.next(), stated.next()) {
                return Some(method.returns);
            }
            match row.vtable.get(slot as usize) {
                Some(SlotRow::Function { import, at, .. }) => {
                    return returns(self.program.imported(*import)?, *at);
                }
                Some(SlotRow::Builtin { ty, method, .. }) => {
                    return opcode::builtin_method(*ty, *method).map(|cells| cells.1);
                }
                Some(SlotRow::Empty) | None => {}
            }
        }
        // Another program's type: what its home states of the slot is in the project.
        self.project.slot_returns(TypeKey::of(ty)?, slot)
    }
}

fn malformed(at: u32, what: impl Into<String>) -> DisasmError {
    let what = what.into();
    DisasmError::Malformed { at, what }
}

/// A builtin type as a program with no names list spells it.
fn builtin_type(index: u32) -> VmType {
    let id = 0x8000_0000 | index;
    let (byte_size, flags) = opcode::builtin_type(index).unwrap_or((0, 0));
    VmType {
        name: TypeKey(u64::from(id)).to_string(),
        byte_size,
        id,
        flags,
    }
}

/// The bytes a value of a type takes, refused for a builtin type no table sizes.
fn sized(at: u32, ty: &VmType) -> Result<u32, DisasmError> {
    if ty.id & 0x8000_0000 == 0 {
        return Ok(ty.byte_size);
    }
    let index = ty.id & 0x7FFF_FFFF;
    let known = opcode::builtin_type(index).map(|(bytes, _)| bytes);
    known.ok_or_else(|| malformed(at, format!("the size of builtin type {index} is not known")))
}

/// The cells a builtin constructor takes, the object or the value's address among them.
fn constructor(at: u32, ty: u32, method: u32) -> Result<u32, DisasmError> {
    match opcode::builtin_method(ty, method) {
        Some((args, 0)) if args > 0 => Ok(args),
        Some(_) => Err(malformed(
            at,
            format!("builtin method {ty}.{method} is no constructor: it takes no object, or returns cells"),
        )),
        None => Err(malformed(
            at,
            format!("the cells of builtin method {ty}.{method} are not known"),
        )),
    }
}

fn builtin_callee(ty: u32, method: u32) -> Callee {
    let path = format!("type_{:08X}.Method_{method}", 0x8000_0000 | ty);
    Callee::Builtin { path, ty, method }
}

/// One of the runtime's operations, called through the wrapper a listing declares under the same name.
fn operation(name: &str) -> Callee {
    Callee::Intrinsic {
        name: name.to_owned(),
        ty: None,
        wrapper: Some(name.to_owned()),
    }
}

/// The operation that yields the token of its type: `typeof(T)`.
pub(crate) const TYPE_TOKEN: &str = "typeof";

/// The address of the value the cells on top of the stack hold, which the operation is handed a copy of; the cells stay where they are.
pub(crate) const STACK_VALUE: &str = "stack_value_address";

/// The operation that casts to its type and faults where the object is none of it: `(T)x`.
pub(crate) const CAST: &str = "cast";

/// An intrinsic a listing writes in place, with no wrapper.
fn inline(name: &str, ty: Option<VmType>) -> Callee {
    let name = name.to_owned();
    let wrapper = None;
    Callee::Intrinsic { name, ty, wrapper }
}

/// The operation `name` over a type, as a listing declares one for each type it is used with.
fn typed(name: &str, ty: &VmType) -> Callee {
    Callee::Intrinsic {
        name: format!("{name}<{}>", ty.name),
        ty: None,
        wrapper: Some(format!("{name}_{}_", ty.name)),
    }
}

fn call(callee: Callee, args: u32, returns: u32) -> Op {
    Op::Call {
        callee,
        args,
        returns,
    }
}

fn push(e: Expr) -> Op {
    Op::Push { e, cells: 1 }
}

fn int(value: i32) -> Op {
    push(Expr::Const(Const::i32(value)))
}

fn cell(frame: Frame, index: u32) -> Var {
    match frame {
        Frame::Param => Var::Param(index),
        Frame::Local => Var::Local(index),
    }
}

/// The number a row fixes, or `operand` where the row leaves it to the instruction.
fn numbered(fixed: i8, operand: u32) -> u32 {
    u32::try_from(fixed).unwrap_or(operand)
}

fn step(down: bool) -> BinOp {
    match down {
        true => BinOp::Sub,
        false => BinOp::Add,
    }
}

// `depth` is 2 at the least where these are called: a cell that is the top already moves nowhere.
fn sink(depth: u32) -> Op {
    match depth {
        2 => Op::Swap,
        _ => Op::Sink { depth },
    }
}

fn raise(depth: u32) -> Op {
    match depth {
        2 => Op::Swap,
        _ => Op::Raise { depth },
    }
}

/// `inner` worked on the cell `depth` from the top, the top being 1, and its result left in that place.
fn in_place(at: u32, depth: u32, inner: Vec<Op>) -> Result<Vec<Op>, DisasmError> {
    match depth {
        0 => Err(malformed(at, "a depth of zero names no cell")),
        1 => Ok(inner),
        _ => {
            let mut ops = vec![raise(depth)];
            ops.extend(inner);
            ops.push(sink(depth));
            Ok(ops)
        }
    }
}

/// The two top cells each read as `ty`, in their places.
fn both(ty: Scalar) -> Vec<Op> {
    vec![Op::Swap, Op::Cast(ty), Op::Swap, Op::Cast(ty)]
}

fn compare(op: BinOp, ty: Scalar, not: bool) -> Vec<Op> {
    let mut ops = both(ty);
    ops.push(Op::Binary { op, at: ty.kind() });
    if not {
        ops.push(Op::Unary(UnOp::Not));
    }
    ops
}

fn against_zero(op: BinOp, ty: Scalar) -> Vec<Op> {
    let at = ty.kind();
    vec![Op::Cast(ty), int(0), Op::Binary { op, at }]
}

/// `var++` or `var--` as a listing's reader has it: the low 32 bits stepped and stored back.
fn stepped(var: Var, down: bool) -> Vec<Op> {
    let (op, at) = (step(down), Kind::I32);
    vec![
        push(Expr::Var(var)),
        Op::Cast(Scalar::I32),
        int(1),
        Op::Binary { op, at },
        Op::Set(var),
    ]
}

/// A store of `bytes` bytes through `address`, which the instruction does not hold under the cells it pops.
fn stored_under(address: Expr, bytes: u32) -> Vec<Op> {
    let cells = bytes.div_ceil(8);
    let mut ops = vec![push(address)];
    if cells > 0 {
        ops.push(sink(cells + 1));
    }
    let offset = 0;
    ops.push(Op::StoreBytes {
        offset,
        bytes,
        cells,
    });
    ops
}

/// A value of `cells` zero cells and above it its address, both put under the `above` cells on top.
fn value_under(cells: u32, above: u32) -> Vec<Op> {
    let e = Expr::ZeroSlots(cells);
    let mut ops = vec![Op::Push { e, cells }, Op::AddrOfTop { cells }];
    ops.extend((0..above).map(|_| raise(above + cells + 1)));
    ops
}

/// Where a jump of `rel` bytes, counted from the instruction's operand, goes; refused outside the code.
fn target(code: usize, raw: &Raw, rel: i64) -> Result<u32, DisasmError> {
    let to = u32::try_from(i64::from(raw.at) + 2 + rel).ok();
    let inside = to.filter(|to| (*to as usize) < code);
    inside.ok_or_else(|| malformed(raw.at, "a jump out of the code"))
}

/// The most cases one switch is decoded with: each is held as a target of its own.
const MAX_CASES: usize = 1 << 16;

/// The case targets of a switch, from its table in `blob`, case `n` at place `n`.
fn switch(code: usize, blob: &[u8], raw: &Raw) -> Result<Vec<(i64, u32)>, DisasmError> {
    let (count, table) = (raw.fields[0] as usize, raw.fields[1] as usize);
    if count > MAX_CASES {
        return Err(malformed(
            raw.at,
            "a switch of more cases than a decoder holds",
        ));
    }
    let bad = || malformed(raw.at, "a switch table that is not in the program's data");
    let bytes = count.checked_mul(4).ok_or_else(bad)?;
    let end = table.checked_add(bytes).ok_or_else(bad)?;
    let entries = blob.get(table..end).ok_or_else(bad)?;
    let mut cases = Vec::with_capacity(count);
    for (case, entry) in entries.as_chunks::<4>().0.iter().enumerate() {
        let to = target(code, raw, i64::from(i32::from_le_bytes(*entry)))?;
        cases.push((case as i64, to));
    }
    Ok(cases)
}

/// The value type an instruction names for the cells it stores, makes in place or takes out of a box; `None` for any other instruction and for a type the tables do not hold.
// ⚠ Its steps say none of it: `store_value` is a store of bytes, `unbox` a load of them and
// `new_builtin_value` zero cells under the constructor's arguments. `alloc_value` names no type.
pub(super) fn value_type(tables: &Tables<'_>, raw: &Raw, spec: &Spec) -> Option<TypeKey> {
    if spec.status == Status::Unseen {
        return None;
    }
    let n = |i: usize| raw.fields[i] as u32;
    let ty = match spec.act {
        Act::StoreValue(builtin) | Act::UnboxValue(builtin) => {
            tables.ty(raw.at, n(0), builtin).ok()?
        }
        Act::NewBuiltinValue => builtin_type(n(1)),
        _ => return None,
    };
    TypeKey::of(&ty)
}
