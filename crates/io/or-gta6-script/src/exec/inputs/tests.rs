use super::super::tests::function;
use super::super::{agree, Agreed};
use super::*;

/// The limits of a test written by hand, with turns tried.
const TURNING: Limits = Limits {
    turns: 16,
    ..Limits::DEFAULT
};

/// A test of each parameter against a constant no seed makes up, the second inside the first.
const NESTED: &str = "if (((as_i32(p0) == as_i32(77)))) { if (((as_i32(p1) == as_i32(1234)))) { Native.DEMO.USE(1); } else { Native.DEMO.USE(2); } } else { Native.DEMO.USE(3); } return 0;";

fn side(cell: u64, from: Option<Origin>, constant: bool) -> Side {
    Side {
        cell,
        from,
        constant,
    }
}

#[test]
fn a_comparison_is_turned_by_a_cell_for_the_side_that_is_a_draw() {
    let int = Kind::I32;
    // Unequal to a constant: the constant makes it equal.
    let turned = turning(
        BinOp::Eq,
        &int,
        side(3, Some((7, 0)), false),
        side(5, None, true),
    );
    assert_eq!(turned, [(7, 5, Turned::Constant)]);
    // The draw with three added is the value: the cell chosen is three under the constant.
    let turned = turning(
        BinOp::Eq,
        &int,
        side(3, Some((7, 3)), false),
        side(5, None, true),
    );
    assert_eq!(turned, [(7, 2, Turned::Constant)]);
    // Set, and tested against zero: zero clears it.
    let turned = turning(
        BinOp::Ne,
        &int,
        side(6, Some((7, 0)), false),
        side(0, None, true),
    );
    assert_eq!(turned, [(7, 0, Turned::Zero)]);
    // Not under a bound that is a value: one under it is.
    let turned = turning(
        BinOp::Lt,
        &int,
        side(9, Some((7, 0)), false),
        side(4, None, false),
    );
    assert_eq!(turned, [(7, 3, Turned::Bound)]);
    // The bound is the draw: one past the other side.
    let turned = turning(
        BinOp::Lt,
        &int,
        side(9, None, false),
        side(4, Some((8, 0)), false),
    );
    assert_eq!(turned, [(8, 10, Turned::Bound)]);
    // Two draws: a cell for each.
    let both = turning(
        BinOp::Ne,
        &int,
        side(1, Some((7, 0)), false),
        side(1, Some((8, 0)), false),
    );
    assert_eq!(both, [(7, 2, Turned::Values), (8, 2, Turned::Values)]);
    // A float is stepped as a float.
    let (one, two, three) = (1.0f32.to_bits(), 2.5f32.to_bits(), 3.5f32.to_bits());
    let float = turning(
        BinOp::Gt,
        &Kind::F32,
        side(one.into(), Some((7, 0)), false),
        side(two.into(), None, true),
    );
    assert_eq!(float, [(7, u64::from(three), Turned::Bound)]);
    // No draw, or an operator the oracle does not work at the kind: nothing to choose.
    assert!(turning(BinOp::Eq, &int, side(3, None, false), side(5, None, true)).is_empty());
    let unknown = turning(
        BinOp::Lt,
        &Kind::Unknown,
        side(3, Some((7, 0)), false),
        side(5, None, true),
    );
    assert!(unknown.is_empty());
}

#[test]
fn a_difference_past_a_test_no_seed_turns_is_found_by_a_chosen_input() {
    let was = function(NESTED);
    let is = function(&NESTED.replace("USE(1)", "USE(9)"));
    let none = Project::empty();
    // The seeds enter neither form's first arm: the two agree as far as they went.
    let unseen = Agreed {
        skipped: false,
        whole: false,
    };
    assert_eq!(agree(&was, &is, Limits::DEFAULT, none), Ok(unseen));
    let found = agree(&was, &is, TURNING, none).expect_err("the arm differs");
    assert!(found.starts_with("seed "), "{found}");
    assert!(found.contains(" chosen cell(s): event "), "{found}");
    // What reads a difference cuts it at the first `, ` and then at `: `.
    let how = found
        .split_once(", ")
        .and_then(|(_, rest)| rest.split_once(": "));
    assert_eq!(how.map(|(how, _)| how), Some("an argument"));
    let whole = Agreed {
        skipped: false,
        whole: true,
    };
    assert_eq!(agree(&was, &was.clone(), TURNING, none), Ok(whole));
}
