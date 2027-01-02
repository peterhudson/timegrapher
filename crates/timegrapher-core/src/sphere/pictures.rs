//! A whole-sphere Positions Test's three pictures (#3064): the ball, each
//! position's tile in its measured rate; the globe, the same sphere in the
//! smooth fill; and the map, the globe laid flat with every part at its
//! true size. The app and the watch report draw these: the pixels, where
//! the dots and labels go, and which position is under a point all come
//! from here.

use super::figures::{Fill, SphereFigures};
use super::{dot, Row, SphereList};
use crate::cores::on_every_core;
use crate::figure_text::{base_digits, signed_text, true_minus};
use crate::palette::{palette, rate_colour, Rgb};
use crate::position_names::PositionNames;
use crate::session::Position;
use std::f64::consts::{FRAC_PI_2, PI, SQRT_2};

/// Which way the ball and the globe are turned. At 0, 0 the side that
/// faces up in 6 Down is toward the viewer, Dial Up's is at the top and 9
/// Down's on the left, as on the map.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Turn {
    /// To the right, degrees: at 90, 9 Down is toward the viewer.
    pub(crate) yaw_deg: f64,
    /// Toward the viewer, degrees: at 90, Dial Up is.
    pub(crate) pitch_deg: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Picture {
    Ball(Turn),
    Globe(Turn),
    /// Mollweide's equal-area map, twice as wide as high: 6 Down in the
    /// middle, and 12 Down, where the sphere is cut, on both edges.
    Map,
}

/// A picture's pixels, row by row from the top: red, green, blue and
/// opacity, the colours not multiplied by it. Nothing is drawn outside the
/// sphere.
pub(crate) struct Pixels {
    pub(crate) width: usize,
    pub(crate) height: usize,
    pub(crate) rgba: Vec<u8>,
}

/// What is under a point of a picture.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Under {
    /// The nearest position, an index into [`SphereList::stops`].
    pub(crate) position: usize,
    /// The fill's rate there, s/d, where the globe or the map is between
    /// positions. `None` on the ball, on a position, and where the nearest
    /// one has no reading.
    pub(crate) between: Option<f64>,
}

/// A position's dot. Places are from a picture's top left, as parts of its
/// width and height.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Dot {
    pub(crate) position: usize,
    pub(crate) at: [f64; 2],
    /// The fastest or the slowest position, to be drawn larger.
    pub(crate) large: bool,
}

/// A label, and the place of the dot it names.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Label {
    pub(crate) words: String,
    pub(crate) at: [f64; 2],
    /// The fastest or the slowest, to be drawn bolder.
    pub(crate) strong: bool,
}

/// What is drawn over a picture's pixels.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Marks {
    pub(crate) dots: Vec<Dot>,
    /// Those that matter most first.
    pub(crate) labels: Vec<Label>,
}

/// The line between two tiles of the ball, pixels to each side.
const SEAM_PX: f64 = 1.3;
/// The outline of the marked tile, pixels inside its edge.
const OUTLINE_PX: f64 = 3.5;
/// A point of the globe or the map this near a position, as the cosine of
/// the angle between them, is on it: 5.7°.
const ON_POSITION: f64 = 0.995;
/// The ball and the globe show the dots of positions this far or more
/// toward the viewer, of a radius of 1: nearer the rim than that they
/// would be slivers.
const DOT_TOWARD: f64 = 0.06;

/// A test's pictures. Made once for its figures; then a turn or a size
/// costs only the drawing.
pub(crate) struct Pictures<'a> {
    list: &'a SphereList,
    figures: &'a SphereFigures,
    sides: Vec<[f64; 3]>,
    fill: Option<Fill>,
    grid: Grid,
}

impl SphereList {
    /// The pictures of a test over this list that has `figures`.
    pub(crate) fn pictures<'a>(&'a self, figures: &'a SphereFigures) -> Pictures<'a> {
        let sides = self.sides();
        let fill = self.fill(figures);
        Pictures {
            list: self,
            figures,
            grid: Grid::new(&sides, fill.as_ref()),
            sides,
            fill,
        }
    }
}

impl Pictures<'_> {
    /// `picture`, `height` pixels high. The tile of the position `marked`
    /// is outlined on the ball.
    pub(crate) fn pixels(
        &self,
        picture: Picture,
        height: usize,
        dark: bool,
        marked: Option<usize>,
    ) -> Pixels {
        let p = palette(dark);
        let ink = Ink {
            tiles: self
                .figures
                .positions
                .iter()
                .map(|r| r.map_or(p.sphere_unread, |r| self.colour(r.rate_s_per_day)))
                .collect(),
            all_read: self.figures.positions.iter().all(Option::is_some),
            unread: p.sphere_unread,
            seam: p.sphere_seam,
            outline: p.sphere_outline,
            marked,
        };
        let width = match picture {
            Picture::Map => 2 * height,
            _ => height,
        };
        let axes = Axes::of(picture);
        let (half_w, half_h) = (width as f64 / 2.0, height as f64 / 2.0);
        let rows: Vec<usize> = (0..height).collect();
        let rgba = on_every_core(&rows, |&j| {
            let mut row = Vec::with_capacity(4 * width);
            // The rim is half a pixel inside the picture, so that its
            // smoothed edge fits.
            let y = (half_h - j as f64 - 0.5) / (half_h - 0.5);
            for i in 0..width {
                let x = (i as f64 + 0.5 - half_w) / (half_w - 0.5);
                row.extend(self.pixel(picture, &axes, [x, y], half_h, &ink));
            }
            row
        })
        .concat();
        Pixels {
            width,
            height,
            rgba,
        }
    }

    /// One pixel, at `at` from the middle as parts of the half width and
    /// height, of a picture `radius` pixels from the middle to the top.
    fn pixel(
        &self,
        picture: Picture,
        axes: &Axes,
        at: [f64; 2],
        radius: f64,
        ink: &Ink,
    ) -> [u8; 4] {
        let out = (at[0] * at[0] + at[1] * at[1]).sqrt();
        let cover = ((1.0 - out) * radius + 0.5).clamp(0.0, 1.0);
        if cover == 0.0 {
            return [0; 4];
        }
        let inside = at.map(|v| v / out.max(1.0));
        let Some(side) = axes.side(inside) else {
            return [0; 4];
        };
        let c = match picture {
            Picture::Ball(_) => self.tile(side, radius, ink),
            Picture::Globe(_) => self.smooth(side, radius, ink),
            // As many pixels to a radian, on average, as an equal-area map
            // has.
            Picture::Map => self.smooth(side, radius / SQRT_2, ink),
        };
        let light = match picture {
            Picture::Map => 1.0,
            _ => shade(inside),
        };
        let c = [c.r, c.g, c.b].map(|v| (f64::from(v) * light).round() as u8);
        [c[0], c[1], c[2], (cover * 255.0).round() as u8]
    }

    /// The ball's colour at `side`, `radius` pixels to a radian.
    fn tile(&self, side: [f64; 3], radius: f64, ink: &Ink) -> Rgb {
        let near = self.grid.near(side);
        let on = self.nearest(side);
        let edge = near
            .iter()
            .filter(|&&q| usize::from(q) != on)
            .map(|&q| self.to_edge(side, on, q.into()))
            .fold(f64::INFINITY, f64::min);
        let (line, half) = if ink.marked == Some(on) {
            (ink.outline, OUTLINE_PX)
        } else {
            (ink.seam, SEAM_PX)
        };
        line.toward(ink.tiles[on], edge * radius - half + 0.5)
    }

    /// The globe's and the map's colour at `side`, `radius` pixels to a
    /// radian: the fill, and grey over the tiles of positions not read.
    fn smooth(&self, side: [f64; 3], radius: f64, ink: &Ink) -> Rgb {
        if ink.all_read {
            return self.colour(self.grid.rate(side));
        }
        let read = |p: usize| self.figures.positions[p].is_some();
        let on = self.nearest(side);
        let edge = self
            .grid
            .near(side)
            .iter()
            .filter(|&&q| read(q.into()) != read(on))
            .map(|&q| self.to_edge(side, on, q.into()))
            .fold(f64::INFINITY, f64::min);
        let inside = (edge * radius + 0.5).min(1.0);
        let fill = if read(on) { inside } else { 1.0 - inside };
        if fill == 0.0 {
            return ink.unread;
        }
        ink.unread.toward(self.colour(self.grid.rate(side)), fill)
    }

    /// The position `side` is nearest, the tile it is in.
    fn nearest(&self, side: [f64; 3]) -> usize {
        let to = |&q: &u8| dot(side, self.sides[usize::from(q)]);
        self.grid
            .near(side)
            .iter()
            .max_by(|a, b| to(a).total_cmp(&to(b)))
            .map_or(0, |&q| q.into())
    }

    /// How far `side`, in the tile of `on`, is from the line halfway to
    /// `other`, radians (its sine, the same this near).
    fn to_edge(&self, side: [f64; 3], on: usize, other: usize) -> f64 {
        let (a, b) = (self.sides[on], self.sides[other]);
        (dot(side, a) - dot(side, b)) / (2.0 - 2.0 * dot(a, b)).sqrt()
    }

    /// A rate's colour on the test's scale.
    fn colour(&self, rate_s_per_day: f64) -> Rgb {
        let middle = self.figures.middle.unwrap_or(rate_s_per_day);
        rate_colour((rate_s_per_day - middle) / self.figures.scale)
    }

    /// What is under `at`, from the top left as parts of the picture's
    /// width and height; `None` outside the sphere.
    pub(crate) fn under(&self, picture: Picture, at: [f64; 2]) -> Option<Under> {
        let side = Axes::of(picture).side([2.0 * at[0] - 1.0, 1.0 - 2.0 * at[1]])?;
        let position = self.nearest(side);
        let between = !matches!(picture, Picture::Ball(_))
            && self.figures.positions[position].is_some()
            && dot(side, self.sides[position]) < ON_POSITION;
        Some(Under {
            position,
            between: self
                .fill
                .as_ref()
                .filter(|_| between)
                .map(|fill| fill.at(side)),
        })
    }

    /// The dots and labels over `picture`. The map has a dot for every
    /// position; the ball and the globe have them for the labelled ones on
    /// the side toward the viewer. Labelled are the usual six and, once
    /// enough positions are read for the average over the sphere, the
    /// fastest and the slowest.
    pub(crate) fn marks(&self, picture: Picture, names: PositionNames) -> Marks {
        let axes = Axes::of(picture);
        let places: Vec<Vec<[f64; 2]>> = self.sides.iter().map(|&s| axes.places(s)).collect();
        let rates = || {
            self.figures
                .positions
                .iter()
                .enumerate()
                .filter(|_| self.figures.sphere.is_some())
                .filter_map(|(i, p)| Some((i, (*p)?.rate_s_per_day)))
        };
        let ends = [
            ("Fastest", rates().max_by(|a, b| a.1.total_cmp(&b.1))),
            ("Slowest", rates().min_by(|a, b| a.1.total_cmp(&b.1))),
        ];
        let mut labels = Vec::new();
        for (word, end) in ends {
            let Some((i, rate)) = end else { continue };
            let rate = true_minus(&signed_text(rate, base_digits::RATE));
            labels.extend(places[i].first().map(|&at| Label {
                words: format!("{word} {rate}"),
                at,
                strong: true,
            }));
        }
        let mut dots = Vec::new();
        for (position, (row, places)) in self.list.first.iter().zip(&places).enumerate() {
            let usual = match row {
                Row::Named(p) if Position::ALL.contains(p) => Some(p.words_in(names)),
                _ => None,
            };
            let large = ends.iter().any(|e| e.1.is_some_and(|e| e.0 == position));
            for &at in places {
                if large || usual.is_some() || picture == Picture::Map {
                    dots.push(Dot {
                        position,
                        at,
                        large,
                    });
                }
                labels.extend(usual.clone().map(|words| Label {
                    words,
                    at,
                    strong: false,
                }));
            }
        }
        Marks { dots, labels }
    }
}

/// How far a label's middle is from its dot's, in the order tried: over
/// it, under it, then a row further each way. Points.
const LABEL_OFF: [f64; 4] = [-16.0, 16.0, -34.0, 34.0];
/// A label may reach this far past a picture's sides, and its top and
/// bottom. Points.
pub(crate) const LABEL_ROOM: [f64; 2] = [4.0, 22.0];

impl Marks {
    /// Where the labels go on a picture `size` points wide and high, each
    /// with its left, top, width and height in points from the picture's
    /// top left. `measure` gives a label's width and height with its
    /// plate. No two overlap: one with no room is left out.
    pub(crate) fn place(
        &self,
        size: [f64; 2],
        mut measure: impl FnMut(&Label) -> [f64; 2],
    ) -> Vec<(&Label, [f64; 4])> {
        let mut placed: Vec<(&Label, [f64; 4])> = Vec::new();
        for label in &self.labels {
            let [w, h] = measure(label);
            let keep = |v: f64, len: f64, k: usize| {
                let most = size[k] + LABEL_ROOM[k] - len;
                v.min(most).max(-LABEL_ROOM[k])
            };
            let free = LABEL_OFF.iter().find_map(|off| {
                let x = keep(label.at[0] * size[0] - w / 2.0, w, 0);
                let y = keep(label.at[1] * size[1] + off - h / 2.0, h, 1);
                placed
                    .iter()
                    .all(|&(_, [a, b, c, d])| x >= a + c || a >= x + w || y >= b + d || b >= y + h)
                    .then_some([x, y, w, h])
            });
            placed.extend(free.map(|r| (label, r)));
        }
        placed
    }
}

/// The colours one drawing is made in.
struct Ink {
    /// Each position's tile.
    tiles: Vec<Rgb>,
    all_read: bool,
    unread: Rgb,
    seam: Rgb,
    outline: Rgb,
    marked: Option<usize>,
}

/// How light the ball and the globe are at `at`, from the middle as parts
/// of the radius: a little darker toward the rim, so that they look round.
fn shade([x, y]: [f64; 2]) -> f64 {
    let toward2 = (1.0 - x * x - y * y).max(0.0);
    0.8 + 0.2 * toward2.powf(0.3)
}

/// From a picture's flat place to the side of the watch there, and back.
/// Flat places here are from the middle, right and up, as parts of the
/// half width and height.
enum Axes {
    /// A sphere seen from far off: the sides to the right, up and toward
    /// the viewer.
    Seen([[f64; 3]; 3]),
    Flat,
}

impl Axes {
    fn of(picture: Picture) -> Self {
        let turn = match picture {
            Picture::Ball(turn) | Picture::Globe(turn) => turn,
            Picture::Map => return Axes::Flat,
        };
        let (sy, cy) = turn.yaw_deg.to_radians().sin_cos();
        let (sp, cp) = turn.pitch_deg.to_radians().sin_cos();
        Axes::Seen([
            [-cy, sy, 0.0],
            [-sy * sp, -cy * sp, cp],
            [sy * cp, cy * cp, sp],
        ])
    }

    /// The side of the watch at a flat place, `None` outside the sphere.
    fn side(&self, [x, y]: [f64; 2]) -> Option<[f64; 3]> {
        // A little over 1, for a place on the rim itself.
        let r2 = x * x + y * y;
        if r2 > 1.0 + 1e-9 {
            return None;
        }
        Some(match self {
            Axes::Seen([right, up, toward]) => {
                let z = (1.0 - r2).max(0.0).sqrt();
                std::array::from_fn(|k| x * right[k] + y * up[k] + z * toward[k])
            }
            Axes::Flat => {
                let (sin_t, cos_t) = (y, (1.0 - y * y).max(0.0).sqrt());
                let sin_lat = (2.0 * (sin_t.asin() + sin_t * cos_t) / PI).clamp(-1.0, 1.0);
                let cos_lat = (1.0 - sin_lat * sin_lat).sqrt();
                let (sin_lon, cos_lon) = (PI * (x / cos_t.max(1e-9)).clamp(-1.0, 1.0)).sin_cos();
                [-sin_lon * cos_lat, cos_lon * cos_lat, sin_lat]
            }
        })
    }

    /// Where the dot of `side` is drawn, from the top left as parts of the
    /// width and height: nowhere on the far side of a sphere, and on both
    /// edges of the map where it is cut.
    fn places(&self, side: [f64; 3]) -> Vec<[f64; 2]> {
        let flat = match self {
            Axes::Seen([right, up, toward]) => {
                if dot(side, *toward) < DOT_TOWARD {
                    return Vec::new();
                }
                vec![[dot(side, *right), dot(side, *up)]]
            }
            Axes::Flat => {
                let t = mollweide_angle(side[2]);
                let lon = -side[0].atan2(side[1]);
                let x = lon / PI * t.cos();
                let cut = lon.abs() > PI - 1e-6 && x.abs() > 1e-3;
                let mut flat = vec![[x, t.sin()]];
                if cut {
                    flat.push([-x, t.sin()]);
                }
                flat
            }
        };
        flat.into_iter()
            .map(|[x, y]| [(1.0 + x) / 2.0, (1.0 - y) / 2.0])
            .collect()
    }
}

/// The t of Mollweide's map for a latitude: 2t + sin 2t = π sin(latitude),
/// by halving, as Newton's steps all but stop at the poles.
fn mollweide_angle(sin_lat: f64) -> f64 {
    let (mut low, mut high) = (-FRAC_PI_2, FRAC_PI_2);
    for _ in 0..50 {
        let t = (low + high) / 2.0;
        if 2.0 * t + (2.0 * t).sin() < PI * sin_lat {
            low = t;
        } else {
            high = t;
        }
    }
    (low + high) / 2.0
}

/// Squares along an edge of each of the cube's six faces for the fill.
/// Read between their corners it is within 0.02 s/d of the fill itself on
/// the article's watch, far less than one step of colour.
const FILL_SQUARES: usize = 96;
/// The same for the lists of positions that are near.
const NEAR_SQUARES: usize = 24;
/// How far outside its square, radians, a list of near positions still
/// has every tile: the widest line of the ball ([`OUTLINE_PX`]) on a
/// picture of 140 pixels or more.
const NEAR_ROOM: f64 = 0.05;

/// What a pixel looks up, worked out once over a cube around the sphere:
/// asking all of 100 positions at every pixel would make a dragged ball
/// stutter.
struct Grid {
    /// The fill's rate at every corner of each face's squares; empty with
    /// no reading.
    rates: Vec<f32>,
    /// For each square, the positions a side in it can be nearest to or
    /// near the edge of.
    near: Vec<Vec<u8>>,
}

impl Grid {
    fn new(sides: &[[f64; 3]], fill: Option<&Fill>) -> Self {
        let corners = FILL_SQUARES + 1;
        let rates = fill.map_or(Vec::new(), |fill| {
            (0..6 * corners * corners)
                .map(|i| {
                    let at = |k: usize| k as f64 / FILL_SQUARES as f64;
                    let (row, column) = (i / corners % corners, i % corners);
                    fill.at(on_cube(i / (corners * corners), [at(row), at(column)])) as f32
                })
                .collect()
        });
        let near = (0..6 * NEAR_SQUARES * NEAR_SQUARES)
            .map(|i| {
                let (row, column) = (i / NEAR_SQUARES % NEAR_SQUARES, i % NEAR_SQUARES);
                let at = |a: f64, b: f64| {
                    let part = |k: usize, v: f64| (k as f64 + v) / NEAR_SQUARES as f64;
                    on_cube(
                        i / (NEAR_SQUARES * NEAR_SQUARES),
                        [part(row, a), part(column, b)],
                    )
                };
                let angle = |a, b| dot(a, b).clamp(-1.0, 1.0).acos();
                let middle = at(0.5, 0.5);
                let reach = [at(0.0, 0.0), at(0.0, 1.0), at(1.0, 0.0), at(1.0, 1.0)]
                    .into_iter()
                    .map(|c| angle(middle, c))
                    .fold(0.0, f64::max);
                let away: Vec<f64> = sides.iter().map(|&s| angle(middle, s)).collect();
                let least = away.iter().copied().fold(f64::INFINITY, f64::min);
                let most = least + 2.0 * (reach + NEAR_ROOM);
                (0..)
                    .zip(away)
                    .filter(|a| a.1 <= most)
                    .map(|a| a.0)
                    .collect()
            })
            .collect();
        Grid { rates, near }
    }

    fn near(&self, side: [f64; 3]) -> &[u8] {
        let (face, at) = to_cube(side);
        let [row, column] = at.map(|v| ((v * NEAR_SQUARES as f64) as usize).min(NEAR_SQUARES - 1));
        &self.near[(face * NEAR_SQUARES + row) * NEAR_SQUARES + column]
    }

    /// The fill's rate at `side`, between the corners of its square.
    fn rate(&self, side: [f64; 3]) -> f64 {
        let (face, at) = to_cube(side);
        let [(row, down), (column, along)] = at.map(|v| {
            let v = v * FILL_SQUARES as f64;
            let square = (v as usize).min(FILL_SQUARES - 1);
            (square, v - square as f64)
        });
        let corners = FILL_SQUARES + 1;
        let first = (face * corners + row) * corners + column;
        let between = |i: usize| {
            let (a, b) = (f64::from(self.rates[i]), f64::from(self.rates[i + 1]));
            a + (b - a) * along
        };
        let (a, b) = (between(first), between(first + corners));
        a + (b - a) * down
    }
}

/// The face of a cube around the sphere that `side` points at, 0 to 5, and
/// where on it, each way from 0 to 1.
fn to_cube(side: [f64; 3]) -> (usize, [f64; 2]) {
    let size = side.map(f64::abs);
    let k = if size[0] >= size[1] && size[0] >= size[2] {
        0
    } else if size[1] >= size[2] {
        1
    } else {
        2
    };
    let part = |j: usize| (side[j % 3] / size[k] + 1.0) / 2.0;
    (
        2 * k + usize::from(side[k] < 0.0),
        [part(k + 1), part(k + 2)],
    )
}

/// The side a place on a face of the cube points at ([`to_cube`] back).
fn on_cube(face: usize, at: [f64; 2]) -> [f64; 3] {
    let k = face / 2;
    let mut v = [0.0; 3];
    v[k] = if face.is_multiple_of(2) { 1.0 } else { -1.0 };
    v[(k + 1) % 3] = 2.0 * at[0] - 1.0;
    v[(k + 2) % 3] = 2.0 * at[1] - 1.0;
    let long = dot(v, v).sqrt();
    v.map(|x| x / long)
}

#[cfg(test)]
#[path = "pictures_tests.rs"]
mod tests;
