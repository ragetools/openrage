//! A listing read back to the bytes it prints: the inverse of [`super::listing`] and
//! [`super::function_listing`], line for line, with labels for the targets of jumps and branches.
//!
//! ⚠ A line's offset column is its label, not where it is laid: the lines are laid one after the
//! other from the base asked for. A target `-> 0x...` that is the offset column of a line of the
//! listing goes where that line is laid; any other is a code offset of the program, so a jump out
//! of the function keeps its place when the function moves. A line may also drop both columns and
//! be its mnemonic and operands alone, and `NAME:` on a line of its own labels the next one.

use std::collections::{BTreeMap, HashMap};

use super::{base, condition, frame, implied, op, values};
use crate::compiled::{length, Instruction, MAX_OPERANDS};
use crate::compiled_write::encode;
use crate::native_addresses::NativeAddresses;
use crate::opcode::{self, Act, Field, Frame, Spec, Type};

mod operands;
use operands::read_operands;

/// Why a listing was not assembled.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AsmError {
    #[error("line {line}: {what}")]
    Line { line: usize, what: String },
    #[error("line {line}: the target `{label}` is no label of the listing")]
    NoLabel { line: usize, label: String },
    #[error(
        "line {line}: {mnemonic} reaches {disp} bytes past its opcode word, more than its {width}-byte displacement holds"
    )]
    TooFar {
        line: usize,
        mnemonic: &'static str,
        disp: i64,
        width: u32,
    },
}

/// A switch the listing holds: where it was laid, the offset column it came from, its cases and its table in the pooled data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Switch {
    pub at: usize,
    pub origin: Option<usize>,
    pub count: u32,
    pub table: u32,
}

/// The bytes a listing assembles to, and what laying them elsewhere needs to know.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Assembled {
    pub bytes: Vec<u8>,
    pub instructions: Vec<Instruction>,
    /// Each offset column the listing states, and the code offset its line was laid at.
    pub labels: BTreeMap<usize, usize>,
    pub switches: Vec<Switch>,
}

/// Where a jump or branch goes, as its line states it.
#[derive(Debug, Clone, PartialEq, Eq)]
enum To {
    Offset(i64),
    Label(String),
}

/// One instruction line read: its offset column, the instruction and its displacement still to resolve.
struct Parsed {
    line: usize,
    origin: Option<usize>,
    ins: Instruction,
    /// The operand byte the displacement starts at, its width and where it goes.
    rel: Option<(usize, Type, To)>,
}

/// Assemble `text` as code laid from code offset `base`; a native named rather than given by address is looked up in `natives`.
pub fn assemble(
    text: &str,
    base: usize,
    natives: Option<&NativeAddresses>,
) -> Result<Assembled, AsmError> {
    let mnemonics = mnemonics();
    let mut parsed: Vec<Parsed> = Vec::new();
    let mut named: HashMap<String, usize> = HashMap::new();
    let mut pending: Vec<(usize, String)> = Vec::new();
    for (n, raw) in text.lines().enumerate() {
        let line = n + 1;
        let refused = |what: String| AsmError::Line { line, what };
        let code = raw.split(';').next().unwrap_or("");
        let tokens: Vec<&str> = code.split_whitespace().collect();
        match tokens.as_slice() {
            [] => continue,
            ["function", .., last] if last.ends_with(':') => continue,
            [label] if label.ends_with(':') => {
                let name = &label[..label.len() - 1];
                if !is_label(name) {
                    return Err(refused(format!(
                        "`{name}` is no label: a label starts with a letter or `_`"
                    )));
                }
                pending.push((line, name.to_owned()));
                continue;
            }
            _ => {}
        }
        let (origin, opcode, rest) = columns(&tokens, &mnemonics).map_err(refused)?;
        let (operands, rel) = read_operands(opcode, rest, natives).map_err(refused)?;
        let len = length(opcode).ok_or_else(|| refused(format!("{opcode:#X} is no opcode")))?;
        let ins = Instruction {
            offset: 0,
            opcode,
            len,
            operands,
        };
        let index = parsed.len();
        for (at, name) in pending.drain(..) {
            if named.insert(name.clone(), index).is_some() {
                return Err(AsmError::Line {
                    line: at,
                    what: format!("the label `{name}` is given twice"),
                });
            }
        }
        parsed.push(Parsed {
            line,
            origin,
            ins,
            rel,
        });
    }
    if let Some((line, name)) = pending.pop() {
        return Err(AsmError::Line {
            line,
            what: format!("the label `{name}` labels no instruction"),
        });
    }

    let mut labels = BTreeMap::new();
    let mut at = base;
    for p in &mut parsed {
        p.ins.offset = at;
        if let Some(origin) = p.origin {
            if labels.insert(origin, at).is_some() {
                return Err(AsmError::Line {
                    line: p.line,
                    what: format!("the offset column {origin:#08X} is given twice"),
                });
            }
        }
        at += usize::from(p.ins.len);
    }
    let named: HashMap<String, usize> = named
        .into_iter()
        .map(|(name, index)| (name, parsed[index].ins.offset))
        .collect();

    let mut out = Assembled {
        bytes: Vec::with_capacity(at - base),
        instructions: Vec::with_capacity(parsed.len()),
        labels,
        switches: Vec::new(),
    };
    for p in &mut parsed {
        if let Some((place, width, to)) = &p.rel {
            let to = match to {
                To::Offset(o) => usize::try_from(*o)
                    .ok()
                    .and_then(|o| out.labels.get(&o))
                    .map_or(*o, |at| *at as i64),
                To::Label(name) => match named.get(name) {
                    Some(at) => *at as i64,
                    None => {
                        return Err(AsmError::NoLabel {
                            line: p.line,
                            label: name.clone(),
                        })
                    }
                },
            };
            let disp = to - (p.ins.offset as i64 + 2);
            let fits = match width {
                Type::S8 => i8::try_from(disp).is_ok(),
                _ => i32::try_from(disp).is_ok(),
            };
            if !fits {
                return Err(AsmError::TooFar {
                    line: p.line,
                    mnemonic: op(p.ins.opcode).map_or("op", |row| row.name),
                    disp,
                    width: width.bytes(),
                });
            }
            let n = width.bytes() as usize;
            p.ins.operands[*place..*place + n].copy_from_slice(&disp.to_le_bytes()[..n]);
        }
        if let Some(row) = op(p.ins.opcode).filter(|row| row.act == Act::Switch) {
            let mut count = 0;
            let mut table = 0;
            for (field, value, _) in values(row, &p.ins) {
                match field.0 {
                    "count" => count = value as u32,
                    "table" => table = value as u32,
                    _ => {}
                }
            }
            out.switches.push(Switch {
                at: p.ins.offset,
                origin: p.origin,
                count,
                table,
            });
        }
        out.bytes.extend(encode(&p.ins));
        out.instructions.push(p.ins);
    }
    Ok(out)
}

/// Each mnemonic of the table and its opcode.
fn mnemonics() -> HashMap<&'static str, u16> {
    (0..opcode::COUNT)
        .filter_map(|o| op(o).map(|row| (row.name, o)))
        .collect()
}

/// The opcode a mnemonic names: one of the table, or `op_XXX` for an opcode of which only the length is known.
fn opcode_named(name: &str, mnemonics: &HashMap<&'static str, u16>) -> Option<u16> {
    if let Some(found) = mnemonics.get(name) {
        return Some(*found);
    }
    let hex = name.strip_prefix("op_").filter(|h| h.len() == 3)?;
    let o = u16::from_str_radix(hex, 16).ok()?;
    (opcode::spec(o).is_some() && op(o).is_none()).then_some(o)
}

fn is_hex(token: &str, digits: usize) -> bool {
    token.len() >= digits && token.bytes().all(|b| b.is_ascii_hexdigit())
}

fn is_label(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// A line's offset column where it has one, its opcode, and the tokens of its operands.
fn columns<'t>(
    tokens: &'t [&'t str],
    mnemonics: &HashMap<&'static str, u16>,
) -> Result<(Option<usize>, u16, &'t [&'t str]), String> {
    if let [offset, opcode_column, mnemonic, rest @ ..] = tokens {
        if is_hex(offset, 6) && opcode_column.len() == 3 && is_hex(opcode_column, 3) {
            let stated = u16::from_str_radix(opcode_column, 16).map_err(|e| e.to_string())?;
            let origin = usize::from_str_radix(offset, 16).map_err(|e| e.to_string())?;
            return match opcode_named(mnemonic, mnemonics) {
                Some(o) if o == stated => Ok((Some(origin), o, rest)),
                _ => Err(format!(
                    "the opcode column says {stated:#05X} and the mnemonic is `{mnemonic}`"
                )),
            };
        }
    }
    let [mnemonic, rest @ ..] = tokens else {
        return Err("the line holds no instruction".to_owned());
    };
    let o = opcode_named(mnemonic, mnemonics)
        .ok_or_else(|| format!("no instruction is named `{mnemonic}`"))?;
    Ok((None, o, rest))
}

/// A decimal or `0x` hex number.
fn number(token: &str) -> Option<u64> {
    match token
        .strip_prefix("0x")
        .or_else(|| token.strip_prefix("0X"))
    {
        Some(hex) => u64::from_str_radix(hex, 16).ok(),
        None => token.parse().ok(),
    }
}

#[cfg(test)]
mod tests;
