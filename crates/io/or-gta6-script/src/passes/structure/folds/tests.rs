use super::super::tests::{p, returns, s, same_flow, when};
use super::*;
use crate::cfg;

const L: Label = Label::Block(7);
const M: Label = Label::Block(8);

fn goes(label: Label) -> Stmt {
    Stmt::Goto(label)
}

fn only(cond: crate::ir::Expr, then: Vec<Stmt>) -> Stmt {
    when(cond, then, Vec::new())
}

/// [`folded`] over `body`: the flow as it was.
fn folded_as(body: Vec<Stmt>) -> Vec<Stmt> {
    let before = cfg::lower_body(body.clone()).expect("the body lowers");
    let mut out = body;
    folded(&mut out);
    let after = cfg::lower_body(out.clone()).expect("the result lowers");
    if let Err(why) = same_flow(&before, &after) {
        panic!("the flow changed: {why}\n{out:#?}");
    }
    out
}

#[test]
fn an_arm_that_jumps_past_what_follows_takes_it_as_the_other_arm() {
    // `if (p0) { s0; goto L; } s1; L: s2; return;`
    let body = vec![
        only(p(0), vec![s(0), goes(L)]),
        s(1),
        Stmt::Label(L),
        s(2),
        returns(),
    ];
    assert_eq!(
        folded_as(body),
        [
            when(p(0), vec![s(0)], vec![s(1)]),
            Stmt::Label(L),
            s(2),
            returns(),
        ]
    );
}

#[test]
fn a_jump_at_the_end_of_an_arm_to_where_the_if_runs_on_goes() {
    // `if (p0) { if (p1) { s0; goto L; } s1; } L: s2;`: the inner arm runs on to `L` through the outer `if`'s end.
    let body = vec![
        only(p(0), vec![only(p(1), vec![s(0), goes(L)]), s(1)]),
        Stmt::Label(L),
        s(2),
        returns(),
    ];
    assert_eq!(
        folded_as(body),
        [
            only(p(0), vec![when(p(1), vec![s(0)], vec![s(1)])]),
            Stmt::Label(L),
            s(2),
            returns(),
        ]
    );
}

#[test]
fn what_runs_on_to_a_jump_to_the_label_is_taken_as_the_other_arm() {
    // `if (p5) goto M; if (p0) { s0; goto L; } s1; goto L; M: s3; L: s2;`
    let body = vec![
        only(p(5), vec![goes(M)]),
        only(p(0), vec![s(0), goes(L)]),
        s(1),
        goes(L),
        Stmt::Label(M),
        s(3),
        Stmt::Label(L),
        s(2),
        returns(),
    ];
    // Then `if (p5) goto M;` takes all up to `M` as its other arm, and that arm's `goto L` takes `s3`.
    let inner = when(p(0), vec![s(0)], vec![s(1)]);
    assert_eq!(
        folded_as(body),
        [
            // `M` is named by no `goto` any more: the tidy-up drops it.
            when(p(5), vec![Stmt::Label(M), s(3)], vec![inner]),
            Stmt::Label(L),
            s(2),
            returns(),
        ]
    );
}

#[test]
fn statements_a_goto_from_outside_enters_stay_where_they_are() {
    // `M` is named from after `L`: `s1; M:` may not move into the arm.
    let body = vec![
        only(p(0), vec![s(0), goes(L)]),
        s(1),
        Stmt::Label(M),
        s(3),
        Stmt::Label(L),
        s(2),
        only(p(5), vec![goes(M)]),
        returns(),
    ];
    let out = folded_as(body.clone());
    assert_eq!(out, body);
}

#[test]
fn an_arm_whose_every_way_out_jumps_to_the_label_takes_what_follows() {
    // `if (p0) { if (p1) { s0; goto L; } else { s1; goto L; } } s2; L: return;`
    let body = vec![
        only(
            p(0),
            vec![when(p(1), vec![s(0), goes(L)], vec![s(1), goes(L)])],
        ),
        s(2),
        Stmt::Label(L),
        returns(),
    ];
    assert_eq!(
        folded_as(body),
        [
            when(p(0), vec![when(p(1), vec![s(0)], vec![s(1)])], vec![s(2)]),
            Stmt::Label(L),
            returns(),
        ]
    );
}

#[test]
fn an_arm_that_also_runs_off_its_end_keeps_its_jump() {
    // `if (p0) { if (p1) { s0; goto L; } } s2; L:`: the outer arm also runs off its end into `s2`.
    let body = vec![
        only(p(0), vec![only(p(1), vec![s(0), goes(L)])]),
        s(2),
        Stmt::Label(L),
        returns(),
    ];
    assert_eq!(folded_as(body.clone()), body);
}

#[test]
fn a_run_of_labels_is_one_label() {
    let mut body = vec![
        only(p(0), vec![goes(L)]),
        only(p(1), vec![goes(M)]),
        s(0),
        Stmt::Label(L),
        Stmt::Label(Label::At(0x40)),
        Stmt::Label(M),
        returns(),
        only(p(2), vec![goes(Label::At(0x40))]),
    ];
    assert!(merged(&mut body));
    let at = Label::At(0x40);
    assert_eq!(
        body,
        [
            only(p(0), vec![goes(at)]),
            only(p(1), vec![goes(at)]),
            s(0),
            Stmt::Label(at),
            returns(),
            only(p(2), vec![goes(at)]),
        ]
    );
}

#[test]
fn a_jump_out_of_a_loop_or_a_switch_to_what_follows_it_is_a_break() {
    // `while (p0) { if (p1) goto L; s0; } L: s1;` and a switch whose body jumps past it.
    let body = vec![
        Stmt::While {
            cond: p(0),
            body: vec![only(p(1), vec![goes(L)]), s(0)],
        },
        Stmt::Label(L),
        Stmt::Switch {
            value: p(2),
            cases: vec![crate::tree::Case {
                labels: vec![Some(1)],
                body: vec![s(2), goes(M)],
            }],
        },
        Stmt::Label(M),
        s(1),
        returns(),
    ];
    let out = folded_as(body);
    assert_eq!(
        out[0],
        Stmt::While {
            cond: p(0),
            body: vec![only(p(1), vec![Stmt::Break]), s(0)],
        }
    );
    let Stmt::Switch { cases, .. } = &out[2] else {
        panic!("{out:#?}");
    };
    assert_eq!(cases[0].body, [s(2), Stmt::Break]);
}

#[test]
fn an_arm_that_ends_in_two_jumps_folds_on_the_one_its_test_takes() {
    // `if (p0) { if (p1) goto L; goto M; } s0; L: s1; return; M: s2; return;`
    let body = vec![
        only(p(0), vec![only(p(1), vec![goes(L)]), goes(M)]),
        s(0),
        Stmt::Label(L),
        s(1),
        returns(),
        Stmt::Label(M),
        s(2),
        returns(),
    ];
    let out = folded_as(body);
    let Stmt::If { then, els, .. } = &out[0] else {
        panic!("{out:#?}");
    };
    assert_eq!(then.len(), 1, "{out:#?}");
    assert_eq!(els, &[s(0)]);
    assert_eq!(out[1], Stmt::Label(L));
}
