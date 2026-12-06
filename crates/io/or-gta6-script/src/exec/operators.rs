//! What an operator, a cast or a conversion makes of cells, and which cells a run made up.

use super::*;

/// Whether the bits of `e` are ones a run made up and no operator of the function computed: a variable, a piece of one, a load, a choice between such.
pub(super) fn made_up(e: &Expr) -> bool {
    let mut e = e;
    loop {
        match e {
            Expr::Cast { e: inner, .. } | Expr::Sugar { e: inner, .. } => e = &**inner,
            Expr::Var(_)
            | Expr::Cell { .. }
            | Expr::Cells(_)
            | Expr::Load { .. }
            | Expr::LoadBytes { .. }
            | Expr::ExtractBytes { .. }
            | Expr::Select { .. } => return true,
            _ => return false,
        }
    }
}

/// What `op` at the kind `at` makes of two cells; `None` for an operator the oracle does not work at that kind.
pub(super) fn operated(op: BinOp, at: &Kind, a: u64, b: u64) -> Option<u64> {
    let ordered = |o: Option<std::cmp::Ordering>| match (op, o) {
        (BinOp::Eq, o) => Some(o.is_some_and(std::cmp::Ordering::is_eq)),
        (BinOp::Ne, o) => Some(!o.is_some_and(std::cmp::Ordering::is_eq)),
        (BinOp::Lt, o) => Some(o.is_some_and(std::cmp::Ordering::is_lt)),
        (BinOp::Le, o) => Some(o.is_some_and(std::cmp::Ordering::is_le)),
        (BinOp::Gt, o) => Some(o.is_some_and(std::cmp::Ordering::is_gt)),
        (BinOp::Ge, o) => Some(o.is_some_and(std::cmp::Ordering::is_ge)),
        _ => None,
    };
    match at {
        Kind::Bool => {
            let (a, b) = (a != 0, b != 0);
            match op {
                BinOp::And => Some(u64::from(a & b)),
                BinOp::Or => Some(u64::from(a | b)),
                BinOp::Xor => Some(u64::from(a ^ b)),
                _ => ordered(Some(a.cmp(&b))).map(u64::from),
            }
        }
        Kind::I8 | Kind::U8 | Kind::I16 | Kind::U16 | Kind::I32 => {
            let (a, b) = (a as i32, b as i32);
            let value = match op {
                BinOp::Add => Some(a.wrapping_add(b)),
                BinOp::Sub => Some(a.wrapping_sub(b)),
                BinOp::Mul => Some(a.wrapping_mul(b)),
                BinOp::Div => Some(if b == 0 { 0 } else { a.wrapping_div(b) }),
                BinOp::Rem => Some(if b == 0 { 0 } else { a.wrapping_rem(b) }),
                BinOp::And => Some(a & b),
                BinOp::Or => Some(a | b),
                BinOp::Xor => Some(a ^ b),
                BinOp::Shl => Some(a.wrapping_shl(b as u32)),
                BinOp::Shr => Some(a.wrapping_shr(b as u32)),
                _ => None,
            };
            match value {
                Some(value) => Some(value as i64 as u64),
                None => ordered(Some(a.cmp(&b))).map(u64::from),
            }
        }
        Kind::U32 | Kind::Hash => {
            let (a, c) = (a as u32, b as u32);
            let value = match op {
                BinOp::Add => Some(a.wrapping_add(c)),
                BinOp::Sub => Some(a.wrapping_sub(c)),
                BinOp::Mul => Some(a.wrapping_mul(c)),
                BinOp::Div => Some(a.checked_div(c).unwrap_or(0)),
                BinOp::Rem => Some(a.checked_rem(c).unwrap_or(0)),
                BinOp::And => Some(a & c),
                BinOp::Or => Some(a | c),
                BinOp::Xor => Some(a ^ c),
                BinOp::Shl => Some(a.wrapping_shl(b as u32)),
                BinOp::Shr => Some(a.wrapping_shr(b as u32)),
                _ => None,
            };
            match value {
                Some(value) => Some(u64::from(value)),
                None => ordered(Some(a.cmp(&c))).map(u64::from),
            }
        }
        Kind::I64 => {
            let (a, c) = (a as i64, b as i64);
            let value = match op {
                BinOp::Add => Some(a.wrapping_add(c)),
                BinOp::Sub => Some(a.wrapping_sub(c)),
                BinOp::Mul => Some(a.wrapping_mul(c)),
                BinOp::Div => Some(if c == 0 { 0 } else { a.wrapping_div(c) }),
                BinOp::Rem => Some(if c == 0 { 0 } else { a.wrapping_rem(c) }),
                BinOp::And => Some(a & c),
                BinOp::Or => Some(a | c),
                BinOp::Xor => Some(a ^ c),
                BinOp::Shl => Some(a.wrapping_shl(b as u32)),
                BinOp::Shr => Some(a.wrapping_shr(b as u32)),
                _ => None,
            };
            match value {
                Some(value) => Some(value as u64),
                None => ordered(Some(a.cmp(&c))).map(u64::from),
            }
        }
        Kind::U64 => {
            let value = match op {
                BinOp::Add => Some(a.wrapping_add(b)),
                BinOp::Sub => Some(a.wrapping_sub(b)),
                BinOp::Mul => Some(a.wrapping_mul(b)),
                BinOp::Div => Some(a.checked_div(b).unwrap_or(0)),
                BinOp::Rem => Some(a.checked_rem(b).unwrap_or(0)),
                BinOp::And => Some(a & b),
                BinOp::Or => Some(a | b),
                BinOp::Xor => Some(a ^ b),
                BinOp::Shl => Some(a.wrapping_shl(b as u32)),
                BinOp::Shr => Some(a.wrapping_shr(b as u32)),
                _ => None,
            };
            value.or_else(|| ordered(Some(a.cmp(&b))).map(u64::from))
        }
        Kind::F32 => {
            let (a, b) = (f32::from_bits(a as u32), f32::from_bits(b as u32));
            let value = match op {
                BinOp::Add => Some(a + b),
                BinOp::Sub => Some(a - b),
                BinOp::Mul => Some(a * b),
                BinOp::Div => Some(a / b),
                BinOp::Rem => Some(a % b),
                _ => None,
            };
            match value {
                Some(value) => Some(u64::from(value.to_bits())),
                None => ordered(a.partial_cmp(&b)).map(u64::from),
            }
        }
        Kind::F64 => {
            let (a, b) = (f64::from_bits(a), f64::from_bits(b));
            let value = match op {
                BinOp::Add => Some(a + b),
                BinOp::Sub => Some(a - b),
                BinOp::Mul => Some(a * b),
                BinOp::Div => Some(a / b),
                BinOp::Rem => Some(a % b),
                _ => None,
            };
            match value {
                Some(value) => Some(value.to_bits()),
                None => ordered(a.partial_cmp(&b)).map(u64::from),
            }
        }
        // Whole cells, which only equality compares.
        _ => match op {
            BinOp::Eq => Some(u64::from(a == b)),
            BinOp::Ne => Some(u64::from(a != b)),
            _ => None,
        },
    }
}

pub(super) fn cast(to: Scalar, bits: u64) -> u64 {
    match to {
        Scalar::I8 => bits as i8 as i64 as u64,
        Scalar::U8 => u64::from(bits as u8),
        Scalar::I16 => bits as i16 as i64 as u64,
        Scalar::U16 => u64::from(bits as u16),
        Scalar::I32 => bits as i32 as i64 as u64,
        Scalar::U32 | Scalar::F32 => u64::from(bits as u32),
        Scalar::I64 | Scalar::U64 | Scalar::F64 => bits,
    }
}

/// What the conversion `name` from one integer to another makes of a cell: the cell read as the one and widened as the other.
pub(super) fn converted(name: &str, cell: Option<u64>) -> Option<u64> {
    let (from, to) = name.split_once("_to_")?;
    let (from, to) = (Scalar::from_name(from)?, Scalar::from_name(to)?);
    let integer = |ty: Scalar| !matches!(ty, Scalar::F32 | Scalar::F64);
    (integer(from) && integer(to)).then_some(cast(to, cast(from, cell?)))
}

/// A cell as a value of `kind` widens to it; any cell for a kind that fills one or says nothing of its bits.
pub(super) fn widened(kind: &Kind, cell: u64) -> u64 {
    match kind {
        Kind::Bool => cell & 1,
        Kind::I8 => cast(Scalar::I8, cell),
        Kind::U8 => cast(Scalar::U8, cell),
        Kind::I16 => cast(Scalar::I16, cell),
        Kind::U16 => cast(Scalar::U16, cell),
        Kind::I32 => cast(Scalar::I32, cell),
        Kind::U32 | Kind::Hash | Kind::F32 => cast(Scalar::U32, cell),
        _ => cell,
    }
}
