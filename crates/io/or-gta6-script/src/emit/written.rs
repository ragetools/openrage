//! The source of one program: its globals, its free functions and its classes, nested ones within them.

use super::*;

/// What is still to write of the classes and of those nested in them.
enum Work<'a> {
    /// A class `depth` levels in, and whether a blank line stands before it.
    Open(&'a Class, usize, bool),
    Close(usize),
}

/// [`source`] before the runtime's types are shortened, whether the program's own members are written in a class of their own, and the names of the types declared with no member.
pub(super) fn written_source(
    unit: &Unit,
    cx: &Context<'_>,
    stats: &Stats,
) -> (String, bool, Vec<String>) {
    let imports: Vec<u32> = unit.imports.iter().map(|i| i.program).collect();
    let (natives, addresses) = natives(unit);
    let read = Read {
        front: unit.front,
        natives: &natives,
        by_address: addresses.len(),
        counted: "called",
    };
    let mut out = print::header(unit.program, &imports, &read, cx, stats);
    let lambdas = in_place(unit, cx);
    let hidden = print::Hidden::of(unit, &lambdas, cx);
    let declared = declared_names(unit, cx);
    let mut free: Vec<&Method> = unit.functions.iter().collect();
    free.sort_by_key(|method| method.function.head.at);
    // ⚠ A program whose name has dots is a class in the class of each part before its last, as
    // `a.b` is `b` in `a`: the program `a` and others under it declare that class too, so each
    // is partial, and one nested is public for the code of other programs to reach.
    let path = program_path(unit.program, cx);
    let parts: Vec<&str> = path.split('.').collect();
    // ⚠ The form of old says nothing of who may reach a member, nor does true C# with `access` off.
    let access = (print::true_csharp(&cx.options) && cx.options.on(Pass::Modifiers))
        .then(|| Access::of(unit, &lambdas, cx));
    let shared = access
        .as_ref()
        .is_some_and(|access| access.globals(unit.program, cx));
    let wrap = print::true_csharp(&cx.options) && cx.options.on(Pass::FileClass);
    let globals = globals(
        unit,
        cx,
        if wrap { parts.len() } else { 0 },
        if wrap && shared { "internal " } else { "" },
        wrap,
    );
    let wrapped = wrap && !(free.is_empty() && globals.is_empty());
    let depth = match wrapped {
        true => parts.len(),
        false => 0,
    };
    if wrapped {
        out.push('\n');
        for (n, part) in parts.iter().enumerate() {
            let public = if n == 0 { "" } else { "public " };
            indent(&mut out, n);
            out.push_str(&format!("{public}static partial class {part}\n"));
            indent(&mut out, n);
            out.push_str("{\n");
        }
        out.push_str(globals.strip_prefix('\n').unwrap_or_default());
    } else {
        out.push_str(&globals);
    }
    for (n, method) in free.into_iter().enumerate() {
        if !(wrapped && n == 0 && globals.is_empty()) {
            out.push('\n');
        }
        let mut text = String::new();
        print::method_hiding(&mut text, method, None, depth, cx, &lambdas, &hidden);
        let at = method.function.head.at;
        let reached = access
            .as_ref()
            .is_some_and(|access| access.function(unit.program, at, cx));
        let words = if reached {
            "internal static "
        } else {
            "static "
        };
        match wrapped {
            true => out.push_str(&modified(&text, depth, words)),
            false => out.push_str(&text),
        }
    }
    if wrapped {
        for n in (0..depth).rev() {
            indent(&mut out, n);
            out.push_str("}\n");
        }
    }

    // Where each method of a class stands in the text, for override checks and `this.` omission.
    let mut methods_at: Vec<EmittedMethod> = Vec::new();
    // Emitted non-hidden classes in this unit, for verifying `override` signatures against bases.
    let mut emitted_classes: BTreeMap<TypeKey, EmittedClassInfo> = BTreeMap::new();
    // An explicit stack: classes nest as deep as the closures they were made for.
    let memberless = memberless(unit, &declared, cx);
    // ⚠ The prelude writes the members other programs call of such an interface as a call of
    // the interface, `I.Method_N(object, ...)`: it is a part of it, so the declaration is partial.
    let open_ended: BTreeSet<TypeKey> = (memberless.iter())
        .filter(|class| class.kind == ClassKind::Interface)
        .map(|class| class.key)
        .collect();
    let top = ordered(&unit.classes).into_iter().rev();
    let after = memberless.iter().rev();
    let mut work: Vec<Work<'_>> = after.chain(top).map(|c| Work::Open(c, 0, true)).collect();
    while let Some(item) = work.pop() {
        let (class, depth, gap) = match item {
            Work::Open(class, depth, gap) => (class, depth, gap),
            Work::Close(depth) => {
                indent(&mut out, depth);
                out.push_str("}\n");
                continue;
            }
        };
        // A closure class every member of which is written in place is no class to write.
        if hidden.hides(class.key) {
            continue;
        }
        if gap {
            out.push('\n');
        }
        let shown = types::display(cx.project, cx.names, class.key);
        let name = declared
            .get(&class.key)
            .cloned()
            .unwrap_or_else(|| shown.clone());
        // A nested class other code names is reached from outside the class it is nested in.
        let word = if depth > 0 && access.is_some() {
            "internal "
        } else if open_ended.contains(&class.key) {
            "partial "
        } else {
            ""
        };
        opened(&mut out, class, (&name, &shown), depth, cx, word);
        let mut class_info = EmittedClassInfo {
            kind: class.kind,
            base: class.base,
            virtual_sigs: BTreeSet::new(),
            hiding_sigs: BTreeSet::new(),
        };
        let mut fields: Vec<&Field> = class.fields.iter().collect();
        fields.sort_by_key(|field| (field.is_static, field.offset));
        for field in &fields {
            // ⚠ A nested class's members are reached by the text of the class it is nested in,
            // where a lambda of it is written in place.
            let reached = access.as_ref().is_some_and(|access| {
                depth > 0 || field.is_static || access.field(class.key, field.offset, cx)
            });
            let word = if reached && class.kind != ClassKind::Interface {
                "internal "
            } else {
                ""
            };
            field_line(&mut out, class, field, depth + 1, cx, word);
        }
        let mut methods: Vec<&Method> = class.methods.iter().collect();
        // True C# writes constructors, then properties, then methods, each by offset; the form
        // of old by offset alone.
        let sharp = print::true_csharp(&cx.options);
        methods.sort_by_key(|method| {
            let rank = if sharp { print::member_rank(method) } else { 0 };
            (rank, method.function.head.at)
        });
        // One blank line before a member that is no field, unless it is the first thing in the class.
        let mut written = !fields.is_empty();
        // Track emitted C# signatures within this class so duplicate interface methods
        // (e.g. `CopyTo(Cell, Cell)` or `get_Current()` at two slots) qualify explicitly
        // with their interface instead of triggering `CS0111`, and indexer accessors
        // (`get_Item`/`set_Item`) never collide with `this[...]` (`CS0082`/`CS0470`).
        let mut seen_sigs: BTreeSet<MemberSig> = BTreeSet::new();
        let mut seen_explicit: BTreeSet<(TypeKey, MemberSig)> = BTreeSet::new();
        let mut emitted_indexer = false;
        let has_indexer = sharp
            && cx.options.on(Pass::Accessors)
            && class.kind != ClassKind::Interface
            && methods.iter().any(|m| {
                matches!(
                    print::indexer_part(class, m, cx),
                    print::IndexerPart::Getter(_)
                )
            });
        let implements_indexed_iface = sharp
            && cx.options.on(Pass::Accessors)
            && class.kind != ClassKind::Interface
            && class.interfaces.iter().any(|&iface| {
                let display = types::display(cx.project, cx.names, iface);
                let base = display.split('<').next().unwrap_or(&display);
                let short = base.rsplit('.').next().unwrap_or(base);
                let short = short.split('`').next().unwrap_or(short);
                matches!(
                    short,
                    "IList" | "IDictionary" | "IReadOnlyList" | "IReadOnlyDictionary"
                )
            });
        let class_body_start = out.len();
        // The public members of the class's own that are not static, each with whether it is written to.
        let mut public_sigs: Vec<(OverrideSig, bool)> = Vec::new();
        let mut bare_constructor =
            sharp && cx.options.on(Pass::Modifiers) && lacks_bare_constructor(class, &methods);
        for method in methods {
            // A lambda's body written where it is bound is no member to write again.
            let at = method.function.head.at;
            if method.role == Role::Lambda && lambdas.contains_key(&at) {
                continue;
            }
            // An indexer's setter is written with its getter.
            let part = print::indexer_part(class, method, cx);
            if matches!(part, print::IndexerPart::Setter) {
                continue;
            }
            if bare_constructor && print::member_rank(method) > CONSTRUCTOR_RANK {
                bare_constructor = false;
                emit_bare_constructor(&mut out, &name, depth + 1, &mut written);
            }
            if std::mem::replace(&mut written, true) {
                out.push('\n');
            }
            let start = out.len();
            let mut text = String::new();
            let mut explicit = crate::passes::classes::explicit_interface(class, method, cx);
            match part {
                print::IndexerPart::Getter(setter) => {
                    print::indexer(&mut text, method, setter, &name, depth + 1, cx);
                    if sharp && cx.options.on(Pass::Accessors) && class.kind != ClassKind::Interface
                    {
                        emitted_indexer = true;
                        if let Some(parsed) = parse_override_info(&text) {
                            if let OverrideSig::Indexer { ret, params } = parsed.sig {
                                seen_sigs.insert(MemberSig::Method {
                                    name: "get_Item".to_owned(),
                                    params: params.clone(),
                                });
                                if setter.is_some() {
                                    let mut set_params = params;
                                    set_params.push(ret);
                                    seen_sigs.insert(MemberSig::Method {
                                        name: "set_Item".to_owned(),
                                        params: set_params,
                                    });
                                }
                            }
                        }
                    }
                }
                _ => print::method_hiding_as(
                    &mut text,
                    method,
                    Some((class.key, name.as_str())),
                    explicit,
                    depth + 1,
                    cx,
                    &lambdas,
                    &hidden,
                ),
            }
            if sharp
                && cx.options.on(Pass::Accessors)
                && class.kind != ClassKind::Interface
                && matches!(part, print::IndexerPart::Not)
            {
                if let Some((sig, already_qualified)) = emitted_sig(&text) {
                    if let Some(iface) = explicit {
                        seen_explicit.insert((iface, sig));
                    } else if !already_qualified {
                        let can_qualify = !method.is_static
                            && !matches!(
                                print::written_role(method),
                                Role::Constructor | Role::StaticConstructor | Role::Finalizer
                            );
                        let is_indexer_accessor = matches!(
                            &sig,
                            MemberSig::Method { name, .. }
                                if matches!(name.as_str(), "get_Item" | "set_Item")
                        );
                        let reserved_indexer_accessor = is_indexer_accessor
                            && (emitted_indexer || has_indexer || implements_indexed_iface);
                        // The later of two overloads a cell's argument ties takes another name, as
                        // the later of two alike does.
                        let taken = seen_sigs.contains(&sig) || ties_a_seen(&sig, &seen_sigs);
                        if (taken || reserved_indexer_accessor) && can_qualify {
                            let fallback = (!reserved_indexer_accessor)
                                .then(|| {
                                    fallback_explicit_interface(
                                        class,
                                        method,
                                        &sig,
                                        &seen_explicit,
                                        cx,
                                    )
                                })
                                .flatten();
                            if let Some(iface) = fallback {
                                explicit = Some(iface);
                                text.clear();
                                print::method_hiding_as(
                                    &mut text,
                                    method,
                                    Some((class.key, name.as_str())),
                                    explicit,
                                    depth + 1,
                                    cx,
                                    &lambdas,
                                    &hidden,
                                );
                                seen_explicit.insert((iface, sig));
                            } else {
                                // No valid C# explicit interface target exists (e.g. a BCL interface
                                // whose signature differs, a `get_*`/`set_*` accessor method, or an
                                // undeclared/generic interface). Disambiguate the duplicate member
                                // name by slot/offset so it triggers neither `CS0539`/`CS0538`/`CS0683`
                                // nor `CS0111`/`CS0082`/`CS0470`.
                                let disambiguated =
                                    disambiguate_member_sig(&sig, method, &seen_sigs);
                                text = rename_emitted_member(
                                    &text,
                                    &sig,
                                    disambiguated.name(),
                                    depth + 1,
                                );
                                seen_sigs.insert(disambiguated);
                            }
                        } else {
                            seen_sigs.insert(sig);
                        }
                    }
                }
            }
            let word = access.as_ref().and_then(|access| {
                let primary = member_access(
                    access,
                    class,
                    method,
                    unit,
                    cx,
                    depth > 0,
                    explicit.is_some(),
                );
                let secondary = match part {
                    print::IndexerPart::Getter(Some(setter)) => member_access(
                        access,
                        class,
                        setter,
                        unit,
                        cx,
                        depth > 0,
                        explicit.is_some(),
                    ),
                    _ => None,
                };
                match (primary, secondary) {
                    (Some("public "), _) | (_, Some("public ")) => Some("public "),
                    (Some(w), _) | (_, Some(w)) => Some(w),
                    (None, None) => None,
                }
            });
            match word {
                Some(word) => out.push_str(&modified(&text, depth + 1, word)),
                None => out.push_str(&text),
            }
            let end = out.len();
            let mut override_sig = None;
            if sharp {
                if let Some(parsed) = parse_override_info(&out[start..end]) {
                    if !parsed.is_static && !parsed.already_qualified {
                        if word == Some("public ") {
                            let set = |line: &str| line.trim_start().starts_with("set");
                            let written = out[start..end].lines().any(set);
                            public_sigs.push((parsed.sig.clone(), written));
                        }
                        match parsed.dispatch {
                            MemberDispatch::Virtual => {
                                class_info.virtual_sigs.insert(parsed.sig);
                            }
                            MemberDispatch::Override => {
                                override_sig = Some(parsed.sig);
                            }
                            MemberDispatch::Plain => {
                                class_info.hiding_sigs.insert(parsed.sig.member_key());
                            }
                        }
                    }
                }
            }
            methods_at.push(EmittedMethod {
                start,
                end,
                owner: class.key,
                depth: depth + 1,
                override_sig,
            });
        }
        if bare_constructor {
            emit_bare_constructor(&mut out, &name, depth + 1, &mut written);
        }
        if sharp && cx.options.on(Pass::Modifiers) && class.kind == ClassKind::Class {
            let stubs = unfilled_slot_stubs(class, &out[class_body_start..], cx);
            emit_stubs(&mut out, &stubs, UNFILLED_SLOTS, depth + 1, &mut written);
            let stubs: Vec<String> = instance_conversion(&name, &shown).into_iter().collect();
            emit_stubs(&mut out, &stubs, INSTANCE, depth + 1, &mut written);
        }
        if sharp && class.kind == ClassKind::Interface && class.methods.is_empty() {
            let stubs = interface_slot_stubs(class, cx);
            emit_stubs(&mut out, &stubs, INTERFACE_SLOTS, depth + 1, &mut written);
        }
        if sharp && cx.options.on(Pass::Modifiers) {
            emit_synthetic_operators(
                &mut out,
                class,
                &name,
                depth + 1,
                cx,
                class_body_start,
                &mut written,
            );
        }
        if sharp
            && cx.options.on(Pass::Modifiers)
            && !matches!(class.kind, ClassKind::Interface | ClassKind::Enum)
        {
            let listed: Vec<String> = (class.interfaces.iter())
                .filter(|key| !listed_by_a_base(class.base, **key, cx))
                .map(|key| types::display(cx.project, cx.names, *key))
                .filter(|shown| !declared.values().any(|name| name == shown))
                .collect();
            let stubs = runtime_interface_stubs(&listed, &out[class_body_start..], &public_sigs);
            emit_interface_stubs(&mut out, &stubs, depth + 1, &mut written);
        }
        emitted_classes.insert(class.key, class_info);
        work.push(Work::Close(depth));
        for (n, nested) in ordered(&class.nested).into_iter().enumerate().rev() {
            work.push(Work::Open(nested, depth + 1, written || n > 0));
        }
    }
    // Verify `override` signatures against same-file / BCL / struct ancestors and apply `implied-this`.
    // ⚠ With `fields` off, `this.f_0` is the receiver's own cell and no member.
    let omit_this = cx.options.on(Pass::ImpliedThis)
        && cx.options.on(Pass::Fields)
        && print::true_csharp(&cx.options);
    let statics = omit_this.then(|| print::statics_of(&out));
    if !methods_at.is_empty()
        && (statics.is_some() || methods_at.iter().any(|m| m.override_sig.is_some()))
    {
        let mut rebuilt = String::with_capacity(out.len());
        let mut cursor = 0;
        for m in methods_at {
            rebuilt.push_str(&out[cursor..m.start]);
            let orig = &out[m.start..m.end];
            let mut updated: Option<String> = None;
            if let Some(sig) = &m.override_sig {
                if !valid_override(m.owner, sig, &emitted_classes, cx) {
                    updated = Some(strip_override_from_member(orig, m.depth));
                }
            }
            if let Some(statics) = &statics {
                let src = updated.as_deref().unwrap_or(orig);
                let bare = print::implied_this(src, statics);
                if bare != src {
                    updated = Some(bare);
                }
            }
            rebuilt.push_str(updated.as_deref().unwrap_or(orig));
            cursor = m.end;
        }
        rebuilt.push_str(&out[cursor..]);
        out = rebuilt;
    }
    // The legend says what the words the text uses mean, read from the text written.
    let at = print::header_len(&out);
    let legend = print::legend(&cx.options, cx.names, &out[..at], &out[at..]);
    out.insert_str(at, &legend);
    let memberless = memberless.iter().map(|class| class.key);
    let names = memberless.map(|key| types::display(cx.project, cx.names, key));
    (out, wrapped, names.collect())
}

/// One emitted class member recorded for post-emission override verification and `implied-this`.
struct EmittedMethod {
    start: usize,
    end: usize,
    owner: TypeKey,
    depth: usize,
    override_sig: Option<OverrideSig>,
}
