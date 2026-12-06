use super::*;

#[test]
fn every_object_handed_to_a_parameter_the_calls_type_is_of_its_type_and_no_other_way_reaches_it() {
    let what = "the parameters a project types by their calls, against every call and reference of a folder of lifted listings";
    let Some(paths) = listings(what) else {
        return;
    };
    let Some(project) = whole_project() else {
        or_test_support::skip_corpus(what, format!("set {PROJECT} to the project of the folder"));
        return;
    };
    if project.handed.is_empty() {
        or_test_support::skip_corpus(
            what,
            "the project types no parameter by its calls".to_owned(),
        );
        return;
    }
    let unread = Handed {
        project: &project,
        dispatch: None,
        unresolved: Mutex::new(BTreeSet::new()),
    };
    // ⚠ Named or not, a slot a typed function fills is held: by the tables where they are named.
    let dispatch = std::env::var_os(PROGRAMS)
        .is_some()
        .then(|| programs(what))
        .flatten()
        .map(|paths| Dispatch::of(&paths, &project, &unread));
    let handed = Handed {
        project: &project,
        dispatch: dispatch.as_ref(),
        unresolved: Mutex::new(BTreeSet::new()),
    };
    // ⚠ Where the compiled programs are named, their own code is what is held: a listing names a
    // type of the runtime by a name and not by its number, so it does not say which a call goes
    // through.
    if dispatch.is_some() {
        let Some(paths) = programs(what) else {
            return;
        };
        let mut found = Found::all(each(&paths, |path| handed.compiled(path)));
        handed.slots(&mut found);
        handed.fields_census(&mut found);
        found.count("results the rounds type", project.returned.len() as u64);
        let cells = project.handed.values().map(|cells| cells.len() as u64);
        found.count("parameter cells the calls type", cells.sum());
        found.keep(SHOWN);
        eprintln!("HANDED: {} compiled program(s)", paths.len());
        found.report("HANDED");
        assert!(found.wrong.is_empty());
        return;
    }
    let compiled = project.types.values().any(|facts| !facts.slots.is_empty());
    let names = Names::default();
    let found = each(&paths, |path| {
        let mut found = Found::default();
        let text = std::fs::read_to_string(path).expect("the listing is text");
        let stem = stem(path);
        let Ok(listing) = Listing::open(&text) else {
            found.wrong("listings refused", &stem, "does not open");
            return found;
        };
        let imported: Vec<u32> = listing
            .imports
            .iter()
            .map(|import| import.program)
            .collect();
        let cx = Context::baseline(&names);
        for f in listing.functions() {
            let Ok(f) = f else {
                found.wrong("listings refused", &stem, "a function does not read");
                break;
            };
            let at = format!("{stem}: {}", f.head.name);
            let own = FunctionKey::new(f.head.program, f.head.at);
            if matches!(f.head.name.as_str(), "main" | "initialize") && handed.any(&own) {
                found.wrong(
                    "parameters the calls type, reached another way",
                    &at,
                    "the engine runs it",
                );
            }
            // Code no listing holds may call any function of its program and of those it imports,
            // unless the project read that code from the compiled programs, whose types state
            // their slots as no listing does: every function there lifted or had its calls
            // counted as code no part read, and no listing shows them here.
            if f.head.incomplete.is_some() && (compiled || project.calls.contains_key(&own)) {
                found.count(
                    "functions the listing holds no body for and the project read",
                    1,
                );
                continue;
            }
            if f.head.incomplete.is_some() {
                let programs: BTreeSet<u32> = std::iter::once(f.head.program)
                    .chain(imported.iter().copied())
                    .collect();
                let reached = project
                    .handed
                    .keys()
                    .filter(|key| programs.contains(&key.program()));
                if let Some(key) = reached.into_iter().next() {
                    let why = format!(
                        "holds no body, and may call func_{:06X} of program {:08X}",
                        key.at(),
                        key.program()
                    );
                    found.wrong("parameters the calls type, reached another way", &at, &why);
                }
                continue;
            }
            let Ok(mut lowered) = cfg::lower(f) else {
                continue;
            };
            // As the index reads it: values whole, and the cells of each known.
            let mut stats = Stats::default();
            passes::values::run_in(&mut lowered, &cx, &mut stats);
            passes::types::run_in(&mut lowered, &cx, &mut stats);
            handed.held(&lowered, &mut found, &at);
            handed.returns(&lowered, &mut found, &at);
            handed.stores(&lowered, &mut found, &at);
        }
        found.keep(SHOWN);
        found
    });
    let mut found = Found::all(found);
    handed.slots(&mut found);
    handed.fields_census(&mut found);
    found.count(
        "parameter cells the calls type",
        project
            .handed
            .values()
            .map(|cells| cells.len() as u64)
            .sum(),
    );
    found.keep(SHOWN);
    eprintln!("HANDED: {} listing(s)", paths.len());
    found.report("HANDED");
    assert!(found.wrong.is_empty());
}

#[test]
fn the_holds_of_plain_kinds_fail_where_the_code_hands_a_value_of_another() {
    use crate::project::signatures::tests::{function, listing};
    let functions = [
        function("void", 0x10, 1, "Native.DEMO.USE(p0); return;"),
        function(
            "VmValue",
            0x20,
            1,
            "if (((as_i32(p0) == 0))) { return load_u64(p0, 0x8); } return 4;",
        ),
        // An `int`, and a byte widened with zeroes, which reads as the same `int`.
        function(
            "void",
            0x100,
            1,
            "func_000010(((as_i32(p0) + as_i32(1)))); func_000010(load_u8(p0, 0x8)); return;",
        ),
        // A whole cell, a float and a constant no `int` widens to.
        function(
            "void",
            0x110,
            1,
            "func_000010(load_u64(p0, 0x8)); func_000010(((as_f32(p0) * as_f32(2.5f)))); func_000010(0x100000000); return;",
        ),
    ];
    let text = listing(1, &functions);
    let check = |kind: Kind| -> Vec<String> {
        let mut project = Project::default();
        let cell = |kind: Kind| Param { kind, cells: 1 };
        let takes = Signature {
            params: vec![cell(kind.clone())],
            returns: 0,
            result: Kind::Unknown,
        };
        let gives = Signature {
            params: vec![cell(Kind::Unknown)],
            returns: 1,
            result: kind,
        };
        project.signatures.insert(FunctionKey::new(1, 0x10), takes);
        project.signatures.insert(FunctionKey::new(1, 0x20), gives);
        project
            .handed
            .insert(FunctionKey::new(1, 0x10), BTreeSet::from([0]));
        project.returned.insert(FunctionKey::new(1, 0x20));
        let handed = Handed {
            project: &project,
            dispatch: None,
            unresolved: Mutex::new(BTreeSet::new()),
        };
        let mut found = Found::default();
        let names = Names::default();
        let cx = Context::baseline(&names);
        let listing = Listing::open(&text).expect("the listing opens");
        for f in listing.functions() {
            let mut f = cfg::lower(f.expect("the function reads")).expect("it lowers");
            let mut stats = Stats::default();
            passes::values::run_in(&mut f, &cx, &mut stats);
            passes::types::run_in(&mut f, &cx, &mut stats);
            let at = format!("func_{:06X}", f.head.at);
            handed.held(&f, &mut found, &at);
            handed.returns(&f, &mut found, &at);
        }
        found.wrong
    };
    let wrong = check(Kind::I32);
    assert_eq!(wrong.len(), 4, "{wrong:#?}");
    assert!(
        wrong.iter().all(|why| !why.contains("func_000100")),
        "{wrong:#?}"
    );
    // Typed a float, the `int` and the byte are of another kind.
    let wrong = check(Kind::F32);
    assert!(
        wrong
            .iter()
            .filter(|why| why.contains("func_000100"))
            .count()
            == 2,
        "{wrong:#?}"
    );
}

#[test]
fn the_holds_of_results_slot_lines_and_fields_fail_where_the_code_shows_another_type() {
    use crate::project::signatures::tests::{function, listing};
    use crate::project::{FieldFacts, TypeFacts};
    let ty = |n: u64| TypeKey(0x0000_0001_0000_0000 | n);
    let new = |n: u64| format!("Vm.NewObject(new VmType(\"{}\"))", ty(n));
    let object = |n: u64| Kind::Object(ty(n).to_string());
    let stored = format!("store_ref({}, 0x10, {}); return;", new(0xC1), new(0xB1));
    let functions = [
        function("VmValue", 0x10, 0, &format!("return {};", new(0xB1))),
        function("VmValue", 0x20, 0, "return 5;"),
        function("void", 0x30, 0, &stored),
        function(
            "VmValue",
            0x40,
            2,
            "return Virtual.type_00000001000000C1.Method_6(p0, p1);",
        ),
    ];
    let text = listing(1, &functions);
    let typed = |base: Option<TypeKey>| {
        let mut project = Project::default();
        for (n, base) in [(0xA1, None), (0xB1, base), (0xC1, None)] {
            let facts = TypeFacts {
                base,
                slots: BTreeMap::from([(6, FunctionKey::new(1, 0x10))]),
                ..TypeFacts::default()
            };
            project.types.insert(ty(n), facts);
        }
        for at in [0x10, 0x20] {
            let signature = Signature {
                params: Vec::new(),
                returns: 1,
                result: object(0xA1),
            };
            project
                .signatures
                .insert(FunctionKey::new(1, at), signature);
        }
        project
            .slot_results
            .insert(FunctionKey::new(1, 0x10), object(0xA1));
        let field = FieldFacts {
            offset: 0x10,
            bytes: 8,
            kind: object(0xA1),
        };
        project.fields.insert(ty(0xC1), vec![field]);
        project
    };
    let check = |project: &Project| -> BTreeSet<String> {
        let handed = Handed {
            project,
            dispatch: None,
            unresolved: Mutex::new(BTreeSet::new()),
        };
        let mut found = Found::default();
        let names = Names::default();
        let cx = Context::baseline(&names);
        let listing = Listing::open(&text).expect("the listing opens");
        for f in listing.functions() {
            let mut f = cfg::lower(f.expect("the function reads")).expect("it lowers");
            let mut stats = Stats::default();
            passes::values::run_in(&mut f, &cx, &mut stats);
            passes::types::run_in(&mut f, &cx, &mut stats);
            handed.returns(&f, &mut found, "f");
            handed.slot_calls(&f, &mut found, "f");
            handed.stores(&f, &mut found, "f");
        }
        let what = |line: &String| line.split(": ").next().unwrap_or_default().to_owned();
        found.wrong.iter().map(what).collect()
    };
    let unrelated = check(&typed(None));
    for what in [
        "objects of another type handed back as results the project types",
        "constants handed back as results the project types",
        "objects of another type stored to fields the project types",
        "calls through a slot whose line's result the project types, unheld",
    ] {
        assert!(unrelated.contains(what), "{what}: {unrelated:?}");
    }
    // An object of a type under the one said stands for it; a constant and a call no table
    // says the targets of never do.
    let under = check(&typed(Some(ty(0xA1))));
    let expected = BTreeSet::from([
        "constants handed back as results the project types".to_owned(),
        "calls through a slot whose line's result the project types, unheld".to_owned(),
    ]);
    assert_eq!(under, expected);
    // An object a parameter's type bounds may be of an interface, or of a class under its own.
    let bounded = function(
        "void",
        0x50,
        1,
        &format!("store_ref({}, 0x10, p0); return;", new(0xC1)),
    );
    let text = listing(1, &[bounded]);
    let held = |base: Option<TypeKey>, of: u64| -> bool {
        let mut project = typed(None);
        if let Some(facts) = project.types.get_mut(&ty(0xA1)) {
            facts.base = base;
        }
        let param = Param {
            kind: object(of),
            cells: 1,
        };
        let signature = Signature {
            params: vec![param],
            returns: 0,
            result: Kind::Unknown,
        };
        project
            .signatures
            .insert(FunctionKey::new(1, 0x50), signature);
        let handed = Handed {
            project: &project,
            dispatch: None,
            unresolved: Mutex::new(BTreeSet::new()),
        };
        let mut found = Found::default();
        let listing = Listing::open(&text).expect("the listing opens");
        for f in listing.functions() {
            let f = cfg::lower(f.expect("the function reads")).expect("it lowers");
            handed.stores(&f, &mut found, "f");
        }
        found.wrong.is_empty()
    };
    let class = Some(TypeKey(0x8000_0000));
    assert!(held(None, 0xB1));
    assert!(!held(class, 0xB1));
    // A class above the field's type bounds one some objects under which are of it.
    assert!(held(Some(ty(0xB1)), 0xB1));
}

#[test]
#[ignore = "counts why each parameter cell the calls may type is typed or not, over the listings; run by name"]
fn counts_why_the_calls_type_a_parameter_or_not() {
    let what = "the census of parameters typed by their calls";
    // The compiled programs where they are named, else the listings.
    let named = std::env::var_os(PROGRAMS).is_some();
    let Some(paths) = (if named {
        programs(what)
    } else {
        listings(what)
    }) else {
        return;
    };
    let parts: Vec<Project> = index::parts(&paths)
        .into_iter()
        .filter_map(Result::ok)
        .collect();
    let mut project = index::merge(parts);
    project::signatures::by_calls(&mut project);
    for (what, n) in project::signatures::census(&project) {
        eprintln!("CENSUS: {what}: {n}");
    }
}
