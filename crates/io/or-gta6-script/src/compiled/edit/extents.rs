//! Where a function's code runs to, and the bytes that fill or jump over what a replaced function leaves.

use super::*;

/// The instruction that starts at code offset `offset`.
pub(super) fn instruction_at(
    program: &Compiled,
    offset: usize,
) -> Result<Instruction, FunctionError> {
    let found = (program.instructions())
        .find(|i| i.as_ref().map_or(true, |i| i.offset >= offset))
        .transpose()?
        .filter(|i| i.offset == offset);
    found.ok_or(FunctionError::NoInstruction { offset })
}

/// The code offsets functions start at: those the container's reader finds where it reads the body, else offset 0, the entry instructions and the targets of the code's own calls.
pub fn starts(body: &[u8]) -> Result<BTreeSet<usize>, CompiledError> {
    let program = Compiled::open(body)?;
    let len = program.header.code_len;
    if let Ok(read) = Program::read(body) {
        return Ok(read.functions.iter().map(|f| f.at as usize).collect());
    }
    let mut starts = BTreeSet::from([0]);
    for ins in program.instructions() {
        let ins = ins?;
        let o = ins.operands;
        let own = o[0] == 0;
        match ins.opcode {
            ENTER | ENTER_FLAGGED | ENTER_W => {
                starts.insert(ins.offset);
            }
            CALL | PUSH_FUNCTION if own => {
                starts.insert(u32::from_le_bytes([o[1], o[2], o[3], 0]) as usize);
            }
            CALL_SHORT if own => {
                starts.insert(usize::from(u16::from_le_bytes([o[1], o[2]])));
            }
            _ => {}
        }
    }
    starts.retain(|at| *at < len);
    Ok(starts)
}

/// The code range of the function that starts at `at`: up to the next start, or the code's end.
pub fn extent(body: &[u8], at: usize) -> Result<(usize, usize), FunctionError> {
    let program = Compiled::open(body)?;
    instruction_at(&program, at)?;
    let starts = starts(body)?;
    let end = starts.range(at + 1..).next().copied();
    Ok((at, end.unwrap_or(program.header.code_len)))
}

/// The function at `at` as a listing [`replace_function`] reads back.
pub fn disasm_function(
    body: &[u8],
    at: usize,
    natives: Option<&NativeAddresses>,
) -> Result<String, FunctionError> {
    let (at, end) = extent(body, at)?;
    let program = Compiled::open(body)?;
    Ok(disasm::function_listing(&program, at, end, natives)?)
}

pub(super) fn plain(opcode: u16, operands: &[u8]) -> Instruction {
    let mut o = [0u8; MAX_OPERANDS];
    o[..operands.len()].copy_from_slice(operands);
    Instruction {
        offset: 0,
        opcode,
        len: crate::compiled::length(opcode).unwrap_or(2),
        operands: o,
    }
}

/// Instructions that do nothing and take `left` bytes: no-ops, and a short jump to the next instruction where `left` is odd.
pub(super) fn filler(left: usize) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(left);
    let nops = match left {
        1 => return None,
        n if n % 2 == 1 => {
            out.extend(encode(&plain(JUMP_SHORT, &[1])));
            (n - 3) / 2
        }
        n => n / 2,
    };
    for _ in 0..nops {
        out.extend(encode(&plain(NOP, &[])));
    }
    Some(out)
}

/// A jump from `at` to `to` and the no-ops after it, `room` bytes in all.
pub(super) fn entry_jump(at: usize, room: usize, to: usize) -> Result<Vec<u8>, FunctionError> {
    let disp = to as i64 - (at as i64 + 2);
    let short = i8::try_from(disp).ok();
    let jumps = [
        i32::try_from(disp)
            .ok()
            .map(|d| plain(JUMP, &d.to_le_bytes())),
        short.map(|d| plain(JUMP_SHORT, &d.to_le_bytes())),
    ];
    let mut too_short = true;
    for jump in jumps.into_iter().flatten() {
        let Some(left) = room.checked_sub(usize::from(jump.len)) else {
            continue;
        };
        too_short = false;
        if let Some(fill) = filler(left) {
            let mut out = encode(&jump);
            out.extend(fill);
            return Ok(out);
        }
    }
    Err(match too_short {
        true => FunctionError::TooShort { at, room, to },
        false => FunctionError::Unfillable { at },
    })
}

/// The body offset of the first section after the code, by the pointers of the header; the body's end where none is.
pub(super) fn next_section(body: &[u8], code_end: usize) -> usize {
    let pointed = (0x08..HEADER_LEN).step_by(8).filter(|at| *at != 0xE8);
    let offsets = pointed.filter_map(|at| le::read_u64(&body[at..]).checked_sub(POINTER_BASE));
    let offsets = offsets.filter_map(|o| usize::try_from(o).ok());
    (offsets.filter(|o| *o >= code_end && *o <= body.len()))
        .min()
        .unwrap_or(body.len())
}

pub(super) fn align(at: usize) -> usize {
    at.div_ceil(SECTION_ALIGN) * SECTION_ALIGN
}
