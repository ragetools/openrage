//! The steps of one instruction, by what its opcode's row says it does.

use super::*;

/// The steps of one instruction.
pub(in crate::decode) fn of(
    tables: &Tables<'_>,
    raw: &Raw,
    spec: &Spec,
) -> Result<Vec<Op>, DisasmError> {
    let at = raw.at;
    if spec.status == Status::Unseen {
        let name = spec.name;
        let what = format!("`{name}` was met in no program: what it does is not established");
        return Err(malformed(at, what));
    }
    // An operand that is no 64-bit literal fits 32 bits.
    let n = |i: usize| raw.fields[i] as u32;
    let code = tables.program.code.len();
    let jump = || target(code, raw, raw.fields[0] as i64);
    let global = |statics: bool| {
        let program = tables.import(at, n(0))?;
        let offset = n(1);
        Ok::<Var, DisasmError>(Var::Global {
            program,
            offset,
            statics,
        })
    };
    let address = |statics: bool| global(statics).map(|var| Expr::AddrOf { var, cell: 0 });
    let based = |base: u8| u32::from(base) + n(0);
    let ops = match spec.act {
        Act::Nop => vec![Op::Nop],
        Act::PushVar(frame, fixed) => vec![push(Expr::Var(cell(frame, numbered(fixed, n(0)))))],
        Act::PushVars(frame) => {
            let cells = (0..n(1)).map(|k| push(Expr::Var(cell(frame, n(0) + k))));
            cells.collect()
        }
        Act::PushVar2(frame) => vec![
            push(Expr::Var(cell(frame, n(0)))),
            push(Expr::Var(cell(frame, n(0) + 1))),
        ],
        Act::SetVar(frame, fixed) => vec![Op::Set(cell(frame, numbered(fixed, n(0))))],
        // The top of the stack goes to the highest cell.
        Act::SetVars(frame) => {
            let cells = (0..n(1)).rev().map(|k| Op::Set(cell(frame, n(0) + k)));
            cells.collect()
        }
        Act::SetVar2(frame) => vec![Op::Set(cell(frame, n(0) + 1)), Op::Set(cell(frame, n(0)))],
        Act::AddrOfVar(frame) => {
            let var = cell(frame, n(0));
            vec![push(Expr::AddrOf { var, cell: 0 })]
        }
        Act::TeeVar => vec![Op::Copy { depth: 0, cells: 1 }, Op::Set(Var::Local(n(0)))],
        Act::TeeVar2 => vec![
            Op::Copy { depth: 0, cells: 2 },
            Op::Set(Var::Local(n(0) + 1)),
            Op::Set(Var::Local(n(0))),
        ],
        Act::StepVar(frame, down) => stepped(cell(frame, n(0)), down),
        // ⚠ The value pushed is the parameter before the step: a lifter keeps it apart from the cell.
        Act::PostStepParam(down) => {
            let var = Var::Param(n(0));
            let mut ops = vec![push(Expr::Var(var))];
            ops.extend(stepped(var, down));
            ops
        }
        Act::PushInt(value) => vec![int(i32::from(value))],
        Act::PushF1 => vec![push(Expr::Const(Const::f32(1.0)))],
        Act::PushImm => vec![int(n(0) as i32)],
        Act::PushImms => {
            let values = raw.fields.iter().take(spec.fields.len());
            values.map(|value| int(*value as u32 as i32)).collect()
        }
        // The token of a type the tables hold is that type, named. ⚠ Any other stays the number
        // a listing prints as the `float` of the same bits: the number is all the program says.
        Act::PushType => match tables.ty(at, n(0), false) {
            Ok(ty) => vec![call(inline(TYPE_TOKEN, Some(ty)), 0, 1)],
            Err(_) => {
                let (bits, kind) = (u64::from(n(0)), Kind::F32);
                vec![push(Expr::Const(Const { bits, kind }))]
            }
        },
        Act::PushI64 => {
            let (bits, kind) = (raw.fields[0], Kind::U64);
            vec![push(Expr::Const(Const { bits, kind }))]
        }
        Act::PushBit => {
            let (bits, kind) = (1, Kind::U64);
            let one = Expr::Const(Const { bits, kind });
            let bit = Expr::cast(Scalar::I32, Expr::Const(Const::i32(n(0) as i32)));
            vec![push(Expr::binary(BinOp::Shl, one, bit))]
        }
        Act::PushString => {
            let (program, offset) = (tables.program.program, n(0));
            vec![push(Expr::StringConstant { program, offset })]
        }
        Act::PushVector3 => {
            let part = |i: usize| {
                let (bits, kind) = (u64::from(n(i)), Kind::F32);
                Expr::Const(Const { bits, kind })
            };
            let e = Expr::Vector3(Box::new([part(0), part(1), part(2)]));
            vec![Op::Push { e, cells: 2 }]
        }
        Act::Dup => vec![Op::Copy { depth: 0, cells: 1 }],
        Act::DupN => {
            let (depth, cells) = (0, n(0));
            vec![Op::Copy { depth, cells }]
        }
        Act::Pick => match n(0) {
            0 => return Err(malformed(at, "a depth of zero names no cell")),
            depth => vec![Op::Copy {
                depth: depth - 1,
                cells: 1,
            }],
        },
        Act::DropOne => vec![Op::Drop { cells: 1 }],
        Act::DropN => vec![Op::Drop { cells: n(0) }],
        Act::Sink => match n(0) {
            0 => return Err(malformed(at, "a depth of zero names no cell")),
            1 => vec![Op::Nop],
            depth => vec![sink(depth)],
        },
        Act::Load(ty, base) => {
            let offset = based(base);
            vec![Op::Load { ty, offset }]
        }
        Act::LoadP0(ty, base) => {
            let offset = based(base);
            vec![push(Expr::Var(Var::Param(0))), Op::Load { ty, offset }]
        }
        Act::LoadBytes(base) => {
            let (offset, bytes) = (based(base), n(1));
            vec![Op::LoadBytes { offset, bytes }]
        }
        Act::LoadVector(base) => {
            let (offset, bytes) = (based(base), 16);
            vec![Op::LoadBytes { offset, bytes }]
        }
        // An address moved by nothing is the address: a listing prints it alone.
        Act::Offset(base) => match based(base) {
            0 => vec![Op::Nop],
            offset => vec![int(offset as i32), Op::ByteOffset],
        },
        Act::Extract(ty) => {
            let (cells, offset, bytes) = (n(0), n(1), ty.bytes());
            let mut ops = vec![Op::ExtractBytes {
                cells,
                offset,
                bytes,
            }];
            // The bytes come out widened with zeros: a signed field is read again to take its sign.
            if matches!(ty, Scalar::I8 | Scalar::I16 | Scalar::I32) {
                ops.push(Op::Cast(ty));
            }
            ops
        }
        Act::ExtractBytes => {
            let (cells, offset, bytes) = (n(0), n(1), n(2));
            vec![Op::ExtractBytes {
                cells,
                offset,
                bytes,
            }]
        }
        Act::ExtractVector => {
            let (cells, offset, bytes) = (n(0), n(1), 16);
            vec![Op::ExtractBytes {
                cells,
                offset,
                bytes,
            }]
        }
        Act::LoadGlobal(ty, statics) => vec![push(Expr::Var(global(statics)?)), Op::Cast(ty)],
        Act::LoadGlobalBytes(statics) => {
            let (offset, bytes) = (0, n(2));
            vec![push(address(statics)?), Op::LoadBytes { offset, bytes }]
        }
        Act::LoadGlobalVector(statics) => {
            let (offset, bytes) = (0, 16);
            vec![push(address(statics)?), Op::LoadBytes { offset, bytes }]
        }
        Act::GlobalAddress(statics) => vec![push(address(statics)?)],
        Act::BuiltinGlobal => match n(0) {
            3 => {
                let e = Expr::GuidEmpty;
                vec![Op::Push { e, cells: 2 }]
            }
            index @ (0 | 1 | 4) => {
                let base = Box::new(Expr::BuiltinGlobal(index));
                vec![push(Expr::Cell { base, index: 0 })]
            }
            index => {
                let what = format!("the cells of builtin global {index} are not known");
                return Err(malformed(at, what));
            }
        },
        Act::StoreGlobal(ty) => vec![Op::Cast(ty), Op::Set(global(false)?)],
        Act::StoreGlobalBytes(statics) => stored_under(address(statics)?, n(2)),
        Act::StoreGlobalVector => stored_under(address(false)?, 16),
        Act::Store(kind, base) => {
            let offset = based(base);
            vec![Op::Store { kind, offset }]
        }
        Act::StoreBytes(base) => {
            let (offset, bytes) = (based(base), n(1));
            let cells = bytes.div_ceil(8);
            vec![Op::StoreBytes {
                offset,
                bytes,
                cells,
            }]
        }
        Act::StoreF32s(base) => {
            let (offset, cells) = (based(base), n(1));
            vec![Op::StoreF32Slots { offset, cells }]
        }
        Act::StoreU64s(base) => {
            let (offset, cells) = (based(base), n(1));
            let bytes = 8 * cells;
            vec![Op::StoreBytes {
                offset,
                bytes,
                cells,
            }]
        }
        Act::StoreVector(base) => {
            let (offset, bytes, cells) = (based(base), 16, 2);
            vec![Op::StoreBytes {
                offset,
                bytes,
                cells,
            }]
        }
        // A value takes a cell at the least, even one of no bytes.
        Act::StoreValue(builtin) => {
            let bytes = sized(at, &tables.ty(at, n(0), builtin)?)?;
            let (offset, cells) = (0, bytes.div_ceil(8).max(1));
            vec![Op::StoreBytes {
                offset,
                bytes,
                cells,
            }]
        }
        Act::Deref(ty) => vec![Op::Load { ty, offset: 0 }],
        Act::DerefBytes => {
            let (offset, bytes) = (0, n(0));
            vec![Op::LoadBytes { offset, bytes }]
        }
        Act::DerefAt => {
            let (ty, offset) = (Scalar::U64, 0);
            in_place(at, n(0), vec![Op::Load { ty, offset }])?
        }
        Act::Put(kind) => vec![Op::Store { kind, offset: 0 }],
        Act::StepField(base, down) => {
            let offset = based(base);
            vec![Op::Step { offset, down }]
        }
        Act::ZeroBytes => vec![Op::ZeroBytes { bytes: n(0) }],
        // A listing prints the offset and the flags as one number, and so does this.
        Act::PushFunction => {
            let program = tables.import(at, n(0))?;
            let at = n(1) | (n(2) << 24);
            vec![push(Expr::FunctionRef { program, at })]
        }
        Act::PushVirtualFunction => {
            let (ty, slot) = (tables.ty(at, n(0), false)?, n(1));
            vec![Op::VirtualFunctionRef { ty, slot }]
        }
        Act::PushBuiltinFunction => {
            let (method, ty) = (n(0), n(1));
            vec![push(Expr::BuiltinFunctionRef { ty, method })]
        }
        Act::Call => {
            let (program, to) = (tables.import(at, n(0))?, n(1));
            let name = format!("func_{to:06X}");
            let callee = match n(0) {
                0 => Callee::Local { at: to, name },
                _ => Callee::Import {
                    module: format!("program_{program:08X}"),
                    name,
                    program,
                    at: to,
                },
            };
            match tables.signature(program, to) {
                Some((args, returns)) => vec![call(callee, args, returns)],
                None => vec![Op::Unsized {
                    callee,
                    args: None,
                    returns: None,
                }],
            }
        }
        Act::CallVirtual(builtin) => {
            let (args, slot) = (n(0), n(2));
            let ty = tables.ty(at, n(1), builtin)?;
            let returns = match builtin {
                true => opcode::builtin_slot(n(1), slot),
                false => tables.slot_returns(&ty, slot),
            };
            let callee = Callee::Virtual {
                class: ty.name.clone(),
                method: format!("Method_{slot}"),
                ty: ty.name,
                slot,
            };
            match returns {
                Some(returns) => vec![call(callee, args, returns)],
                None => vec![Op::Unsized {
                    callee,
                    args: Some(args),
                    returns: None,
                }],
            }
        }
        Act::CallBuiltin => {
            let (method, ty) = (n(0), n(1));
            let callee = builtin_callee(ty, method);
            match opcode::builtin_method(ty, method) {
                Some((args, returns)) => vec![call(callee, args, returns)],
                None => vec![Op::Unsized {
                    callee,
                    args: None,
                    returns: None,
                }],
            }
        }
        // The code names a native by its handler's address alone: no table of the program gives its hash.
        Act::CallNative => {
            let rva = n(0);
            let callee = Callee::Native {
                namespace: None,
                name: format!("rva_{rva:08X}"),
                hash: 0,
                rva,
            };
            vec![call(callee, n(1), n(2))]
        }
        Act::CallDelegate => vec![call(operation("invoke_delegate"), n(0), n(1))],
        // ⚠ Mode 0 yields null where the object is no such type and mode 1 must hold: `x as T`
        // and `(T)x`. Any other mode is not understood, and keeps its number in its name.
        Act::TypeCast(builtin) => {
            let ty = tables.ty(at, n(0), builtin)?;
            let name = match n(1) {
                0 => "try_cast".to_owned(),
                1 => CAST.to_owned(),
                mode => format!("cast_mode_{mode}"),
            };
            vec![call(typed(&name, &ty), 1, 1)]
        }
        Act::UnboxAddressAt => in_place(at, n(0), vec![int(8), Op::ByteOffset])?,
        Act::UnboxAddress => vec![int(8), Op::ByteOffset],
        Act::Return(fixed) => vec![Op::Return {
            cells: numbered(fixed, n(0)),
        }],
        Act::NewArray(builtin) => {
            let ty = tables.ty(at, n(0), builtin)?;
            let wrapper = format!("NewArray_{}", ty.name);
            vec![Op::NewArray { ty, wrapper }]
        }
        Act::BoxValue(builtin) => {
            let ty = tables.ty(at, n(0), builtin)?;
            let cells = sized(at, &ty)?.div_ceil(8).max(1);
            vec![call(typed("box", &ty), cells, 1)]
        }
        // The value is read past the object's header, a whole cell at the least.
        Act::UnboxValue(builtin) => {
            let bytes = sized(at, &tables.ty(at, n(0), builtin)?)?.max(8);
            vec![Op::LoadBytes { offset: 8, bytes }]
        }
        Act::BoxAt(builtin) => {
            let ty = tables.ty(at, n(0), builtin)?;
            in_place(at, n(1), vec![call(inline("box_at", Some(ty)), 1, 1)])?
        }
        // Two references go under the constructor's arguments: its receiver, and the result under that.
        Act::NewObject => {
            let (ty, depth) = (tables.ty(at, n(0), false)?, n(1));
            let mut ops = vec![push(Expr::NewObject(ty)), Op::Copy { depth: 0, cells: 1 }];
            match depth {
                0 => return Err(malformed(at, "a depth of zero names no cell")),
                1 => {}
                _ => ops.extend([sink(depth + 1), sink(depth + 1)]),
            }
            ops
        }
        Act::NewObjectPlain => vec![push(Expr::NewObject(tables.ty(at, n(0), false)?))],
        Act::NewWeakReference => {
            let name = "weak_reference".to_owned();
            let (byte_size, id, flags) = (0, 0, 0);
            vec![push(Expr::NewObject(VmType {
                name,
                byte_size,
                id,
                flags,
            }))]
        }
        Act::NewBuiltin => {
            let (method, ty) = (n(0), n(1));
            let args = constructor(at, ty, method)?;
            let object = Expr::NewObject(builtin_type(ty));
            let mut ops = vec![push(object), Op::Copy { depth: 0, cells: 1 }];
            if args > 1 {
                ops.extend([sink(args + 1), sink(args + 1)]);
            }
            ops.push(call(builtin_callee(ty, method), args, 0));
            ops
        }
        Act::NewBuiltinValue => {
            let (method, ty) = (n(0), n(1));
            let args = constructor(at, ty, method)?;
            let cells = sized(at, &builtin_type(ty))?.div_ceil(8).max(1);
            let mut ops = value_under(cells, args - 1);
            ops.push(call(builtin_callee(ty, method), args, 0));
            ops
        }
        Act::AllocValue => match n(1) {
            0 => return Err(malformed(at, "a depth of zero names no cell")),
            depth => value_under(n(0), depth - 1),
        },
        // The cells of an element are in no instruction and no table: the lifter finds them.
        Act::ArrayGetValue => vec![Op::Unsized {
            callee: operation("array_get_value"),
            args: Some(2),
            returns: None,
        }],
        Act::ArraySetValue => vec![call(operation("array_set_slots"), 2 + n(0), 0)],
        Act::BytesEqual => {
            let name = format!("bytes_equal_{}", n(0));
            vec![call(operation(&name), 2, 1)]
        }
        Act::Jump => vec![Op::Jump { to: jump()? }],
        // A selector no case takes goes on at the next instruction.
        Act::Switch => {
            let cases = switch(code, &tables.program.strings, raw)?;
            let default = at.saturating_add(raw.len);
            vec![Op::Cast(Scalar::I32), Op::Switch { cases, default }]
        }
        Act::BranchZero(ty, op) => {
            let mut ops = against_zero(op, ty);
            ops.push(Op::Branch { to: jump()? });
            ops
        }
        Act::BranchCompare(op, ty, not) => {
            let mut ops = compare(op, ty, not);
            ops.push(Op::Branch { to: jump()? });
            ops
        }
        Act::Zero(ty, op) => against_zero(op, ty),
        Act::Compare(op, ty, not) => compare(op, ty, not),
        // The instruction holds the value for yes on top, the step the value for no.
        Act::Select => vec![Op::Swap, Op::Select],
        Act::SelectImm => {
            let wide = spec
                .fields
                .first()
                .is_some_and(|field| field.1 == Type::U64);
            let value = |bits: u64| match wide {
                true => {
                    let kind = Kind::U64;
                    Expr::Const(Const { bits, kind })
                }
                false => Expr::Const(Const::i32(bits as u32 as i32)),
            };
            vec![
                push(value(raw.fields[1])),
                push(value(raw.fields[0])),
                Op::Select,
            ]
        }
        Act::Binary(op, ty) => {
            let mut ops = both(ty);
            ops.push(Op::Binary { op, at: ty.kind() });
            ops
        }
        Act::Unary(op, ty) => vec![Op::Cast(ty), Op::Unary(op)],
        // A listing reads the count as the type and then as an `int`.
        Act::Shift(op, ty) => vec![
            Op::Cast(ty),
            Op::Cast(Scalar::I32),
            Op::Swap,
            Op::Cast(ty),
            Op::Swap,
            Op::Binary { op, at: ty.kind() },
        ],
        Act::StepCell(down) => {
            let (op, at) = (step(down), Kind::I32);
            vec![Op::Cast(Scalar::I32), int(1), Op::Binary { op, at }]
        }
        Act::Square => {
            let (op, at) = (BinOp::Mul, Kind::F32);
            vec![
                Op::Cast(Scalar::F32),
                Op::Copy { depth: 0, cells: 1 },
                Op::Binary { op, at },
            ]
        }
        Act::Convert(ty) => vec![Op::Cast(ty)],
        Act::Intrinsic(name, args, returns) => {
            vec![call(operation(name), u32::from(args), u32::from(returns))]
        }
        // A listing passes a barrier each of its operand bytes.
        Act::Barrier => {
            let mut ops = Vec::new();
            for (field, value) in spec.fields.iter().zip(raw.fields) {
                let bytes = (0..field.1.bytes()).map(|byte| (value >> (8 * byte)) as u8);
                ops.extend(bytes.map(|byte| int(i32::from(byte))));
            }
            let args = ops.len() as u32;
            let name = format!("replication_barrier_{}", raw.opcode);
            ops.push(call(inline(&name, None), args, 0));
            ops
        }
        // The operand is the base-two logarithm of the block's alignment, which a listing prints whole.
        Act::StackAlloc => match n(0) {
            log2 @ 0..=30 => vec![
                int(1 << log2),
                call(inline("stack_alloc_zeroed", None), 2, 1),
            ],
            _ => return Err(malformed(at, "an alignment no 32-bit count holds")),
        },
        // The address is of a cell that holds the pointer the elements start at.
        Act::ElementAddress => {
            let (op, at) = (BinOp::Mul, Kind::U32);
            vec![
                Op::Cast(Scalar::U32),
                int(n(0) as i32),
                Op::Binary { op, at },
                Op::Swap,
                Op::Load {
                    ty: Scalar::U64,
                    offset: 0,
                },
                Op::Swap,
                Op::ByteOffset,
            ]
        }
        // ⚠ The depth is the cells of the value on top: the call is handed them, not the depth, and
        // the value itself stays for what drops it after.
        Act::StackAddress => match n(0) {
            0 => return Err(malformed(at, "a depth of zero names no cell")),
            cells => vec![
                Op::Copy { depth: 0, cells },
                call(inline(STACK_VALUE, None), cells, 1),
            ],
        },
        // No program holds one, so nothing was held against the steps such a row would give.
        Act::TailCall | Act::Unwritten | Act::Unknown => {
            let what = format!("no steps are written for `{}`", spec.name);
            return Err(malformed(at, what));
        }
    };
    Ok(ops)
}
