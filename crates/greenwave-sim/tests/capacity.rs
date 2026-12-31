//! What a junction carries, held against the Highway Capacity Manual: an endless queue at a test junction gets
//! through as many gaps as the book says, no matter how the districts fare by it. `--example carries` prints
//! the whole curves.
use greenwave_sim::book::{SATURATION, gap, left_at_green};
use greenwave_sim::network::Way;
use greenwave_sim::yard::{Rule, Yard};

/// How far the game may be off the book, as a part of it, and in cars an hour where the book has few.
const PART: f64 = 0.1;
const FEW: f64 = 40.0;
const DAYS: u64 = 2;

fn holds(what: &str, game: f64, book: f64, part: f64) {
    println!("{what}: {game:.0}, by the book {book:.0}");
    let off = (game - book).abs();
    assert!(
        off <= FEW.max(part * book),
        "{what}: {game:.0} cars an hour, and {book:.0} by the book"
    );
}

/// Out of a side road one way, with more and more traffic on the main road.
fn side(way: Way, lanes: usize) {
    for flow in [200.0, 600.0, 1_000.0, 1_400.0] {
        let yard = Yard::side(way, lanes, flow);
        let book = gap(false, way, lanes).carries(yard.against());
        let what = format!("{way:?}, {lanes} lanes, {flow} cars an hour");
        holds(&what, yard.carries(DAYS), book, PART);
    }
}

#[test]
fn a_side_road_carries_what_the_book_says_to_the_right() {
    side(Way::Right, 1);
    side(Way::Right, 2);
}

#[test]
fn a_side_road_carries_what_the_book_says_straight_on() {
    side(Way::Through, 1);
    side(Way::Through, 2);
}

#[test]
fn a_side_road_carries_what_the_book_says_to_the_left() {
    side(Way::Left, 1);
    side(Way::Left, 2);
}

/// Cars turn slower here than in the book, so fewer get round however many gaps there are.
const TURNS: f64 = 0.35;

#[test]
fn whoever_turns_left_from_the_main_road_finds_most_of_the_gaps() {
    for (lanes, flow) in [
        (1, 200.0),
        (1, 600.0),
        (1, 1_000.0),
        (2, 200.0),
        (2, 1_000.0),
    ] {
        let book = gap(true, Way::Left, lanes).carries(flow);
        let what = format!("left, {lanes} lanes, against {flow} cars an hour");
        holds(&what, Yard::left(lanes, flow).carries(DAYS), book, TURNS);
    }
}

#[test]
fn a_green_lets_as_many_through_as_the_book_says() {
    let yard = Yard {
        rule: Rule::Green(40, 30),
        is_main: true,
        ..Yard::side(Way::Through, 1, 0.0)
    };
    let [each_hour, lost] = yard.watch(1).saturation().expect("a queue");
    holds("an hour of green", each_hour, SATURATION, 0.05);
    assert!((0.0..3.0).contains(&lost), "the first lose {lost} s");
}

/// Those who go straight on have green as well, and go first.
#[test]
fn at_a_signal_whoever_turns_left_does_not_stop_those_who_come_towards_him() {
    for (lanes, flow) in [(1, 200.0), (1, 600.0), (2, 600.0)] {
        let yard = Yard {
            rule: Rule::Green(40, 30),
            ..Yard::left(lanes, flow)
        };
        let tally = yard.watch(1);
        let what = format!("left at a signal, {lanes} lanes, against {flow} cars an hour");
        holds(
            &what,
            tally.out,
            left_at_green(flow, lanes, 40.0, 80.0),
            TURNS,
        );
        assert!(
            tally.first > 0.85 * flow,
            "{what}: only {:.0} of those get over",
            tally.first
        );
    }
}
