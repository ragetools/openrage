//! An instruction's operands read from their text and laid as the bytes its fields take.

use super::*;

/// The operand tokens of one line, taken in order.
struct Tokens<'t> {
    rest: &'t [&'t str],
    at: usize,
}

impl<'t> Tokens<'t> {
    fn peek(&self) -> Option<&'t str> {
        self.rest.get(self.at).copied()
    }

    pub(super) fn next(&mut self, what: &str) -> Result<&'t str, String> {
        let token = self.peek().ok_or_else(|| format!("{what} is missing"))?;
        self.at += 1;
        Ok(token)
    }

    fn keyword(&mut self, word: &str) -> Result<(), String> {
        match self.next(&format!("`{word}`"))? {
            found if found == word => Ok(()),
            found => Err(format!("`{word}` was expected, not `{found}`")),
        }
    }

    pub(super) fn number(&mut self, what: &str) -> Result<u64, String> {
        let token = self.next(what)?;
        number(token).ok_or_else(|| format!("{what} `{token}` is no number"))
    }

    /// A keyword and the number after it.
    pub(super) fn after(&mut self, word: &str) -> Result<u64, String> {
        self.keyword(word)?;
        self.number(word)
    }
}

/// The operand bytes a line's tokens state, and its displacement still to resolve.
#[allow(clippy::type_complexity)]
pub(super) fn read_operands(
    opcode: u16,
    rest: &[&str],
    natives: Option<&NativeAddresses>,
) -> Result<([u8; MAX_OPERANDS], Option<(usize, Type, To)>), String> {
    let mut out = [0u8; MAX_OPERANDS];
    let Some(row) = op(opcode) else {
        let n = usize::from(length(opcode).unwrap_or(2)).saturating_sub(2);
        if rest.len() != n {
            return Err(format!(
                "op_{opcode:03X} holds {n} operand bytes and the line states {}",
                rest.len()
            ));
        }
        for (o, token) in out.iter_mut().zip(rest) {
            *o = byte(token)?;
        }
        return Ok((out, None));
    };
    let mut t = Tokens { rest, at: 0 };
    // The operand a mnemonic carries in itself (`push_param_0 arg0`) says nothing more, so a line may drop it.
    if let Some(implied) = implied(row.act) {
        if t.peek() == Some(implied.as_str()) {
            t.at += 1;
        }
    }
    let mut place = 0;
    let mut rel = None;
    for field in row.fields {
        let width = field.1.bytes() as usize;
        if field.0 == "rel" {
            rel = Some((place, field.1, target(row, &mut t)?));
        } else {
            let bytes = field_bytes(row, field, &mut t, natives)?;
            out[place..place + width].copy_from_slice(&bytes[..width]);
        }
        place += width;
    }
    if let Some(left) = t.peek() {
        return Err(format!("`{left}` is no operand of {}", row.name));
    }
    Ok((out, rel))
}

/// One operand byte printed as two hex digits.
fn byte(token: &str) -> Result<u8, String> {
    (token.len() == 2)
        .then(|| u8::from_str_radix(token, 16).ok())
        .flatten()
        .ok_or_else(|| format!("`{token}` is no operand byte"))
}

/// The test and the target of a jump or branch.
fn target(row: &Spec, t: &mut Tokens<'_>) -> Result<To, String> {
    match (condition(row.act), t.peek()) {
        (Some(test), Some("if")) => {
            t.keyword("if")?;
            let mut stated = Vec::new();
            while let Some(token) = t.peek().filter(|token| *token != "->") {
                stated.push(token);
                t.at += 1;
            }
            if stated.join(" ") != test {
                return Err(format!(
                    "{} tests `{test}`, not `{}`",
                    row.name,
                    stated.join(" ")
                ));
            }
        }
        (Some(test), _) => return Err(format!("{} states its test: `if {test}`", row.name)),
        (None, _) => {}
    }
    t.keyword("->")?;
    let token = t.next("the target")?;
    let (negative, digits) = match token.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, token),
    };
    if digits.starts_with("0x") || digits.starts_with("0X") {
        let value = number(digits).and_then(|v| i64::try_from(v).ok());
        let value = value.ok_or_else(|| format!("the target `{token}` is no offset"))?;
        return Ok(To::Offset(if negative { -value } else { value }));
    }
    if is_label(token) {
        return Ok(To::Label(token.to_owned()));
    }
    Err(format!(
        "the target `{token}` is neither an offset nor a label"
    ))
}

/// The bytes of one operand that is no displacement, low byte first, as many as the field holds.
fn field_bytes(
    row: &Spec,
    field: &Field,
    t: &mut Tokens<'_>,
    natives: Option<&NativeAddresses>,
) -> Result<[u8; 8], String> {
    let (name, width) = (field.0, field.1.bytes());
    let value: u64 = match name {
        "index" | "first" => match (frame(row.act), row.act) {
            (Some(frame), _) => {
                let prefix = match frame {
                    Frame::Param => "arg",
                    Frame::Local => "local",
                };
                let token = t.next("the slot")?;
                let digits = token.strip_prefix(prefix);
                let slot = digits.and_then(|d| d.parse::<u64>().ok());
                slot.ok_or_else(|| format!("`{token}` is no slot `{prefix}N`"))?
            }
            (None, Act::BuiltinGlobal) => t.after("global")?,
            (None, _) => t.after(name)?,
        },
        "count" if row.act == Act::Switch => t.after("cases")?,
        "count" | "cells" => t.after("slots")?,
        "size" => t.after("bytes")?,
        "offset" => match row.act {
            Act::Call | Act::PushFunction | Act::TailCall => {
                t.keyword("->")?;
                t.after("func")?
            }
            Act::PushString => t.after("data")?,
            act => {
                let token = t.next("the offset")?;
                let stated = token.strip_prefix('+').and_then(number);
                let stated = stated.ok_or_else(|| format!("`{token}` is no offset `+0x...`"))?;
                stated.checked_sub(base(act)).ok_or_else(|| {
                    format!(
                        "{} adds {:#X} to its offset, more than `{token}`",
                        row.name,
                        base(act)
                    )
                })?
            }
        },
        "import" => t.after("import")?,
        "frame" => {
            let args = t.after("args")?;
            let locals = t.after("locals")?;
            let own = locals.checked_sub(4).filter(|own| *own < 16);
            match own {
                Some(own) if args < 16 => (args << 4) | own,
                _ => {
                    return Err(format!(
                        "a frame of one byte holds args 0 to 15 and locals 4 to 19, not args {args} locals {locals}"
                    ))
                }
            }
        }
        "args" | "params" => t.after("args")?,
        "locals" => {
            let locals = t.after("locals")?;
            (locals.checked_sub(4))
                .ok_or_else(|| format!("a frame has at least 4 locals, not {locals}"))?
        }
        "returns" => t.after("results")?,
        "align_log2" if t.peek() == Some("align_log2") => t.after("align_log2")?,
        "align_log2" => {
            let align = t.after("align")?;
            if !align.is_power_of_two() {
                return Err(format!("align {align} is no power of two"));
            }
            u64::from(align.trailing_zeros())
        }
        "rva" => {
            let token = t.next("the native")?;
            match number(token).filter(|_| token.starts_with("0x")) {
                Some(rva) => rva,
                None => u64::from(native_named(token, natives)?),
            }
        }
        "type" => t.after("type")?,
        "table" => t.after("table")?,
        "zero" if t.peek() == Some("zero") => t.after("zero")?,
        "zero" => 0,
        "raw" | "raw_4" | "program" => {
            let mut bytes = [0u8; 8];
            for b in bytes.iter_mut().take(width as usize) {
                *b = byte(t.next("an operand byte")?)?;
            }
            return Ok(bytes);
        }
        "slot" | "method" | "depth" | "mode" | "flags" => t.after(name)?,
        _ => {
            let token = t.next(name)?;
            number(token)
                .filter(|_| token.starts_with("0x"))
                .ok_or_else(|| format!("`{token}` is no constant `0x...`"))?
        }
    };
    if width < 8 && value >> (8 * width) != 0 {
        return Err(format!(
            "{value} does not fit the {width}-byte operand `{name}` of {}",
            row.name
        ));
    }
    Ok(value.to_le_bytes())
}

/// The address of the one native `natives` names `name`.
fn native_named(name: &str, natives: Option<&NativeAddresses>) -> Result<u32, String> {
    let Some(table) = natives else {
        return Err(format!(
            "the native `{name}` is named, and no table of native names was given: give its address `0x...` or the listings"
        ));
    };
    match table.addresses_named(name).as_slice() {
        [rva] => Ok(*rva),
        [] => Err(format!("no native of the table is named `{name}`")),
        many => Err(format!(
            "{} natives of the table are named `{name}`: give its address `0x...`",
            many.len()
        )),
    }
}
