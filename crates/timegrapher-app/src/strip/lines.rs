//! Which of a reading's points over the strip are joined by its line.

use super::gap_before;

/// The pairs of neighbouring `points` from `from_s` to `to_s` joined by a
/// line: those with no gap ([`gap_before`]) between them.
pub(super) fn joined(points: &[[f64; 2]], from_s: f64, to_s: f64) -> Vec<([f64; 2], [f64; 2])> {
    let lo = points.partition_point(|p| p[0] < from_s);
    let hi = points.partition_point(|p| p[0] <= to_s);
    (lo.max(1)..hi)
        .filter(|&i| !gap_before(points, i))
        .map(|i| (points[i - 1], points[i]))
        .filter(|(a, b)| a[0] >= from_s && a[1].is_finite() && b[1].is_finite())
        .collect()
}

/// The pieces of line through `points` from `from_s` to `to_s`: each
/// unbroken run of [`joined`] pairs as one line, so it is drawn whole.
/// Drawn a pair at a time, a level pair under a point long, as amplitude's
/// close readings make on a long strip, was rounded to the pixel at both
/// ends into nothing.
pub(super) fn runs(points: &[[f64; 2]], from_s: f64, to_s: f64) -> Vec<Vec<[f64; 2]>> {
    let mut out: Vec<Vec<[f64; 2]>> = Vec::new();
    for (a, b) in joined(points, from_s, to_s) {
        match out.last_mut() {
            Some(run) if run.last() == Some(&a) => run.push(b),
            _ => out.push(vec![a, b]),
        }
    }
    out
}

/// How long a stretch of a line over the strip is thinned to one column,
/// s, where the strip shows `span_s` over `along` pixels: at most half a
/// pixel of it, so what a pixel shows is solid where the whole line's is.
/// Half a second doubled as often as fits, so a window growing a little
/// (Fit, while listening) keeps its columns.
pub(crate) fn column_s(span_s: f64, along: f64) -> f64 {
    let half_pixel = 0.5 * span_s / along.max(1.0);
    0.5 * (half_pixel / 0.5).max(1.0).log2().floor().exp2()
}

/// The most readings a line is drawn through whole over a strip `along`
/// pixels long: eight to a pixel.
pub(crate) fn most_whole(along: f64) -> f64 {
    along * 8.0
}

/// `points` (sorted by time) with no more of them than a strip can show:
/// in each stretch of `column_s` seconds the first, the lowest, the
/// highest and the last, each where it was read, so the line covers what
/// it covered and one odd reading still shows. A gap ([`gap_before`]) or a
/// reading missing is one with no value (NaN) in its place, as what is
/// left is no longer evenly spaced ([`runs_thinned`]); one no longer than
/// a column is too short to see and isn't kept.
pub(crate) fn thinned(points: &[[f64; 2]], column_s: f64) -> Vec<[f64; 2]> {
    thinned_by(points, |_| column_s)
}

/// [`thinned`], with the column's length at a time given by `column_s`.
pub(crate) fn thinned_by(points: &[[f64; 2]], column_s: impl Fn(f64) -> f64) -> Vec<[f64; 2]> {
    let mut out = Vec::new();
    // The points of the column so far that show, by where they are.
    let mut column: Option<((f64, f64), [usize; 4])> = None;
    let close = |column: &mut Option<((f64, f64), [usize; 4])>, out: &mut Vec<[f64; 2]>| {
        if let Some((_, mut shown)) = column.take() {
            shown.sort_unstable();
            let mut before = None;
            for i in shown {
                if before.replace(i) != Some(i) {
                    out.push(points[i]);
                }
            }
        }
    };
    let (mut before, mut broken) = (f64::NEG_INFINITY, false);
    for (i, p) in points.iter().enumerate() {
        broken |= gap_before(points, i);
        if !p[1].is_finite() {
            broken = true;
            continue;
        }
        let long = column_s(p[0]);
        if std::mem::take(&mut broken) && p[0] - before > long {
            close(&mut column, &mut out);
            if !out.is_empty() {
                out.push([p[0], f64::NAN]);
            }
        }
        before = p[0];
        let at = (long, (p[0] / long).floor());
        if column.is_some_and(|(c, _)| c != at) {
            close(&mut column, &mut out);
        }
        let (_, [_, low, high, last]) = column.get_or_insert((at, [i; 4]));
        if p[1] < points[*low][1] {
            *low = i;
        }
        if p[1] > points[*high][1] {
            *high = i;
        }
        *last = i;
    }
    close(&mut column, &mut out);
    out
}

/// [`runs`] of points already [`thinned`]: only one with no value breaks
/// the line.
pub(super) fn runs_thinned(points: &[[f64; 2]], from_s: f64, to_s: f64) -> Vec<Vec<[f64; 2]>> {
    let lo = points.partition_point(|p| p[0] < from_s);
    let hi = points.partition_point(|p| p[0] <= to_s);
    points[lo..hi]
        .split(|p| !p[1].is_finite())
        .filter(|run| run.len() > 1)
        .map(<[_]>::to_vec)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Pairs that share a point are one run; a gap or a missing reading
    /// starts another.
    #[test]
    fn joined_pairs_make_one_run_until_a_gap() {
        let pts = [
            [0.0, 1.0],
            [0.5, 1.0],
            [1.0, 1.0],
            [1.5, f64::NAN],
            [2.0, 2.0],
            [2.5, 2.0],
            [3.0, 2.0],
            [9.0, 3.0],
            [9.5, 3.0],
            [10.0, 3.0],
        ];
        assert_eq!(
            runs(&pts, 0.0, 10.0),
            vec![
                vec![pts[0], pts[1], pts[2]],
                vec![pts[4], pts[5], pts[6]],
                vec![pts[7], pts[8], pts[9]],
            ]
        );
    }
}
