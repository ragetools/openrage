//! Every function of every listing run before and after the passes, and where two runs part, why.

use super::*;

/// Takes from every call of `f` the names a listing's declarations give it, gives a native its handler's address for a hash and a type of the runtime its number for a name: a compiled program states the address and the number alone.
pub(super) fn by_address(f: &mut cfg::Function) {
    // A type of the runtime has its number with the top bit set; a listing names some of them.
    let numbered = |ty: &mut VmType| {
        if ty.id & 0x8000_0000 != 0 {
            ty.name = format!("type_{:08X}", ty.id);
        }
    };
    let mut known = |e: &mut Expr| {
        // What a listing cannot say: a type's token is to it the float of the token's bits, and a
        // conversion of inferred meaning is nothing at all.
        let said = match &mut *e {
            Expr::Call {
                callee: Callee::Intrinsic { name, ty, .. },
                args,
                ..
            } => match (name.as_str(), ty, args.as_mut_slice()) {
                (decode::TYPE_TOKEN, Some(ty), []) => {
                    let bits = ty.id as i32 as i64 as u64;
                    Some(Expr::Const(Const {
                        bits,
                        kind: Kind::F32,
                    }))
                }
                ("i64_to_i32", _, [x]) => {
                    let x = std::mem::replace(x, Expr::GuidEmpty);
                    Some(Expr::cast(Scalar::I32, x))
                }
                ("u64_to_u32", _, [x]) => {
                    let x = std::mem::replace(x, Expr::GuidEmpty);
                    Some(Expr::cast(Scalar::U32, x))
                }
                _ => None,
            },
            _ => None,
        };
        if let Some(said) = said {
            *e = said;
        }
        let callee = match e {
            Expr::Call { callee, .. } => callee,
            Expr::NewObject(ty) | Expr::VirtualFunctionRef { ty, .. } => return numbered(ty),
            // One instruction pushes 32 bits widened by their sign; a listing writes them as a
            // float where it takes them for one, which leaves the upper half of the cell zero.
            Expr::Const(c) if c.kind == Kind::F32 => {
                c.bits = c.bits as u32 as i32 as i64 as u64;
                return;
            }
            Expr::NewArray { ty, wrapper, .. } => {
                wrapper.clear();
                return numbered(ty);
            }
            _ => return,
        };
        match callee {
            Callee::Native {
                namespace,
                name,
                hash,
                rva,
            } => {
                (*namespace, *hash) = (None, u64::from(*rva));
                name.clear();
            }
            Callee::Local { name, .. } => name.clear(),
            Callee::Import { module, name, .. } => {
                module.clear();
                name.clear();
            }
            Callee::Builtin { path, .. } => path.clear(),
            Callee::Virtual {
                class, method, ty, ..
            } => {
                class.clear();
                method.clear();
                // A slot of a type of the runtime is called by the type's own name in a listing and by its number in a program: neither says which the other means.
                let hashed = ty.len() == 21 && ty.starts_with("type_");
                if !hashed {
                    *ty = "a type of the runtime".to_owned();
                }
            }
            Callee::Intrinsic { wrapper, ty, name } => {
                *wrapper = None;
                // A listing names the two stores of a whole cell into an array each by the other's name: the element types of the arrays say which is which.
                if name == "array_set_ref" {
                    *name = "array_set_u64".to_owned();
                }
                // A listing prints one cast, whatever the mode of the instruction.
                let cast = format!("{}<", decode::CAST);
                if let Some(ty) = name.strip_prefix(&cast) {
                    *name = format!("try_cast<{ty}");
                }
                // The modes past the two a listing can tell apart are printed as the same cast.
                let moded = name
                    .strip_prefix("cast_mode_")
                    .and_then(|rest| rest.split_once('<'));
                let moded = moded.filter(|(mode, _)| mode.bytes().all(|b| b.is_ascii_digit()));
                if let Some(ty) = moded.map(|(_, ty)| ty.to_owned()) {
                    *name = format!("try_cast<{ty}");
                }
                if let Some(ty) = ty {
                    numbered(ty);
                }
            }
        }
    };
    for block in &mut f.cfg.blocks {
        for stmt in &mut block.stmts {
            stmt.each_expr_mut(&mut |top| top.walk_mut(&mut known));
        }
        if let Some(e) = block.term.expr_mut() {
            e.walk_mut(&mut known);
        }
    }
}

/// Why a function was not lifted, its offsets left out, with the kinds of call in it whose cells no table states.
pub(super) fn refused(
    program: &Program,
    project: &Project,
    row: &FunctionRow,
    why: &LiftError,
) -> String {
    let insns = decode::function_in(program, project, row).unwrap_or_default();
    let mut kinds = BTreeSet::new();
    for op in insns.iter().flat_map(|insn| &insn.ops) {
        if let Op::Unsized { callee, .. } = op {
            kinds.insert(match callee {
                Callee::Virtual { .. } => "a slot",
                Callee::Intrinsic { .. } => "an array element",
                Callee::Builtin { .. } => "a builtin",
                _ => "a function",
            });
        }
    }
    let what = match why {
        LiftError::Stack { what, .. } => what.as_str(),
        LiftError::Disasm(_) => "an instruction does not decode",
    };
    format!("not lifted: {what}; calls of unstated cells: {kinds:?}")
}

/// Where the debug forms of two things first part, as the names of the variants and fields round that place.
// ⚠ Only words a `{`, `(` or `:` follows are kept, which are the code's own: no name and no value of the corpus.
fn parting(a: &impl std::fmt::Debug, b: &impl std::fmt::Debug) -> String {
    let (a, b) = (format!("{a:?}"), format!("{b:?}"));
    let same = a.bytes().zip(b.bytes()).take_while(|(x, y)| x == y).count();
    // The debug form of a string keeps its letters, which may be of several bytes.
    let whole = |n: &usize| a.is_char_boundary(*n) && b.is_char_boundary(*n);
    let same = (0..=same).rev().find(whole).unwrap_or(0);
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    // The words before the place, each with what follows it.
    let mut context: Vec<&str> = Vec::new();
    let mut rest = &a[..same.min(a.len())];
    while let Some(start) = rest.find(word) {
        let tail = &rest[start..];
        let len = tail.find(|c| !word(c)).unwrap_or(tail.len());
        let after = tail[len..].trim_start();
        if after.starts_with(['{', '(', ':']) && !tail.starts_with(|c: char| c.is_ascii_digit()) {
            context.push(&tail[..len]);
        }
        rest = &tail[len..];
    }
    let last: Vec<&str> = context.iter().rev().take(3).rev().copied().collect();
    // The variant each side has at the place, where a variant is what differs.
    let variant = |text: &str| -> String {
        let from = text[..same.min(text.len())]
            .rfind(|c| !word(c))
            .map_or(0, |n| n + 1);
        let tail = &text[from..];
        let name = &tail[..tail.find(|c| !word(c)).unwrap_or(tail.len())];
        match name.starts_with(|c: char| c.is_ascii_uppercase()) {
            true => name.to_owned(),
            false => "a value".to_owned(),
        }
    };
    format!("{} | {} / {}", last.join(" > "), variant(&a), variant(&b))
}

/// The comparison that holds exactly where `op` does not.
fn opposite(op: BinOp) -> BinOp {
    match op {
        BinOp::Eq => BinOp::Ne,
        BinOp::Ne => BinOp::Eq,
        BinOp::Lt => BinOp::Ge,
        BinOp::Ge => BinOp::Lt,
        BinOp::Le => BinOp::Gt,
        _ => BinOp::Le,
    }
}

/// The sense of a test: the comparison it comes down to, where it is one, else whether it holds where what it tests is zero.
fn sense(cond: &Expr) -> (Option<BinOp>, bool) {
    let truth = |e: &Expr| {
        let mut e = e;
        while let Expr::Cast { e: inner, .. } = e {
            e = &**inner;
        }
        match e {
            Expr::Truth(_) | Expr::Unary { op: UnOp::Not, .. } => true,
            Expr::Binary { op, .. } => op.is_logical(),
            _ => false,
        }
    };
    let (mut e, mut not) = (cond, false);
    loop {
        match e {
            Expr::Truth(inner) | Expr::Cast { e: inner, .. } => e = &**inner,
            Expr::Unary {
                op: UnOp::Not,
                e: inner,
            } => {
                not = !not;
                e = &**inner;
            }
            // A truth held against zero is the truth, or its opposite.
            Expr::Binary {
                op: op @ (BinOp::Eq | BinOp::Ne),
                l,
                r,
                ..
            } if matches!(&**r, Expr::Const(c) if c.bits == 0) && truth(l) => {
                not ^= *op == BinOp::Eq;
                e = &**l;
            }
            Expr::Binary { op, .. } if op.is_comparison() => {
                let op = if not { opposite(*op) } else { *op };
                return (Some(op), false);
            }
            _ => return (None, not),
        }
    }
}

/// The sense of the test a block ends in, and the offsets of the two blocks it goes to.
type End = ((Option<BinOp>, bool), u32, u32);

/// The blocks, by their offsets, at whose end the two forms of one flat function test the same thing the other way round, and the branches held against each other.
// ⚠ Needs no run: a branch no seed reaches is read here too. Turned is the same two targets
// under opposite tests, or one test with its targets exchanged.
pub(super) fn turned(lifted: &cfg::Function, read: &cfg::Function) -> (Vec<u32>, u64) {
    let ends = |f: &cfg::Function| {
        let offset = |block: usize| f.cfg.blocks.get(block).and_then(|b| b.at);
        let mut ends: BTreeMap<u32, End> = BTreeMap::new();
        for block in &f.cfg.blocks {
            let (Some(at), Terminator::Branch { cond, then, els }) = (block.at, &block.term) else {
                continue;
            };
            if let (Some(then), Some(els)) = (offset(*then), offset(*els)) {
                ends.insert(at, (sense(cond), then, els));
            }
        }
        ends
    };
    let (ours, theirs) = (ends(lifted), ends(read));
    let (mut found, mut held) = (Vec::new(), 0);
    for (at, (test, then, els)) in &ours {
        let Some((other, their_then, their_els)) = theirs.get(at) else {
            continue;
        };
        held += 1;
        let same_way = (then, els) == (their_then, their_els);
        let other_way = (then, els) == (their_els, their_then) && then != els;
        let against = match (test, other) {
            ((Some(a), _), (Some(b), _)) => *b == opposite(*a),
            ((None, not), (None, their_not)) => not != their_not,
            _ => false,
        };
        if (test == other && other_way) || (against && same_way) {
            found.push(*at);
        }
    }
    (found, held)
}

/// Where two forms of one function first part.
pub(super) fn cause(lifted: &cfg::Function, read: &cfg::Function) -> String {
    // The types the instructions name are what no listing states.
    let mut head = lifted.head.clone();
    head.value_types.clear();
    if head != read.head {
        return format!("head: {}", parting(&head, &read.head));
    }
    if lifted.cfg.blocks.len() != read.cfg.blocks.len() {
        return "the count of blocks".to_owned();
    }
    for (a, b) in lifted.cfg.blocks.iter().zip(&read.cfg.blocks) {
        if let Some((s, t)) = a.stmts.iter().zip(&b.stmts).find(|(s, t)| s != t) {
            return format!("statement: {}", parting(s, t));
        }
        if a.stmts.len() != b.stmts.len() {
            return "the count of statements of a block".to_owned();
        }
        if a.term != b.term {
            return format!("end of a block: {}", parting(&a.term, &b.term));
        }
        if a.at != b.at {
            return "the offset of a block".to_owned();
        }
    }
    "nothing".to_owned()
}

/// Holds the two functions an `async` method gives back to the kick-off and the step function it was made of, each as the passes left it.
fn given_back(
    join: &passes::async_await::Join,
    finished: &[tree::Function],
    project: &Project,
) -> Result<(), String> {
    let (kick, step) = join
        .parts()
        .ok_or("the method does not go back into two functions")?;
    for (part, was) in [(kick, &finished[join.kick]), (step, &finished[join.step])] {
        let name = part.head.name.clone();
        let part =
            cfg::lower(part).map_err(|e| format!("{name} given back does not lower: {e}"))?;
        let was = cfg::lower(was.clone()).map_err(|e| format!("{name} does not lower: {e}"))?;
        agree(&part, &was, Limits::CORPUS, project).map_err(|why| format!("{name}: {why}"))?;
    }
    Ok(())
}

#[test]
fn every_function_of_every_listing_does_what_it_did() {
    let what = "the before/after check over a folder of lifted listings";
    let Some(paths) = listings(what) else {
        return;
    };
    let names = listed_names();
    let whole = whole_project();
    let found = each(&paths, |path| {
        let (mut first, mut every) = (Found::default(), Found::default());
        let text = std::fs::read_to_string(path).expect("the listing is text");
        let stem = stem(path);
        let listing = match Listing::open(&text) {
            Ok(listing) => listing,
            Err(why) => {
                first.wrong("listings refused", &stem, &format!("line {}", why.line()));
                return (first, every);
            }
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
        let all = Context::new(&names, project, Options::default());
        let mut finished = Vec::new();
        for f in listing.functions() {
            let f = match f {
                Ok(f) => f,
                Err(why) => {
                    first.wrong("listings refused", &stem, &format!("line {}", why.line()));
                    break;
                }
            };
            let at = format!("{stem}: {}", f.head.name);
            let again = f.clone();
            if let Some(Ok(done)) = caught(|| function_in(f.clone(), &all, &mut Stats::default())) {
                finished.push(done);
            }
            let four = Context::baseline(&names);
            first.checked(&at, caught(|| check_in(f, &four, Limits::CORPUS)));
            every.checked(&at, caught(|| check_in(again, &all, Limits::CORPUS)));
        }
        for join in passes::async_await::joins(&finished, &all) {
            let at = format!("{stem}: {}", join.whole.head.name);
            every.count("async methods joined", 1);
            match caught(|| given_back(&join, &finished, project)) {
                Some(Ok(())) => every.count("async methods given back as their two functions", 1),
                Some(Err(why)) => every.wrong("join", &at, &why),
                None => every.wrong("panics", &at, "the join's way back or the oracle panicked"),
            }
        }
        let imports = listing.imports.clone();
        written::given_back(&stem, listing.program, imports, &finished, &all, &mut every);
        (first, every)
    });
    let (first, every): (Vec<Found>, Vec<Found>) = found.into_iter().unzip();
    let (first, every) = (Found::all(first), Found::all(every));
    eprintln!("ORACLE: {} listing(s)", paths.len());
    first.report("ORACLE, the four first passes");
    every.report("ORACLE, every pass");
    assert!(first.wrong.is_empty() && every.wrong.is_empty());
}
