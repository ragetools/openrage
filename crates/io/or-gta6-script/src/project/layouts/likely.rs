//! Likely field types: a reference field no store, call or way in types, whose every read fits the
//! layout of one script type alone, likely holds that type; one the stores seen put objects of one
//! type in, likely holds that.

use std::collections::{BTreeMap, BTreeSet};

use super::{
    agreed, declarer, flows, holds_bytes, note, object_of, through_field, waits, Fact, FieldFacts,
    Project, UNTYPED,
};
use crate::ir::{Kind, TypeKey};

/// What a likely reading writes of one reference field: the type it likely holds, and the fields read through it that type's layout lacks, under the type that declares each.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Likely {
    pub ty: TypeKey,
    pub rows: Vec<(TypeKey, FieldFacts)>,
}

/// The script type each reference field of no proved type likely holds: the one every store seen puts (`put_in`); else, among the types its home program and the programs it imports define, the least derived type whose layout has a field of the width and kind of every row read through it, where every other that has them derives from it; else the one argument of the field's generic instance, or the one least derived type of all, whose layout has room for every row.
// ⚠ A likely reading, never a proof: the field may hold an object of a type whose layout agrees
// with the reads by chance, or a way in no reading types may put another. A field some store puts
// an object in is never typed by its reads alone.
pub fn likely_fields(project: &Project) -> BTreeMap<(TypeKey, u32), Likely> {
    let stored = stored(project);
    let reads = untyped_reads(project);
    let mut likely = put_in(project, &reads);
    let mut seen_by: BTreeMap<u32, Vec<TypeKey>> = BTreeMap::new();
    for ((owner, offset), rows) in reads {
        let open = project.field(owner, offset).is_some_and(|field| {
            field.offset == offset && field.bytes == 8 && field.kind == Kind::Pointer
        });
        let Some(facts) = project.types.get(&owner).filter(|_| open) else {
            continue;
        };
        if stored.contains(&(owner, offset)) || likely.contains_key(&(owner, offset)) {
            continue;
        }
        let ends = rows
            .iter()
            .map(|row| u64::from(row.offset) + u64::from(row.bytes));
        let Some(end) = ends.max() else {
            continue;
        };
        let types = seen_by
            .entry(facts.home)
            .or_insert_with(|| visible(project, facts.home));
        let holding = |ty: &TypeKey| holds_bytes(project, *ty, end);
        let roomy = |ty: &TypeKey| rows.iter().all(|row| room_for(project, *ty, row));
        let strict: BTreeSet<TypeKey> = (types.iter().copied().filter(holding))
            .filter(|ty| rows.iter().all(|row| has_row(project, *ty, row)))
            .collect();
        let arguments = facts.generic.as_ref().map(|(_, arguments)| arguments);
        let argued: BTreeSet<TypeKey> = (arguments.into_iter().flatten().copied())
            .filter(|ty| object_type(project, *ty))
            .filter(holding)
            .filter(roomy)
            .collect();
        let one = match one_root(project, &strict) {
            Some(ty) => Some(ty),
            None if argued.len() == 1 => argued.first().copied(),
            None if strict.is_empty() && arguments.is_none() => {
                let room = types.iter().copied().filter(holding).filter(roomy);
                one_root(project, &room.collect())
            }
            None => None,
        };
        if let Some(ty) = one {
            let rows = lacking(project, ty, &rows);
            likely.insert((owner, offset), Likely { ty, rows });
        }
    }
    likely
}

/// The type each reference field of no proved type likely holds where every store seen puts an object of it, and every read through the field and every cast of what it holds fits that type.
// ⚠ The proof leaves these fields untyped: some way in through a base of no type may write any of them.
fn put_in(
    project: &Project,
    reads: &BTreeMap<(TypeKey, u32), Vec<FieldFacts>>,
) -> BTreeMap<(TypeKey, u32), Likely> {
    let mut called = BTreeMap::new();
    let mut open = BTreeSet::new();
    for (owner, fields) in &project.fields {
        for field in fields.iter().filter(|field| field.bytes == 8) {
            if field.kind == Kind::Pointer {
                open.insert((*owner, field.offset));
            } else if let Some(ty) = object_of(project, &field.kind) {
                called.insert((*owner, field.offset), ty);
            }
        }
    }
    let casts = cast(project);
    let put = flows::seen_stores(project, &project.rows.flows, &called, &open);
    let mut likely = BTreeMap::new();
    for (place, ty) in put {
        let rows = reads.get(&place).map_or(&[][..], Vec::as_slice);
        let end = rows
            .iter()
            .map(|row| u64::from(row.offset) + u64::from(row.bytes))
            .max();
        let holding = end.is_none_or(|end| holds_bytes(project, ty, end));
        let roomy = rows.iter().all(|row| room_for(project, ty, row));
        let cast = (casts.get(&place).into_iter().flatten())
            .all(|other| project.is_a(ty, *other) || project.is_a(*other, ty));
        if holding && roomy && cast && object_type(project, ty) {
            let rows = lacking(project, ty, rows);
            likely.insert(place, Likely { ty, rows });
        }
    }
    likely
}

/// The types a cast of what each reference field holds names, by the type that declares it.
fn cast(project: &Project) -> BTreeMap<(TypeKey, u32), BTreeSet<TypeKey>> {
    let mut cast: BTreeMap<(TypeKey, u32), BTreeSet<TypeKey>> = BTreeMap::new();
    for (&(ty, offset), types) in &project.rows.cast {
        let row = FieldFacts {
            offset,
            bytes: 8,
            kind: Kind::Pointer,
        };
        if let Some(owner) = declarer(&project.types, ty, &row) {
            cast.entry((owner, offset)).or_default().extend(types);
        }
    }
    cast
}

/// The rows read through each reference field of no proved type, by the type that declares it and its offset.
fn untyped_reads(project: &Project) -> BTreeMap<(TypeKey, u32), Vec<FieldFacts>> {
    let mut read: BTreeMap<(TypeKey, u32), Vec<FieldFacts>> = BTreeMap::new();
    for seen in &project.rows.chained {
        if seen.links.last().is_none_or(|link| link.refers != UNTYPED) {
            continue;
        }
        let Some((place, _)) = through_field(project, seen) else {
            continue;
        };
        let row = match &seen.fact {
            Fact::Row(_, row) => row.clone(),
            Fact::Truth((_, offset), _) => FieldFacts {
                offset: *offset,
                bytes: 1,
                kind: Kind::Unknown,
            },
            Fact::Made((_, offset), _)
            | Fact::Held((_, offset), _)
            | Fact::Cast((_, offset), _) => FieldFacts {
                offset: *offset,
                bytes: 8,
                kind: Kind::Pointer,
            },
        };
        let rows = read.entry(place).or_default();
        if !rows.contains(&row) {
            rows.push(row);
        }
    }
    read
}

/// The fields some store or way in puts an object in, by the type that declares each.
fn stored(project: &Project) -> BTreeSet<(TypeKey, u32)> {
    let row = |offset: u32| FieldFacts {
        offset,
        bytes: 8,
        kind: Kind::Pointer,
    };
    let rows = &project.rows;
    (rows.made.keys().chain(rows.held.keys()))
        .filter_map(|&(ty, offset)| Some((declarer(&project.types, ty, &row(offset))?, offset)))
        .collect()
}

/// The script types of objects the program `home` and the programs it imports define.
fn visible(project: &Project, home: u32) -> Vec<TypeKey> {
    let Some(info) = project.programs.get(&home) else {
        return Vec::new();
    };
    let programs = std::iter::once(home).chain(info.imports.iter().map(|import| import.program));
    let mut types: Vec<TypeKey> = programs
        .filter_map(|program| project.programs.get(&program))
        .flat_map(|info| info.types.values().copied())
        .filter(|ty| object_type(project, *ty))
        .collect();
    types.sort_unstable();
    types.dedup();
    types
}

/// Whether objects are made of `ty`: a script class that is no generic type itself.
fn object_type(project: &Project, ty: TypeKey) -> bool {
    let facts = project.types.get(&ty);
    let class = facts.is_some_and(|facts| !facts.is_value() && facts.parameters == 0);
    class && ty.builtin().is_none() && !waits(ty)
}

/// The one least derived type of `fits`, where each other derives from it.
fn one_root(project: &Project, fits: &BTreeSet<TypeKey>) -> Option<TypeKey> {
    let mut roots = fits.iter().copied().filter(|ty| {
        let base = project.types.get(ty).and_then(|facts| facts.base);
        !base.is_some_and(|base| fits.iter().any(|other| project.is_a(base, *other)))
    });
    let root = roots.next()?;
    let one = roots.next().is_none() && fits.iter().all(|ty| project.is_a(*ty, root));
    one.then_some(root)
}

/// Whether the layout of `ty` has a field `row` reads: one at its offset of its width and of a kind it agrees with.
fn has_row(project: &Project, ty: TypeKey, row: &FieldFacts) -> bool {
    let field = project.field(ty, row.offset);
    field.is_some_and(|field| field.bytes == row.bytes && agrees(project, &field.kind, &row.kind))
}

/// Whether the layout of `ty` has room for `row`: the field it reads, or no field across its bytes.
fn room_for(project: &Project, ty: TypeKey, row: &FieldFacts) -> bool {
    if project.field(ty, row.offset).is_some() {
        return has_row(project, ty, row);
    }
    let end = u64::from(row.offset) + u64::from(row.bytes);
    let mut at = Some(ty);
    for _ in 0..super::MAX_BASES {
        let Some(key) = at else {
            break;
        };
        let fields = project.fields.get(&key).map_or(&[][..], Vec::as_slice);
        let across = fields.iter().any(|field| {
            let field_end = u64::from(field.offset) + u64::from(field.bytes);
            u64::from(field.offset) < end && u64::from(row.offset) < field_end
        });
        if across {
            return false;
        }
        at = project.types.get(&key).and_then(|facts| facts.base);
    }
    true
}

/// Whether a field of kind `field` may be read as `row` says: the same kind, one of them unknown, two integers or truths of one width, or two references, of script types one of which derives from the other where both name one.
fn agrees(project: &Project, field: &Kind, row: &Kind) -> bool {
    let whole = |kind: &Kind| kind.is_integer() || matches!(kind, Kind::Hash | Kind::Bool);
    let reference = |kind: &Kind| {
        matches!(
            kind,
            Kind::Pointer | Kind::Object(_) | Kind::String | Kind::Array(_)
        )
    };
    let script = |kind: &Kind| match kind {
        Kind::Object(name) => TypeKey::of_name(name),
        _ => None,
    };
    if let (Some(a), Some(b)) = (script(field), script(row)) {
        return project.is_a(a, b) || project.is_a(b, a);
    }
    field == row
        || matches!(field, Kind::Unknown)
        || matches!(row, Kind::Unknown)
        || (whole(field) && whole(row))
        || (reference(field) && reference(row))
}

/// The fields `rows` read that the layout of `ty` lacks, one an offset where the rows there agree, under the type that declares each.
fn lacking(project: &Project, ty: TypeKey, rows: &[FieldFacts]) -> Vec<(TypeKey, FieldFacts)> {
    let mut at: BTreeMap<u32, Vec<FieldFacts>> = BTreeMap::new();
    for row in rows
        .iter()
        .filter(|row| project.field(ty, row.offset).is_none())
    {
        at.entry(row.offset).or_default().push(row.clone());
    }
    let none = BTreeSet::new();
    at.values()
        .filter_map(|rows| agreed(project, rows, &none))
        .filter_map(|row| Some((declarer(&project.types, ty, &row)?, row)))
        .collect()
}

/// Writes each likely type [`likely_fields`] reads into the field where it still settles as a reference of no proved type, with the fields read through it its layout lacks, or with `on` off takes back each one written; returns whether a field changed.
pub fn switch_likely(project: &mut Project, on: bool) -> bool {
    let mut changed = false;
    if on {
        for ((owner, offset), likely) in likely_fields(project) {
            let field = project.fields.get_mut(&owner).and_then(|fields| {
                fields
                    .iter_mut()
                    .find(|field| field.offset == offset && field.kind == Kind::Pointer)
            });
            let Some(field) = field else {
                continue;
            };
            field.kind = Kind::Object(likely.ty.to_string());
            for (ty, row) in likely.rows {
                if project.field(ty, row.offset).is_none() {
                    note(project, ty, row.clone());
                    project.likely_rows.push((ty, row));
                }
            }
            project.likely_fields.push((owner, offset, likely.ty));
            changed = true;
        }
        return changed;
    }
    for (owner, offset, ty) in std::mem::take(&mut project.likely_fields) {
        let written = Kind::Object(ty.to_string());
        let field = project.fields.get_mut(&owner).and_then(|fields| {
            fields
                .iter_mut()
                .find(|field| field.offset == offset && field.kind == written)
        });
        if let Some(field) = field {
            field.kind = Kind::Pointer;
            changed = true;
        }
    }
    for (ty, row) in std::mem::take(&mut project.likely_rows) {
        if let Some(fields) = project.fields.get_mut(&ty) {
            fields.retain(|field| *field != row);
        }
    }
    changed
}

/// Why [`put_in`] takes or leaves the type `ty` for the field at `place`: the reads through it and the casts of it, each with whether it fits.
#[cfg(test)]
pub(super) fn explain_put(project: &Project, place: (TypeKey, u32), ty: TypeKey) -> Vec<String> {
    let reads = untyped_reads(project);
    let rows = reads.get(&place).map_or(&[][..], Vec::as_slice);
    let mut out: Vec<String> = rows
        .iter()
        .map(|row| {
            let end = u64::from(row.offset) + u64::from(row.bytes);
            format!(
                "read {row:?}: holds {} room {}",
                holds_bytes(project, ty, end),
                room_for(project, ty, row)
            )
        })
        .collect();
    for other in cast(project).get(&place).into_iter().flatten() {
        let related = project.is_a(ty, *other) || project.is_a(*other, ty);
        out.push(format!("cast {other}: related {related}"));
    }
    out.push(format!("object type {}", object_type(project, ty)));
    out
}
