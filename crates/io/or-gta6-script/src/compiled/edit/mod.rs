//! A compiled program edited past its constants: a function laid again from a listing, and a
//! native call pointed at another native.
//!
//! ⚠ A function no longer than the one it replaces is laid in its place and the rest of its
//! bytes made no-ops, so the body keeps its length. A longer one is laid after the last function,
//! before the eight zero bytes every measured program ends its code with, and the old entry
//! becomes a jump to it: a call goes to the container's code pointer plus the offset, so every
//! offset the tables and calls name stays good. The code grows into the zero bytes before the
//! next section where they suffice; otherwise the whole code region is laid again at the body's
//! end and the code pointer moved, which no other section's place depends on (two programs of the
//! build keep their code after their other sections). Only the code pointer and length change in
//! the header: the check copy depends on the program's hash alone, and no other checksum of the
//! code was found. The function's extent runs to the next start the tables, the calls and the
//! entry instructions name, so a function only another program calls and that starts with no
//! entry instruction lies inside it and is written over.

use std::collections::BTreeSet;

use crate::bytes::le;

use super::disasm::{self, asm};
use super::{Compiled, CompiledError, Instruction, HEADER_LEN, MAX_OPERANDS, NATIVE, POINTER_BASE};
use crate::compiled_write::encode;
use crate::native_addresses::NativeAddresses;
use crate::opcode::Act;
use crate::program::Program;

mod extents;
mod switches;
use extents::{align, entry_jump, filler, instruction_at, next_section};
pub use extents::{disasm_function, extent, starts};
use switches::{entered_from, move_cases};

const NOP: u16 = 0x00;
const PUSH_FUNCTION: u16 = 0x7E;
const ENTER: u16 = 0x83;
const ENTER_FLAGGED: u16 = 0x84;
const CALL: u16 = 0x85;
const CALL_SHORT: u16 = 0x86;
const JUMP: u16 = 0x9C;
const JUMP_SHORT: u16 = 0x9D;
const ENTER_W: u16 = 0x18E;
/// The zero bytes, four no-ops, every measured program's code ends with (710 of 710).
const CODE_TAIL: usize = 8;
/// What a section's place is a multiple of where the code is laid again.
const SECTION_ALIGN: usize = 16;

/// Why an edit of a function or a native call was refused.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum FunctionError {
    #[error(transparent)]
    Read(#[from] CompiledError),
    #[error(transparent)]
    Asm(#[from] asm::AsmError),
    #[error("no instruction starts at code offset {offset:#X}")]
    NoInstruction { offset: usize },
    #[error("the instruction at code offset {offset:#X} is {mnemonic}, not a native call")]
    NotANativeCall { offset: usize, mnemonic: String },
    #[error(
        "no call of this program names native {rva:#010X}, and a row of its native table cannot be added: each row's word is enciphered for its program by a rule not decoded, so the header's count and the table would stay a native short"
    )]
    NativeNotCalled { rva: u32 },
    #[error(
        "native {rva:#010X} is called here with {args} arguments and {results} results, and the call at code offset {offset:#X} passes {call_args} and takes {call_results}"
    )]
    Arity {
        offset: usize,
        rva: u32,
        args: u8,
        results: u8,
        call_args: u8,
        call_results: u8,
    },
    #[error(
        "the function at code offset {at:#X} takes {room} bytes, fewer than the jump to its replacement at {to:#X} needs"
    )]
    TooShort { at: usize, room: usize, to: usize },
    #[error("at code offset {at:#X}: one byte is left over, and no instruction is one byte long")]
    Unfillable { at: usize },
    #[error(
        "the switch laid at code offset {at:#X} states no offset column, which says where its cases go: keep the offset the listing printed"
    )]
    SwitchWithoutOrigin { at: usize },
    #[error(
        "the case table at {table:#X} of the pooled data is also the switch's at code offset {other:#X}, so its cases cannot move with this function"
    )]
    SharedTable { table: u32, other: usize },
    #[error("the case table at {table:#X}, {count} cases, lies outside the pooled data")]
    TableOutside { table: u32, count: u32 },
    #[error("the case {case} of the switch at code offset {at:#X} lies past the reach of its 32-bit displacement")]
    CaseTooFar { at: usize, case: u32 },
    #[error("the listing holds no instruction, so the function would run on into the next")]
    Empty,
    #[error(
        "the instruction at code offset {from:#X}, outside the function, goes to {to:#X} inside it, which a replaced function would no longer hold"
    )]
    EnteredFrom { from: usize, to: usize },
    #[error("the code would be {len} bytes, more than its 32-bit length states")]
    TooLong { len: usize },
    #[error("the program written no longer reads as one: {0}")]
    Unread(String),
}

/// Where a replaced function's code went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    /// In its own place; the body keeps its length.
    InPlace,
    /// After the last function, the code grown into the zero bytes after it or at the body's end.
    Appended,
    /// After the last function, the whole code region laid again from body offset `code_start`.
    Moved { code_start: usize },
}

/// What [`replace_function`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Replaced {
    pub at: usize,
    /// The code offset the new function starts at: `at`, or where it was appended.
    pub laid_at: usize,
    pub old_len: usize,
    pub new_len: usize,
    pub layout: Layout,
}

/// The body with the function at code offset `at` replaced by the listing `text`; a native the listing names is looked up in `natives`.
pub fn replace_function(
    body: &[u8],
    at: usize,
    text: &str,
    natives: Option<&NativeAddresses>,
) -> Result<(Vec<u8>, Replaced), FunctionError> {
    let program = Compiled::open(body)?;
    let header = program.header;
    let (at, end) = extent(body, at)?;
    entered_from(&program, body, at, end)?;
    let old_len = end - at;
    let reads = Program::read(body).is_ok();
    let measured = asm::assemble(text, at, natives)?;
    if measured.instructions.is_empty() {
        return Err(FunctionError::Empty);
    }
    let new_len = measured.bytes.len();
    let code = &body[header.code_start..header.code_start + header.code_len];

    let in_place = (new_len <= old_len)
        .then(|| filler(old_len - new_len))
        .flatten();
    let mut out = body.to_vec();
    let (laid, layout) = match in_place {
        Some(fill) => {
            let start = header.code_start + at;
            out[start..start + new_len].copy_from_slice(&measured.bytes);
            out[start + new_len..start + old_len].copy_from_slice(&fill);
            (measured, Layout::InPlace)
        }
        None => {
            let tail_at = header.code_len.checked_sub(CODE_TAIL).filter(|t| {
                *t > at
                    && code[*t..].iter().all(|b| *b == 0)
                    && instruction_at(&program, *t).is_ok()
            });
            let insert = tail_at.unwrap_or(header.code_len);
            let laid = asm::assemble(text, insert, natives)?;
            let mut grown = Vec::with_capacity(code.len() + laid.bytes.len());
            grown.extend_from_slice(&code[..insert]);
            grown.extend_from_slice(&laid.bytes);
            grown.extend_from_slice(&code[insert..]);
            let room = end.min(insert) - at;
            grown[at..at + room].copy_from_slice(&entry_jump(at, room, insert)?);
            let len = u32::try_from(grown.len())
                .map_err(|_| FunctionError::TooLong { len: grown.len() })?;
            let old_end = header.code_start + header.code_len;
            let next = next_section(body, old_end);
            // Only zero bytes, which no section holds, are grown into.
            let free = body[old_end..next].iter().all(|b| *b == 0);
            let fits = header.code_start + grown.len() <= next || next == body.len();
            let layout = if free && fits {
                let end = header.code_start + grown.len();
                if end > out.len() {
                    out.resize(align(end), 0);
                }
                out[header.code_start..end].copy_from_slice(&grown);
                Layout::Appended
            } else {
                out[header.code_start..old_end].fill(0);
                let code_start = align(out.len());
                out.resize(code_start, 0);
                out.extend_from_slice(&grown);
                out.resize(align(out.len()), 0);
                le::write_u64(&mut out[0xE8..], POINTER_BASE + code_start as u64);
                Layout::Moved { code_start }
            };
            le::write_u32(&mut out[0xF8..], len);
            (laid, layout)
        }
    };
    move_cases(&mut out, &laid)?;
    Compiled::open(&out)?.facts()?;
    if reads {
        Program::read(&out).map_err(|e| FunctionError::Unread(e.to_string()))?;
    }
    let laid_at = laid.instructions.first().map_or(at, |i| i.offset);
    Ok((
        out,
        Replaced {
            at,
            laid_at,
            old_len,
            new_len,
            layout,
        },
    ))
}

/// Point the native call at code offset `offset` at native `rva`, which another call of the program already names with the same counts.
pub fn set_native_call(body: &mut [u8], offset: usize, rva: u32) -> Result<(), FunctionError> {
    let program = Compiled::open(body)?;
    let ins = instruction_at(&program, offset)?;
    if ins.opcode != NATIVE {
        let mnemonic = disasm::mnemonic(ins.opcode)
            .map_or_else(|| format!("op_{:03X}", ins.opcode), str::to_owned);
        return Err(FunctionError::NotANativeCall { offset, mnemonic });
    }
    let calls = program.natives()?;
    let start = program.header.code_start;
    let Some(named) = calls.iter().find(|call| call.rva == rva) else {
        return Err(FunctionError::NativeNotCalled { rva });
    };
    let (call_args, call_results) = (ins.operands[4], ins.operands[5]);
    if (named.args, named.returns) != (call_args, call_results) {
        return Err(FunctionError::Arity {
            offset,
            rva,
            args: named.args,
            results: named.returns,
            call_args,
            call_results,
        });
    }
    let mut edited = ins;
    edited.operands[..4].copy_from_slice(&rva.to_le_bytes());
    let at = start + offset;
    body[at..at + usize::from(ins.len)].copy_from_slice(&encode(&edited));
    Ok(())
}

#[cfg(test)]
mod tests;
