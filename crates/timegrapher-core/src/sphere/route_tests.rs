use super::*;
use crate::session::Position;
use crate::sphere::tests::LISTS;
use crate::sphere::SPHERE_26;

fn rotations(list: &SphereList, order: &[usize]) -> Vec<f64> {
    (order.iter())
        .map(|&i| list.first[i].angles().rotation_deg)
        .collect()
}

/// The move-through goes round once, past every position; the rounds
/// begin at 6 Down and have every position twice.
#[test]
fn the_move_through_goes_round_once_and_the_rounds_begin_at_6_down() {
    for list in LISTS {
        let n = list.stops().len();
        let through = list.move_through();
        assert!(rotations(list, &through).is_sorted());
        let mut all = through;
        all.sort();
        assert_eq!(all, (0..n).collect::<Vec<_>>());

        let rounds = list.two_rounds();
        assert!(list.stops()[rounds[0]] == Position::H12);
        assert_eq!(rounds[..n], all);
        assert_eq!(rounds[n..], *list.second_round());
    }
}

/// The third visits are those the readings ask for and no others, in
/// order of rotation, which isn't the list's.
#[test]
fn the_third_visits_go_in_order_of_rotation() {
    let apart = [3, 8, 21];
    let readings: Vec<Reading> = (SPHERE_26.two_rounds().into_iter().enumerate())
        .map(|(k, position)| Reading {
            position,
            at_s: 91.0 * k as f64,
            rate_s_per_day: match k >= 26 && apart.contains(&position) {
                true => 9.0,
                false => 5.0 + 0.1 * (k % 3) as f64,
            },
        })
        .collect();
    assert_eq!(SPHERE_26.third_visits(&readings), apart);
    let third = SPHERE_26.third_round(&readings);
    assert_eq!(third, [21, 3, 8]);
    assert!(rotations(&SPHERE_26, &third).is_sorted());
}
