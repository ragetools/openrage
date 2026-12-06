//! Every function written reads back as the function, and two runs write the same bytes.

use super::*;

/// Takes `f` through the passes `cx` asks, writes it in the readable form and reads that back; `None` where it does not lower.
// ⚠ The text read back is the readable form of no names list.
fn reread(f: tree::Function, cx: &Context<'_>) -> Option<Result<(), ReparseError>> {
    let done = function_in(f, cx, &mut Stats::default()).ok()?;
    let mut source = String::new();
    print::function(&mut source, &done, cx.names);
    Some(reparse::agrees(&done, &source))
}

/// Reads back of a function the passes `cx` asks are done with both what the readable form writes of it with each construct as what it holds, and what the source level writes of it as its own text.
// ⚠ Both texts are of no names list. The first sees of a construct the statements it holds, as
// the before/after check does; the second how the source level spells the construct, read with
// the project the printer had: what it decides of a boxed value is held as the printer decided it.
fn reread_done(
    done: tree::Function,
    cx: &Context<'_>,
) -> (Result<(), ReparseError>, Result<(), ReparseError>) {
    let mut own = String::new();
    print::function_in(&mut own, &done, cx);
    let sharp = reparse::agrees_source_named(&done, &own, cx.options, cx.project, cx.names);
    let tree::Function { head, body } = done;
    let lowered = tree::Function {
        head,
        body: tree::desugar(body),
    };
    // ⚠ The readable form of old is read back with no names list, so it is written with none.
    let mut source = String::new();
    print::function(&mut source, &lowered, &Names::default());
    (reparse::agrees(&lowered, &source), sharp)
}

/// Reads back the free functions of a listing's unit from the file the export writes of it: each one written as its tree is, with no lambda in place, which [`read_bound`] reads.
fn read_file(
    stem: &str,
    listing: &Listing<'_>,
    finished: Vec<tree::Function>,
    cx: &Context<'_>,
    found: &mut Found,
) {
    let (functions, steps) = passes::async_await::joined_steps(finished, cx);
    let mut unit = passes::classes::unit(listing.program, listing.imports.clone(), functions, cx);
    crate::machines_hidden(&mut unit, &steps, cx);
    let lambdas = crate::emit::in_place(&unit, cx);
    let hidden = print::Hidden::of(&unit, &lambdas, cx);
    let files = crate::emit::unit(&unit, cx, &Stats::default());
    let Some(file) = files.first() else {
        return;
    };
    let read: Vec<&tree::Function> = (unit.functions.iter())
        .filter(|method| method.role != class::Role::Lambda && !method.is_async)
        .filter(|method| !hidden.rewrites(method.function.head.at))
        .map(|method| &method.function)
        .filter(|f| print::bound_in_place(f, &lambdas, cx).is_empty())
        .collect();
    let results = reparse::agrees_file(&file.text, cx.names, &read, cx.options, cx.project);
    let results = match results {
        Ok(results) => results,
        Err(why) => return found.wrong("files that do not read", stem, &why.to_string()),
    };
    for (f, result) in read.iter().zip(results) {
        let at = format!("{stem}: {}", f.head.name);
        match result {
            Ok(()) => found.count("functions of a file that read back", 1),
            Err(ReparseError::TooLarge { .. }) => {
                found.count("functions of a file too large to read back", 1);
            }
            Err(ReparseError::Unread { .. }) => {
                found.count("functions of a file with a form not read back yet", 1);
            }
            Err(why) => found.wrong("functions of a file read as another", &at, &why.to_string()),
        }
    }
}

/// Reads back each function of a listing's unit that binds a lambda in place as the export writes it: with the body of each written where it binds it, read as the lambda's parameters and body against the body's own tree.
// ⚠ Not as the export writes a function that makes the object of a closure class it writes
// nowhere: there its object is read away first, which the check does not see. Nor an `async`
// method, whose head and returns the export writes as the method's.
fn read_bound(
    stem: &str,
    listing: &Listing<'_>,
    finished: Vec<tree::Function>,
    cx: &Context<'_>,
    found: &mut Found,
) {
    let (functions, steps) = passes::async_await::joined_steps(finished, cx);
    let mut unit = passes::classes::unit(listing.program, listing.imports.clone(), functions, cx);
    crate::machines_hidden(&mut unit, &steps, cx);
    let lambdas = crate::emit::in_place(&unit, cx);
    if lambdas.is_empty() {
        return;
    }
    let mut methods: Vec<&class::Method> = unit.functions.iter().collect();
    let mut open: Vec<&class::Class> = unit.classes.iter().collect();
    while let Some(class) = open.pop() {
        methods.extend(&class.methods);
        open.extend(&class.nested);
    }
    for method in methods {
        let f = &method.function;
        if method.is_async || f.head.incomplete.is_some() {
            continue;
        }
        let sited = print::bound_in_place(f, &lambdas, cx);
        if sited.is_empty() {
            continue;
        }
        found.count("functions that bind a lambda in place", 1);
        found.count("lambdas written in place", sited.len() as u64);
        let at = format!("{stem}: {}", f.head.name);
        let read = caught(|| {
            let mut text = String::new();
            print::method_in(&mut text, method, None, 0, cx, &lambdas);
            let names = cx.names;
            reparse::agrees_source_binding(
                f, &text, cx.options, cx.project, &lambdas, &sited, names,
            )
        });
        found.read_back(&at, read.map(Some));
    }
}

#[test]
fn every_function_written_reads_back_as_the_function() {
    let what = "the readable source of a folder of lifted listings, read back";
    let Some(paths) = listings(what) else {
        return;
    };
    // The names lists too: what a text writes only under a list (an enum's member, a hash's text) is read back.
    let mut names = listed_names();
    names.natives = natives_named().natives;
    let none = Names::default();
    let whole = whole_project();
    let found = each(&paths, |path| {
        let (mut first, mut every) = (Found::default(), Found::default());
        let (mut third, mut fourth) = (Found::default(), Found::default());
        let text = std::fs::read_to_string(path).expect("the listing is text");
        let stem = stem(path);
        let Ok(listing) = Listing::open(&text) else {
            first.wrong("listings refused", &stem, "does not open");
            return (first, every, third, fourth);
        };
        // What the passes of the source level know of the program: the project named, else its own part of one.
        let own = match &whole {
            Some(_) => None,
            None => {
                let part = index::of_listing(&text).map(|part| index::merge(vec![part]));
                if part.is_err() {
                    every.count("listings with no project", 1);
                }
                Some(part.unwrap_or_default())
            }
        };
        let project = whole.as_ref().or(own.as_ref()).unwrap_or(Project::empty());
        let four = Context::baseline(&none);
        let all = Context::new(&names, project, Options::default());
        let exact = Options::default().profiled(crate::Profile::Exact);
        let exact = Context::new(&names, project, exact);
        // The functions the passes are done with, which the export writes as a unit.
        let mut finished = Vec::new();
        // A function at a time: what one came to is counts, and the words of the first differences.
        for (n, f) in listing.functions().enumerate() {
            let Ok(f) = f else {
                first.wrong("listings refused", &stem, "a function does not read");
                break;
            };
            let at = format!("{stem}: {}", f.head.name);
            // ⚠ One function in [`EXACT_EVERY`] is also written and read back under `--profile exact`.
            if n % EXACT_EVERY == 0 {
                let f = f.clone();
                let read = caught(|| function_in(f, &exact, &mut Stats::default()).ok());
                let read = read.map(|done| done.map(|done| reread_done(done, &exact).1));
                third.read_back(&format!("{at} (exact)"), read);
            }
            let again = f.clone();
            first.read_back(&at, caught(|| reread(f, &four)));
            let done = caught(|| function_in(again, &all, &mut Stats::default()).ok());
            let read = match done {
                Some(Some(done)) => {
                    finished.push(done.clone());
                    caught(|| Some(reread_done(done, &all)))
                }
                Some(None) => Some(None),
                None => None,
            };
            let (lowered, sharp) = match read {
                Some(Some((lowered, sharp))) => (Some(Some(lowered)), Some(Some(sharp))),
                Some(None) => (Some(None), Some(None)),
                None => (None, None),
            };
            every.read_back(&at, lowered);
            third.read_back(&at, sharp);
            first.keep(SHOWN);
            every.keep(SHOWN);
            third.keep(SHOWN);
        }
        let imports = listing.imports.clone();
        written::read_back(
            &stem,
            listing.program,
            imports,
            &finished,
            (&all, all.names),
            &mut third,
        );
        let bound = caught(|| {
            let mut found = Found::default();
            read_file(&stem, &listing, finished.clone(), &all, &mut found);
            read_bound(&stem, &listing, finished, &all, &mut found);
            members::read_named(&stem, &listing, project, &mut found);
            found
        });
        match bound {
            Some(found) => fourth = found,
            None => fourth.wrong(
                "panics",
                &stem,
                "the unit, the printer or the reader panicked",
            ),
        }
        fourth.keep(SHOWN);
        (first, every, third, fourth)
    });
    let (mut firsts, mut everys) = (Vec::new(), Vec::new());
    let (mut owns, mut bounds) = (Vec::new(), Vec::new());
    for (first, every, own, bound) in found {
        firsts.push(first);
        everys.push(every);
        owns.push(own);
        bounds.push(bound);
    }
    let (mut first, mut every) = (Found::all(firsts), Found::all(everys));
    let (mut own, mut bound) = (Found::all(owns), Found::all(bounds));
    first.keep(SHOWN);
    every.keep(SHOWN);
    own.keep(SHOWN);
    bound.keep(SHOWN);
    first.report("REREAD, the four first passes");
    every.report("REREAD, every pass, each construct as what it holds");
    // ⚠ A form the reader does not hold yet is counted by its name under "parts at", and compared
    // no further than it: the count says how much of the text is held, and is no failure.
    own.report("REREAD, every pass, the source level's own text");
    bound.report("REREAD, every pass, a function with the lambdas it binds written in place, and the program's file");
    let none = |found: &Found| found.wrong.is_empty();
    assert!(none(&first) && none(&every) && none(&own) && none(&bound));
}

#[test]
fn two_runs_write_the_same_bytes() {
    let what = "a folder of lifted listings decompiled twice";
    let Some(paths) = listings(what) else {
        return;
    };
    let names = Names::default();
    let found = each(&paths, |path| {
        let mut found = Found::default();
        let text = std::fs::read_to_string(path).expect("the listing is text");
        let written = || decompile(&text, &names).map(|done| done.text).ok();
        match (written(), written()) {
            (Some(one), Some(other)) if one == other => found.count("listings written the same", 1),
            (Some(_), Some(_)) => found.wrong("listings written otherwise", &stem(path), ""),
            _ => found.wrong("listings refused", &stem(path), "does not decompile"),
        }
        found
    });
    let found = Found::all(found);
    found.report("SAME BYTES");
    assert!(found.wrong.is_empty());
}
