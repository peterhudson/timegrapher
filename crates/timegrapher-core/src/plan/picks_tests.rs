use super::*;

/// Ticks in any order give the fixed order, each once; the last one stays
/// (#3705).
#[test]
fn ticks_in_any_order_give_the_fixed_order_and_one_stays() {
    let mut ps = vec![Position::H10h30];
    for p in [Position::CB, Position::H3, Position::CH, Position::H9] {
        ps = ticked(&ps, p, true);
    }
    use Position::{H10h30, CB, CH, H3, H9};
    assert_eq!(ps, [CH, CB, H9, H3, H10h30]);
    assert_eq!(ticked(&ps, H3, false), [CH, CB, H9, H10h30]);
    assert_eq!(ticked(&[H3], H3, false), [H3]);
    // A list in an order of its own is put in the fixed one by any change.
    assert_eq!(ticked(&[H3, CH, H3], CB, true), [CH, CB, H3]);
}

#[test]
fn each_set_is_known_by_its_ticks() {
    let n = Set::ALL.map(|s| s.positions().len());
    assert_eq!(n, [2, 4, 6, 10]);
    assert_eq!(Set::Six.positions(), Position::ALL);
    assert_eq!(Set::Ten.positions(), ORDER);
    for s in Set::ALL {
        let mut back = s.positions();
        back.reverse();
        assert_eq!(Set::of(&back), Some(s));
        assert_eq!(button(&s.positions(), PositionNames::HourDown), s.name());
    }
    assert_eq!(Set::of(&[Position::CH]), None);
}

#[test]
fn a_pick_is_kept_as_one_the_six_or_chosen() {
    assert_eq!(kept(&[Position::CB]), RunDownPositions::One("CB".into()));
    assert_eq!(kept(&Position::ALL), RunDownPositions::CycleSix);
    assert_eq!(kept(&[]), RunDownPositions::CycleSix);
    let two = [Position::CB, Position::H10h30];
    let chosen = RunDownPositions::Chosen(vec!["CB".into(), "10H30".into()]);
    assert_eq!(kept(&two), chosen);
    assert_eq!(chosen.positions(Position::CH), two);
}

#[test]
fn the_button_and_its_hover_name_the_positions() {
    let n = PositionNames::HourDown;
    let two = [Position::CB, Position::H10h30];
    assert_eq!(button(&two, n), "Dial Down, 4:30 Down");
    assert_eq!(hover(&two, n), "In this order: Dial Down, 4:30 Down");
    assert_eq!(button(&[Position::CB], n), "Dial Down");
    assert_eq!(hover(&[Position::CB], n), "Dial Down");
    assert_eq!(order_line(&[Position::CB], n), None);
    assert_eq!(button(&ORDER[..7], n), "7 Positions");
    assert_eq!(button(&[], n), "Choose Positions");
    // Four verticals in an order of their own are named, not called a set.
    let own = [Position::H3, Position::H9, Position::H6, Position::H12];
    assert_eq!(button(&own, n), "9 Down, 3 Down, 12 Down, 6 Down");
}

#[test]
fn each_row_of_boxes_runs_from_the_lowest_hour_to_the_highest() {
    let words = |n: PositionNames| {
        rows(n).map(|r| {
            let r: Vec<String> = r.iter().map(|p| p.words_in(n)).collect();
            r.join(" ")
        })
    };
    assert_eq!(
        words(PositionNames::HourDown),
        [
            "Dial Up Dial Down",
            "3 Down 6 Down 9 Down 12 Down",
            "1:30 Down 4:30 Down 7:30 Down 10:30 Down"
        ]
    );
    assert_eq!(
        words(PositionNames::HourUp),
        [
            "Dial Up Dial Down",
            "3 Up 6 Up 9 Up 12 Up",
            "1:30 Up 4:30 Up 7:30 Up 10:30 Up"
        ]
    );
    for n in [PositionNames::Crown, PositionNames::Pendant] {
        assert_eq!(rows(n), rows(PositionNames::HourDown));
    }
}
