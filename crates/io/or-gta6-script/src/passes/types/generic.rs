//! The parameters of a member of a runtime generic collection that are of one of its type
//! arguments: a key, a value or an element, and the value `TryGetValue` fills through `out`.

use crate::ir::{Callee, Kind, TypeKey};
use crate::names::Names;
use crate::Project;

/// How a parameter of a collection's member is of the collection's type arguments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Taken {
    /// It is handed a value of the type argument at this place.
    In(usize),
    /// It is filled through `out` with a value of the type argument at this place.
    Out(usize),
}

use Taken::{In, Out};

/// Each member by the generic type it is of, as a list names that type without its namespace, and the parameters after the receiver; `None` for one of no type argument.
// ⚠ The arity picks the overload: `Remove(key)` and `Remove(key, out value)` are two members.
const MEMBERS: &[(&str, &str, &[Option<Taken>])] = &[
    ("Dictionary_2", "TryGetValue", &[Some(In(0)), Some(Out(1))]),
    ("Dictionary_2", "ContainsKey", &[Some(In(0))]),
    ("Dictionary_2", "ContainsValue", &[Some(In(1))]),
    ("Dictionary_2", "Remove", &[Some(In(0))]),
    ("Dictionary_2", "Remove", &[Some(In(0)), Some(Out(1))]),
    ("Dictionary_2", "Add", &[Some(In(0)), Some(In(1))]),
    ("Dictionary_2", "TryAdd", &[Some(In(0)), Some(In(1))]),
    ("Dictionary_2", "get_Item", &[Some(In(0))]),
    ("Dictionary_2", "set_Item", &[Some(In(0)), Some(In(1))]),
    ("List_1", "Add", &[Some(In(0))]),
    ("List_1", "Contains", &[Some(In(0))]),
    ("List_1", "IndexOf", &[Some(In(0))]),
    ("List_1", "Remove", &[Some(In(0))]),
    ("List_1", "Insert", &[None, Some(In(0))]),
    ("List_1", "set_Item", &[None, Some(In(0))]),
    ("HashSet_1", "Add", &[Some(In(0))]),
    ("HashSet_1", "Contains", &[Some(In(0))]),
    ("HashSet_1", "Remove", &[Some(In(0))]),
];

/// Each getter of an element by the generic type it is of, and the type argument it yields a value of.
const ELEMENTS: &[(&str, usize)] = &[("Dictionary_2", 1), ("List_1", 0)];

/// The script type a call of `callee` yields a value of, where it is the getter of an element of a runtime generic collection: the type argument of its elements.
pub(crate) fn element(project: &Project, names: &Names, callee: &Callee) -> Option<TypeKey> {
    let (collection, called, args) = named(project, names, callee)?;
    let (_, at) = ELEMENTS.iter().find(|(owner, _)| *owner == collection)?;
    (called == "get_Item")
        .then(|| args.get(*at).copied())
        .flatten()
}

/// The generic type a virtual call's instance is made from, as a list names it without its namespace, the member its slot is, and the instance's type arguments.
fn named<'p, 'n>(
    project: &'p Project,
    names: &'n Names,
    callee: &Callee,
) -> Option<(&'n str, &'n str, &'p [TypeKey])> {
    let Callee::Virtual { ty, slot, .. } = callee else {
        return None;
    };
    let key = TypeKey::of_name(ty)?;
    let (of, args) = project.types.get(&key)?.generic.as_ref()?;
    let collection = names.type_name(of.0)?;
    let collection = collection.rsplit('.').next().unwrap_or(collection);
    // ⚠ The slot is named on the instance where a list names it there, else on the generic type.
    let called = names
        .method(key, *slot)
        .or_else(|| names.method(*of, *slot))?;
    Some((collection, called, args.as_slice()))
}

/// The member a call of `callee` with `argc` arguments, the receiver first, is of a runtime generic collection: each argument's place among the type arguments, and those arguments.
pub(crate) fn member<'p>(
    project: &'p Project,
    names: &Names,
    callee: &Callee,
    argc: usize,
) -> Option<(&'static [Option<Taken>], &'p [TypeKey])> {
    let (collection, called, args) = named(project, names, callee)?;
    // ⚠ The index of `x[k] = v` is written apart from its value, from the call's first two arguments.
    let (.., params) = MEMBERS.iter().find(|(owner, name, params)| {
        let setter = called == "set_Item" && params.len() == argc;
        *owner == collection && *name == called && (params.len() + 1 == argc || setter)
    })?;
    Some((params, args))
}

/// The type argument argument `n` of a call is of, and whether the call fills it through `out`.
pub(crate) fn argument(
    project: &Project,
    names: &Names,
    callee: &Callee,
    argc: usize,
    n: usize,
) -> Option<(TypeKey, bool)> {
    let (params, args) = member(project, names, callee, argc)?;
    match params.get(n.checked_sub(1)?).copied().flatten()? {
        In(at) => Some((*args.get(at)?, false)),
        Out(at) => Some((*args.get(at)?, true)),
    }
}

/// The kind a variable holding a value of the script type `key` is: a reference to a class, or a value of a value type's cells; `None` for a builtin type.
pub(crate) fn held(project: &Project, key: TypeKey) -> Option<Kind> {
    if key.builtin().is_some() {
        return None;
    }
    let facts = project.types.get(&key)?;
    Some(match facts.is_value() {
        true => Kind::Value {
            ty: key.to_string(),
            cells: facts.byte_size.div_ceil(8).max(1),
        },
        false => Kind::Object(key.to_string()),
    })
}
