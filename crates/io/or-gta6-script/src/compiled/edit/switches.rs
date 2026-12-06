//! The case tables of switches: where they lie, where their cases go, and moving them with a function laid again.

use super::*;

/// A switch's operand `name`, `None` for any other instruction.
fn switch_field(ins: &Instruction, name: &str) -> Option<u32> {
    let row = disasm::op(ins.opcode).filter(|row| row.act == Act::Switch)?;
    let mut place = 0;
    for field in row.fields {
        let width = field.1.bytes() as usize;
        if field.0 == name {
            let bytes = ins.operands.get(place..place + width)?;
            return Some(bytes.iter().rev().fold(0, |v, b| (v << 8) | u32::from(*b)));
        }
        place += width;
    }
    None
}

/// The case table a switch names, `None` for any other instruction.
fn switch_table(ins: &Instruction) -> Option<u32> {
    switch_field(ins, "table")
}

/// Where in `body` the pooled data the case tables lie in starts, and its length.
fn pooled(body: &[u8]) -> (usize, usize) {
    let at = le::read_u64(&body[0xF0..]).checked_sub(POINTER_BASE);
    let at = at
        .and_then(|o| usize::try_from(o).ok())
        .unwrap_or(usize::MAX);
    (at, le::read_u32(&body[0xFC..]) as usize)
}

/// The code offsets a switch's cases go to, counted from the switch; none for any other instruction.
fn switch_cases(body: &[u8], ins: &Instruction) -> Vec<i64> {
    let (Some(table), Some(count)) = (switch_table(ins), switch_field(ins, "count")) else {
        return Vec::new();
    };
    let (blob_at, blob_len) = pooled(body);
    (0..count as usize)
        .filter_map(|case| {
            let place = (table as usize).checked_add(4 * case)?;
            let at = blob_at
                .checked_add(place)
                .filter(|_| place + 4 <= blob_len)?;
            let rel = le::read_i32(body.get(at..at.checked_add(4)?)?);
            Some(ins.offset as i64 + 2 + i64::from(rel))
        })
        .collect()
}

/// Refused where an instruction outside `[at, end)` jumps, branches or switches past its start
/// into it: code shared across functions, which a replaced function would no longer hold.
pub(super) fn entered_from(
    program: &Compiled,
    body: &[u8],
    at: usize,
    end: usize,
) -> Result<(), FunctionError> {
    let inside = |t: i64| (at as i64) < t && t < end as i64;
    for ins in program.instructions() {
        let ins = ins?;
        if (at..end).contains(&ins.offset) {
            continue;
        }
        let jumps = disasm::target(&ins).map(|t| t as i64);
        let mut goes = jumps.into_iter().chain(switch_cases(body, &ins));
        if let Some(to) = goes.find(|t| inside(*t)) {
            return Err(FunctionError::EnteredFrom {
                from: ins.offset,
                to: to as usize,
            });
        }
    }
    Ok(())
}

/// Points each case of the switches a listing laid at what its line's targets became: the table keeps its place, its entries are counted from the switch.
pub(super) fn move_cases(out: &mut [u8], laid: &asm::Assembled) -> Result<(), FunctionError> {
    let (blob_at, blob_len) = pooled(out);
    let mut writes: Vec<(usize, i32)> = Vec::new();
    for switch in &laid.switches {
        let origin = switch
            .origin
            .ok_or(FunctionError::SwitchWithoutOrigin { at: switch.at })?;
        let outside = FunctionError::TableOutside {
            table: switch.table,
            count: switch.count,
        };
        let bytes = (switch.count as usize).checked_mul(4);
        let end = bytes.and_then(|n| n.checked_add(switch.table as usize));
        let table = match end {
            Some(end)
                if end <= blob_len && blob_at.checked_add(end).is_some_and(|e| e <= out.len()) =>
            {
                blob_at + switch.table as usize
            }
            _ => return Err(outside),
        };
        for case in 0..switch.count {
            let place = table + case as usize * 4;
            let old = le::read_i32(&out[place..]);
            let was = origin as i64 + 2 + i64::from(old);
            let now = usize::try_from(was)
                .ok()
                .and_then(|was| laid.labels.get(&was))
                .map_or(was, |at| *at as i64);
            let rel = i32::try_from(now - (switch.at as i64 + 2)).map_err(|_| {
                FunctionError::CaseTooFar {
                    at: switch.at,
                    case,
                }
            })?;
            if rel != old {
                writes.push((place, rel));
            }
        }
        if writes
            .iter()
            .any(|(place, _)| (table..table + 4 * switch.count as usize).contains(place))
        {
            let program = Compiled::open(out)?;
            for ins in program.instructions() {
                let ins = ins?;
                if ins.offset != switch.at && switch_table(&ins) == Some(switch.table) {
                    return Err(FunctionError::SharedTable {
                        table: switch.table,
                        other: ins.offset,
                    });
                }
            }
        }
    }
    for (place, rel) in writes {
        le::write_i32(&mut out[place..], rel);
    }
    Ok(())
}
