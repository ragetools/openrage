use super::super::tests::{forever, p, returns, s, same_flow, when};
use super::*;
use crate::cfg;

const L: Label = Label::Block(7);

fn goes(label: Label) -> Stmt {
    Stmt::Goto(label)
}

fn only(cond: crate::ir::Expr, then: Vec<Stmt>) -> Stmt {
    when(cond, then, Vec::new())
}

fn case(label: i64, body: Vec<Stmt>) -> Case {
    Case {
        labels: vec![Some(label)],
        body,
    }
}

/// Whether every `goto` of `body` names a label of its block or of one around it.
fn in_scope(body: &[Stmt]) -> bool {
    let (mut labels, mut gotos) = (Vec::new(), Vec::new());
    walk(
        body,
        &mut Vec::new(),
        &mut vec![(Vec::new(), 0)],
        &mut |found, goto| match goto {
            true => gotos.push(found),
            false => labels.push(found),
        },
    );
    gotos.iter().all(|goto| {
        labels
            .iter()
            .any(|label| label.label == goto.label && goto.blocks.starts_with(&label.blocks))
    })
}

/// [`scoped`] over `body`: every `goto` in scope after it, and the flow as it was.
fn scoped_as(body: Vec<Stmt>) -> (usize, Vec<Stmt>) {
    let before = cfg::lower_body(body.clone()).expect("the body lowers");
    let mut out = body;
    let made = scoped(&mut out);
    let after = cfg::lower_body(out.clone()).expect("the result lowers");
    if let Err(why) = same_flow(&before, &after) {
        panic!("the flow changed: {why}\n{out:#?}");
    }
    assert!(in_scope(&out), "{out:#?}");
    (made, out)
}

#[test]
fn a_jump_into_an_arm_of_an_if_takes_the_if_apart() {
    // `if (p0) goto L; if (p1) { s1; } else { L: s2; } s3;`
    let body = vec![
        only(p(0), vec![goes(L)]),
        when(p(1), vec![s(1)], vec![Stmt::Label(L), s(2)]),
        s(3),
    ];
    assert!(!in_scope(&body));
    let (made, out) = scoped_as(body);
    assert_eq!(made, 1);
    assert!(out.contains(&Stmt::Label(L)), "{out:#?}");
}

#[test]
fn a_jump_from_one_arm_into_a_construct_of_the_other_takes_apart_the_if_holding_both() {
    // `if (p0) { goto L; } else { while (p1) { L: s1; } }`
    let body = vec![
        when(
            p(0),
            vec![goes(L)],
            vec![Stmt::While {
                cond: p(1),
                body: vec![Stmt::Label(L), s(1)],
            }],
        ),
        returns(),
    ];
    let (made, _) = scoped_as(body);
    assert_eq!(made, 2);
}

#[test]
fn a_jump_into_a_later_switch_or_loop_takes_it_apart_and_its_breaks_go_to_its_end() {
    // A `case` of one `switch` jumps into a `case` of the next.
    let first = Stmt::Switch {
        value: p(0),
        cases: vec![case(1, vec![s(1), returns()]), case(2, vec![goes(L)])],
    };
    let second = Stmt::Switch {
        value: p(1),
        cases: vec![
            case(5, vec![Stmt::Label(L), s(5), Stmt::Break]),
            case(6, vec![s(6)]),
        ],
    };
    let (made, _) = scoped_as(vec![first, second, s(9), returns()]);
    assert_eq!(made, 1);
    // A loop that breaks and continues, entered past its test.
    let looped = Stmt::While {
        cond: p(2),
        body: vec![
            only(p(3), vec![Stmt::Continue]),
            Stmt::Label(L),
            s(1),
            only(p(4), vec![Stmt::Break]),
            Stmt::Switch {
                value: p(5),
                cases: vec![case(1, vec![s(2), Stmt::Break])],
            },
        ],
    };
    let (made, out) = scoped_as(vec![only(p(0), vec![goes(L)]), looped, returns()]);
    assert_eq!(made, 1);
    assert!(!out.contains(&Stmt::Continue), "{out:#?}");
    // The forms of `do` and `for`.
    let done = Stmt::DoWhile {
        body: vec![only(p(3), vec![Stmt::Continue]), Stmt::Label(L), s(1)],
        cond: p(2),
    };
    scoped_as(vec![only(p(0), vec![goes(L)]), done, returns()]);
    let counted = Stmt::For {
        init: Some(Box::new(crate::ir::Stmt::Eval(p(6)))),
        cond: None,
        step: Some(Box::new(crate::ir::Stmt::Eval(p(7)))),
        body: vec![
            only(p(3), vec![Stmt::Continue]),
            Stmt::Label(L),
            s(1),
            only(p(4), vec![Stmt::Break]),
        ],
    };
    scoped_as(vec![only(p(0), vec![goes(L)]), counted, returns()]);
}

#[test]
fn a_jump_within_its_block_or_out_of_one_or_between_bodies_of_one_switch_stays() {
    let body = vec![
        Stmt::Switch {
            value: p(0),
            cases: vec![
                case(1, vec![goes(L)]),
                case(2, vec![Stmt::Label(L), s(2), returns()]),
            ],
        },
        Stmt::While {
            cond: forever(),
            body: vec![only(p(1), vec![goes(Label::Block(8))]), s(3)],
        },
        Stmt::Label(Label::Block(8)),
        returns(),
    ];
    assert!(in_scope(&body));
    let mut out = body.clone();
    assert_eq!(scoped(&mut out), 0);
    assert_eq!(out, body);
}
