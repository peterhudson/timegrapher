use super::super::figures::tests::{article, pattern, two_rounds};
use super::super::figures::Reading;
use super::super::tests::LISTS;
use super::super::SPHERE_50;
use super::*;
use crate::palette::oklab;
use crate::synth::Rng;

const FRONT: Turn = Turn {
    yaw_deg: 0.0,
    pitch_deg: 15.0,
};
const TURNED: Turn = Turn {
    yaw_deg: 130.0,
    pitch_deg: -40.0,
};
const ALL: [Picture; 5] = [
    Picture::Ball(FRONT),
    Picture::Ball(TURNED),
    Picture::Globe(FRONT),
    Picture::Globe(TURNED),
    Picture::Map,
];

fn figures(list: &SphereList) -> SphereFigures {
    list.figures(&two_rounds(list, |side, _| pattern(side)))
}

/// Sides spread at random over the whole sphere.
fn sides(n: usize) -> Vec<[f64; 3]> {
    let mut rng = Rng::new(3064);
    (0..n)
        .map(|_| {
            let v: [f64; 3] = std::array::from_fn(|_| rng.normal());
            v.map(|x| x / dot(v, v).sqrt())
        })
        .collect()
}

/// A pixel's colour, and its opacity, at a place in the picture.
fn pixel(p: &Pixels, at: [f64; 2]) -> (Rgb, u8) {
    let [i, j] =
        [(at[0], p.width), (at[1], p.height)].map(|(v, n)| ((v * n as f64) as usize).min(n - 1));
    let c = &p.rgba[4 * (j * p.width + i)..][..4];
    let [r, g, b] = [c[0], c[1], c[2]];
    (Rgb { r, g, b }, c[3])
}

/// The same side of the watch is in the same position's tile in every
/// picture that shows it, and a position's own dot is on that position.
#[test]
fn a_point_is_the_same_position_in_every_picture() {
    for list in LISTS {
        let f = figures(list);
        let p = list.pictures(&f);
        let nearest = |side| {
            (0..p.sides.len())
                .max_by(|&a, &b| dot(p.sides[a], side).total_cmp(&dot(p.sides[b], side)))
                .unwrap()
        };
        for picture in ALL {
            let mut seen = 0;
            for side in sides(4000) {
                for at in Axes::of(picture).places(side) {
                    let under = p.under(picture, at).unwrap();
                    assert_eq!(under.position, nearest(side), "{picture:?} {side:?}");
                    let near = dot(side, p.sides[under.position]) > ON_POSITION;
                    let ball = matches!(picture, Picture::Ball(_));
                    assert_eq!(under.between.is_none(), ball || near);
                    if let Some(rate) = under.between {
                        let fill = p.fill.as_ref().unwrap().at(side);
                        assert!((rate - fill).abs() < 1e-6, "{rate} for {fill}");
                    }
                    seen += 1;
                }
            }
            assert!(seen > 1500, "{picture:?}");
            for dot in p.marks(picture, PositionNames::HourDown).dots {
                let on = Under {
                    position: dot.position,
                    between: None,
                };
                assert_eq!(p.under(picture, dot.at), Some(on), "{picture:?}");
            }
        }
        assert_eq!(p.under(Picture::Map, [0.01, 0.01]), None);
    }
}

/// On the article's watch the globe and the map are in the fill's own
/// colours, and every tile of the ball is in its position's.
#[test]
fn the_colours_are_the_figures() {
    let f = SPHERE_50.figures(&article());
    let p = SPHERE_50.pictures(&f);
    let fill = p.fill.as_ref().unwrap();
    for side in sides(20_000) {
        let (drawn, fill) = (p.grid.rate(side), fill.at(side));
        assert!((drawn - fill).abs() < 0.02, "{drawn} for {fill}");
    }
    let middle = f.middle.unwrap();
    for (picture, turn) in [(Picture::Ball(FRONT), 15.0), (Picture::Map, 0.0)] {
        let drawn = p.pixels(picture, 801, false, None);
        for dot in p.marks(Picture::Map, PositionNames::HourDown).dots {
            let side = p.sides[dot.position];
            // Well off the rim, where a pixel spans many degrees.
            let Some(&at) = Axes::of(picture).places(side).first() else {
                continue;
            };
            let flat = [2.0 * at[0] - 1.0, 1.0 - 2.0 * at[1]];
            if flat[0].hypot(flat[1]) > 0.9 {
                continue;
            }
            let rate = f.positions[dot.position].unwrap().rate_s_per_day;
            let light = if turn > 0.0 { shade(flat) } else { 1.0 };
            let want = rate_colour((rate - middle) / f.scale);
            let (got, _) = pixel(&drawn, at);
            for (g, w) in [(got.r, want.r), (got.g, want.g), (got.b, want.b)] {
                let w = f64::from(w) * light;
                assert!(
                    (f64::from(g) - w).abs() < 4.0,
                    "{picture:?} {got:?} {want:?}"
                );
            }
        }
    }
    assert_eq!(rate_colour(0.0).css(), "#efefef");
    assert!(rate_colour(-1.0).b > 150 && rate_colour(1.0).r > 150);
}

/// A position that couldn't be read leaves its own tile grey in all three
/// pictures, and no more than its tile.
#[test]
fn an_unread_position_stays_grey_in_all_three() {
    let missing = 33;
    let read: Vec<Reading> = article()
        .into_iter()
        .filter(|r| r.position != missing)
        .collect();
    let f = SPHERE_50.figures(&read);
    let p = SPHERE_50.pictures(&f);
    let grey = palette(false).sphere_unread;
    // The one toward the viewer.
    let [x, y, z] = p.sides[missing];
    let turn = Turn {
        yaw_deg: x.atan2(y).to_degrees(),
        pitch_deg: z.asin().to_degrees(),
    };
    for picture in [Picture::Ball(turn), Picture::Globe(turn), Picture::Map] {
        let drawn = p.pixels(picture, 400, false, None);
        let axes = Axes::of(picture);
        let (mut inside, mut outside) = (0, 0);
        for side in sides(20_000) {
            let on = p.nearest(side);
            let edge = (0..p.sides.len())
                .filter(|&q| q != on)
                .map(|q| p.to_edge(side, on, q))
                .fold(f64::INFINITY, f64::min);
            // Clear of the lines between tiles.
            if edge < 0.04 {
                continue;
            }
            for at in axes.places(side) {
                let flat = [2.0 * at[0] - 1.0, 1.0 - 2.0 * at[1]];
                if flat[0].hypot(flat[1]) > 0.95 {
                    continue;
                }
                let (c, _) = pixel(&drawn, at);
                let light = if picture == Picture::Map {
                    1.0
                } else {
                    shade(flat)
                };
                let is_grey = [(c.r, grey.r), (c.g, grey.g), (c.b, grey.b)]
                    .iter()
                    .all(|&(c, g)| (f64::from(c) - f64::from(g) * light).abs() < 2.5);
                assert_eq!(is_grey, on == missing, "{picture:?} {side:?} {c:?}");
                if on == missing {
                    inside += 1;
                    assert_eq!(p.under(picture, at).unwrap().between, None);
                } else {
                    outside += 1;
                }
            }
        }
        assert!(inside > 50 && outside > 2000, "{inside} {outside}");
    }
    // With nothing read, all of it is grey.
    let none = SPHERE_50.figures(&[]);
    let p = SPHERE_50.pictures(&none);
    let map = p.pixels(Picture::Map, 50, true, None);
    let unread = palette(true).sphere_unread;
    assert!(map.rgba.chunks(4).all(|c| c[3] == 0 || c[0] == unread.r));
    assert_eq!(
        p.marks(Picture::Map, PositionNames::HourDown).labels.len(),
        7
    );
}

/// Every tile has its own share of the map's pixels: the map is of equal
/// area, and nothing of the sphere is left out.
#[test]
fn the_map_shows_every_tile_at_its_true_size() {
    for list in LISTS {
        let f = figures(list);
        let p = list.pictures(&f);
        let (w, h) = (1600, 800);
        let mut count = vec![0.0; p.sides.len()];
        for i in 0..w * h {
            let at = [(i % w) as f64 + 0.5, (i / w) as f64 + 0.5];
            if let Some(under) = p.under(Picture::Map, [at[0] / w as f64, at[1] / h as f64]) {
                count[under.position] += 1.0;
            }
        }
        let all: f64 = count.iter().sum();
        for (count, share) in count.iter().zip(list.shares()) {
            assert!((count / all / share - 1.0).abs() < 0.03, "{count} {share}");
        }
    }
}

/// The marked tile's outline is drawn inside its edge, on that tile alone,
/// and the edge of the picture is smooth.
#[test]
fn only_the_marked_tile_is_outlined() {
    let f = figures(&SPHERE_50);
    let p = SPHERE_50.pictures(&f);
    let front = Picture::Ball(FRONT);
    let (plain, marked) = (
        p.pixels(front, 300, false, None),
        p.pixels(front, 300, false, Some(0)),
    );
    let mut changed = 0;
    for i in 0..300 * 300 {
        let at = [(i % 300) as f64 + 0.5, (i / 300) as f64 + 0.5].map(|v| v / 300.0);
        if pixel(&plain, at) != pixel(&marked, at) {
            assert_eq!(p.under(front, at).unwrap().position, 0);
            changed += 1;
        }
    }
    assert!(changed > 300, "{changed}");
    assert!(plain.rgba.chunks(4).any(|c| c[3] > 0 && c[3] < 255));
}

/// The labels: the fastest and the slowest first, then the usual six in
/// the setting's words, with 12 Down on both edges of the map. Before
/// enough positions are read there is no fastest or slowest.
#[test]
fn the_labels_name_the_usual_six_and_the_ends() {
    let readings = article();
    let f = SPHERE_50.figures(&readings);
    let p = SPHERE_50.pictures(&f);
    let words = |picture, names| -> Vec<String> {
        let marks = p.marks(picture, names);
        marks.labels.into_iter().map(|l| l.words).collect()
    };
    assert_eq!(
        words(Picture::Map, PositionNames::HourDown),
        [
            "Fastest +16.3",
            "Slowest +1.9",
            "6 Down",
            "Dial Up",
            "9 Down",
            "3 Down",
            "12 Down",
            "12 Down",
            "Dial Down"
        ]
    );
    assert!(words(Picture::Map, PositionNames::Crown).contains(&"Crown Left".into()));
    assert_eq!(
        words(Picture::Globe(FRONT), PositionNames::HourDown),
        ["Fastest +16.3", "6 Down", "Dial Up"]
    );
    // Turned a little to the right, 9 Down comes into view on the left.
    let turned = Picture::Ball(Turn {
        yaw_deg: 30.0,
        ..FRONT
    });
    let nine = p.marks(turned, PositionNames::HourDown).labels;
    let nine = nine.iter().find(|l| l.words == "9 Down").unwrap();
    assert!((nine.at[0] - 0.067).abs() < 0.001, "{:?}", nine.at);
    // The ball has dots for the labelled positions alone.
    let mut dots: Vec<usize> = p
        .marks(Picture::Ball(FRONT), PositionNames::HourDown)
        .dots
        .iter()
        .map(|d| d.position)
        .collect();
    dots.sort_unstable();
    assert_eq!(dots, [0, 20]);
    // A watch that loses time has a true minus.
    let slow = SPHERE_50.figures(&two_rounds(&SPHERE_50, |side, _| pattern(side) - 20.0));
    let slow = SPHERE_50.pictures(&slow);
    for label in &slow.marks(Picture::Map, PositionNames::HourDown).labels[..2] {
        assert!(label.words.contains(" \u{2212}"), "{}", label.words);
    }
    let map = p.marks(Picture::Map, PositionNames::HourDown);
    assert_eq!(map.dots.len(), 51);
    assert_eq!(map.dots.iter().filter(|d| d.large).count(), 2);
    let at = |w: &str| map.labels.iter().find(|l| l.words == w).unwrap().at;
    let close = |w, [x, y]: [f64; 2]| {
        let [a, b] = at(w);
        assert!((a - x).abs() < 1e-4 && (b - y).abs() < 1e-4, "{w} {a} {b}");
    };
    close("6 Down", [0.5, 0.5]);
    close("9 Down", [0.25, 0.5]);
    close("3 Down", [0.75, 0.5]);
    close("Dial Up", [0.5, 0.0]);
    close("Dial Down", [0.5, 1.0]);

    let few: Vec<Reading> = readings.into_iter().filter(|r| r.position < 44).collect();
    let f = SPHERE_50.figures(&few);
    let marks = SPHERE_50
        .pictures(&f)
        .marks(Picture::Map, PositionNames::HourDown);
    assert!(marks.labels.iter().all(|l| !l.strong));
}

/// Labels never overlap or leave the picture's room, on a large picture or
/// a small one, and the fastest and slowest are the last to go.
#[test]
fn placed_labels_keep_clear_of_each_other() {
    let f = SPHERE_50.figures(&article());
    let p = SPHERE_50.pictures(&f);
    for (picture, across) in ALL.into_iter().zip([1.0, 1.0, 1.0, 1.0, 2.0]) {
        for high in [60.0, 160.0, 280.0, 900.0] {
            let size = [across * high, high];
            let marks = p.marks(picture, PositionNames::HourDown);
            let placed = marks.place(size, |l| [7.0 * l.words.len() as f64 + 8.0, 17.0]);
            for (i, &(_, [x, y, w, h])) in placed.iter().enumerate() {
                assert!(y >= -LABEL_ROOM[1] && y + h <= size[1] + LABEL_ROOM[1]);
                assert!(w > size[0] || x + w <= size[0] + LABEL_ROOM[0]);
                for &(_, [a, b, c, d]) in &placed[..i] {
                    assert!(x >= a + c || a >= x + w || y >= b + d || b >= y + h);
                }
            }
            let strong = |l: &&Label| l.strong;
            assert_eq!(
                placed.iter().map(|p| p.0).filter(strong).count(),
                marks.labels.iter().filter(strong).count()
            );
            if high > 800.0 {
                assert_eq!(placed.len(), marks.labels.len());
            }
        }
    }
}

/// The grey of a position with no reading is not the colour of any rate, in
/// either theme, however the ball's shading darkens the two.
#[test]
fn unread_grey_is_no_rate_s_colour() {
    let shaded = |c: Rgb, light: f64| Rgb { r: 0, g: 0, b: 0 }.toward(c, light);
    let lights = || (0..=10).map(|i| 0.8 + 0.02 * f64::from(i));
    for dark in [true, false] {
        for unread in lights().map(|l| shaded(palette(dark).sphere_unread, l)) {
            let [l, a, b] = oklab(unread);
            for at in (-100..=100).map(|i| f64::from(i) / 100.0) {
                for rate in lights().map(|l| oklab(shaded(rate_colour(at), l))) {
                    let d = (rate[0] - l).hypot(rate[1] - a).hypot(rate[2] - b);
                    assert!(d > 0.08, "dark {dark}: {unread:?} at {at}, {d}");
                }
            }
        }
    }
}

/// Two tiles of the ball have a line between them, and the marked tile a
/// wider one in a colour of its own.
#[test]
fn a_line_parts_the_tiles_and_a_wider_one_the_marked() {
    let f = figures(&SPHERE_50);
    let p = SPHERE_50.pictures(&f);
    let ball = Picture::Ball(Turn {
        yaw_deg: 0.0,
        pitch_deg: 0.0,
    });
    let (plain, marked) = (
        p.pixels(ball, 800, false, None),
        p.pixels(ball, 800, false, Some(0)),
    );
    let ink = palette(false);
    let tile = p.colour(f.positions[0].unwrap().rate_s_per_day);
    let is = |got: Rgb, want: Rgb| {
        [(got.r, want.r), (got.g, want.g), (got.b, want.b)]
            .iter()
            .all(|&(g, w)| g.abs_diff(w) < 12)
    };
    // 6 Down, in the middle, and the position nearest it.
    let middle = p.sides[0];
    let next = (1..50)
        .max_by(|&a, &b| dot(p.sides[a], middle).total_cmp(&dot(p.sides[b], middle)))
        .unwrap();
    // `px` pixels from the line halfway between them, toward the middle.
    let at = |px: f64| {
        let half = dot(p.sides[next], middle).acos() / 2.0 - px / 400.0;
        let away: [f64; 3] =
            std::array::from_fn(|k| p.sides[next][k] - dot(p.sides[next], middle) * middle[k]);
        let long = dot(away, away).sqrt();
        let side = std::array::from_fn(|k| half.cos() * middle[k] + half.sin() * away[k] / long);
        Axes::of(ball).places(side)[0]
    };
    assert!(is(pixel(&plain, at(0.0)).0, ink.sphere_seam));
    assert!(is(pixel(&plain, at(2.7)).0, tile));
    assert!(is(pixel(&marked, at(2.0)).0, ink.sphere_outline));
    assert!(is(pixel(&marked, at(5.0)).0, tile));
}

/// Every tile whose edge is as near as the widest line reaches is in the
/// list a pixel looks up: one left out would break the line.
#[test]
fn no_near_edge_is_left_out_of_the_grid() {
    let list = LISTS[2];
    let f = figures(list);
    let p = list.pictures(&f);
    for side in sides(50_000) {
        let on = p.nearest(side);
        for q in (0..p.sides.len()).filter(|&q| q != on) {
            let near = p.to_edge(side, on, q) < NEAR_ROOM;
            assert!(!near || p.grid.near(side).contains(&(q as u8)), "{side:?}");
        }
    }
}
