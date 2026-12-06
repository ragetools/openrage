//! The kind and type of an expression, where the unit and the project state it.

use super::*;

/// The variable and type of the object a statement of an initialiser makes, where it makes one.
pub(super) fn made_var_type(s: &Stmt) -> Option<(Var, TypeKey)> {
    let Stmt::Assign { target, value } = s else {
        return None;
    };
    match strip_wrappers(value) {
        Expr::NewObject(ty) => TypeKey::of(ty).map(|key| (*target, key)),
        _ => None,
    }
}

/// Strips outer `Cast` and `Sugar` wrappers from an expression.
pub(super) fn strip_wrappers(mut e: &Expr) -> &Expr {
    loop {
        match e {
            Expr::Cast { e: inner, .. } | Expr::Sugar { e: inner, .. } => e = inner,
            _ => return e,
        }
    }
}

/// Extracts a `u32` byte offset from a constant expression.
pub(super) fn const_u32(e: &Expr) -> Option<u32> {
    match strip_wrappers(e) {
        Expr::Const(c) => u32::try_from(c.bits).ok(),
        _ => None,
    }
}

/// Extracts the `TypeKey` from a `Kind::Object` or `Kind::Value`.
pub(super) fn kind_type(kind: &Kind) -> Option<TypeKey> {
    match kind {
        Kind::Object(name) | Kind::Value { ty: name, .. } => TypeKey::of_name(name),
        _ => None,
    }
}

/// Looks up the `Kind` of a program global or static from project facts.
fn global_kind(program: u32, offset: u32, statics: bool, cx: &Context<'_>) -> Option<Kind> {
    if let Some(info) = cx.project.programs.get(&program) {
        let stated = match statics {
            true => info.statics.get(&offset),
            false => info.globals.get(&offset),
        };
        if let Some(kind) = stated {
            return Some(kind.clone());
        }
    }
    cx.project
        .cell(program, offset, statics)
        .map(|cell| cell.kind.clone())
}

/// Infers the `TypeKey` of an address or value expression when its type is known.
pub(super) fn expr_type(
    e: &Expr,
    head: &Head,
    this_type: Option<TypeKey>,
    program: u32,
    cx: &Context<'_>,
    depth: u8,
) -> Option<TypeKey> {
    let kind = expr_kind(e, head, this_type, program, cx, depth)?;
    kind_type(&kind)
}

/// Infers the `Kind` of an expression from `head.vars`, globals, field layouts, and call signatures.
fn expr_kind(
    e: &Expr,
    head: &Head,
    this_type: Option<TypeKey>,
    program: u32,
    cx: &Context<'_>,
    depth: u8,
) -> Option<Kind> {
    if depth >= 8 {
        return None;
    }
    match e {
        Expr::Cast { e, .. } => expr_kind(e, head, this_type, program, cx, depth + 1),
        Expr::Sugar {
            kind: ExprSugar::Field { owner },
            e,
        } => {
            let off = match &**e {
                Expr::Load { offset, .. } | Expr::LoadBytes { offset, .. } => Some(*offset),
                Expr::ByteOffset { offset, .. } => const_u32(offset),
                _ => None,
            }?;
            cx.project.field(*owner, off).map(|f| f.kind.clone())
        }
        Expr::Sugar { e, .. } => expr_kind(e, head, this_type, program, cx, depth + 1),
        Expr::Var(Var::Global {
            program: p,
            offset,
            statics,
        })
        | Expr::AddrOf {
            var:
                Var::Global {
                    program: p,
                    offset,
                    statics,
                },
            cell: 0,
        } => global_kind(*p, *offset, *statics, cx),
        Expr::Var(var) | Expr::AddrOf { var, cell: 0 } => {
            if let Some(info) = head.vars.get(var) {
                if !matches!(info.kind, Kind::Unknown) {
                    return Some(info.kind.clone());
                }
            }
            if *var == Var::Param(0) {
                return this_type.map(|key| Kind::Object(key.to_string()));
            }
            None
        }
        Expr::NewObject(ty) => TypeKey::of(ty).map(|key| Kind::Object(key.to_string())),
        Expr::Call {
            callee: Callee::Intrinsic { name, ty, .. },
            args,
            ..
        } => {
            if name == "array_element_address" || name == "array_get_u64" {
                let arr = args.first()?;
                return match expr_kind(arr, head, this_type, program, cx, depth + 1)? {
                    Kind::Array(elem) => Some(*elem),
                    _ => None,
                };
            }
            if let Some(vm_ty) = ty {
                if name.starts_with("cast<")
                    || name.starts_with("try_cast<")
                    || name.starts_with("box<")
                {
                    return TypeKey::of(vm_ty).map(|key| Kind::Object(key.to_string()));
                }
            }
            None
        }
        Expr::Call {
            callee: Callee::Local { at, .. },
            ..
        } => cx
            .project
            .signatures
            .get(&FunctionKey::new(program, *at))
            .map(|sig| sig.result.clone()),
        Expr::Call {
            callee: Callee::Import { program: p, at, .. },
            ..
        } => cx
            .project
            .signatures
            .get(&FunctionKey::new(*p, *at))
            .map(|sig| sig.result.clone()),
        Expr::Load { addr, offset, .. } | Expr::LoadBytes { addr, offset, .. } => {
            let owner = expr_type(addr, head, this_type, program, cx, depth + 1)?;
            cx.project.field(owner, *offset).map(|f| f.kind.clone())
        }
        Expr::ByteOffset { addr, offset } => {
            let off = const_u32(offset)?;
            let owner = expr_type(addr, head, this_type, program, cx, depth + 1)?;
            cx.project.field(owner, off).map(|f| f.kind.clone())
        }
        _ => None,
    }
}
