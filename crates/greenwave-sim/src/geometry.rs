//! Lines on the ground: x to the east, y to the north, in metres.

use glam::DVec2;

/// To the right of `to`.
#[must_use]
pub fn side(to: DVec2) -> DVec2 {
    DVec2::new(to.y, -to.x)
}

#[must_use]
pub fn length(path: &[DVec2]) -> f64 {
    path.windows(2).map(|pair| pair[0].distance(pair[1])).sum()
}

/// Where the path has got to after `metres`, and where it heads there.
///
/// # Panics
///
/// Without a point.
#[must_use]
pub fn along(path: &[DVec2], metres: f64) -> (DVec2, DVec2) {
    let mut left = metres.max(0.0);
    let mut last = (path[0], DVec2::X);
    for pair in path.windows(2) {
        let step = pair[1] - pair[0];
        let long = step.length();
        if long < 1e-9 {
            continue;
        }
        let to = step / long;
        if left <= long {
            return (pair[0] + to * left, to);
        }
        left -= long;
        last = (pair[1], to);
    }
    last
}

/// The heading at the path's end, or at its beginning, over the last metres of it.
#[must_use]
pub fn heading(path: &[DVec2], end: bool) -> DVec2 {
    let long = length(path);
    let reach = long.min(12.0);
    let (a, b) = if end {
        (along(path, long - reach).0, along(path, long).0)
    } else {
        (along(path, 0.0).0, along(path, reach).0)
    };
    (b - a).normalize_or(DVec2::X)
}

/// The angle from one heading to another, positive to the left.
#[must_use]
pub fn bend(from: DVec2, to: DVec2) -> f64 {
    libm::atan2(from.perp_dot(to), from.dot(to))
}

/// The part of the path between two distances along it.
#[must_use]
pub fn cut(path: &[DVec2], from: f64, to: f64) -> Vec<DVec2> {
    let mut part = vec![along(path, from).0];
    let mut run = 0.0;
    for pair in path.windows(2) {
        run += pair[0].distance(pair[1]);
        if run > from + 0.01 && run < to - 0.01 {
            part.push(pair[1]);
        }
    }
    part.push(along(path, to).0);
    part
}

/// A curve that leaves `a` heading `out` and reaches `b` heading `into`.
#[must_use]
pub fn curve(a: DVec2, out: DVec2, b: DVec2, into: DVec2) -> Vec<DVec2> {
    let reach = a.distance(b) * 0.4;
    let (p, q) = (a + out * reach, b - into * reach);
    let straight = (b - a).normalize_or(out);
    if straight.dot(out) > 0.999 && straight.dot(into) > 0.999 {
        return vec![a, b];
    }
    (0..=10)
        .map(|step| {
            let t = f64::from(step) / 10.0;
            let s = 1.0 - t;
            a * (s * s * s) + p * (3.0 * s * s * t) + q * (3.0 * s * t * t) + b * (t * t * t)
        })
        .collect()
}

/// A bend of a path: where along it, and how tight.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bend {
    pub begin: f64,
    pub end: f64,
    pub radius: f64,
}

/// How far a road may lie from where it is drawn: smaller jogs of the line are not driven.
const DRAWN: f64 = 1.0;
/// How far inside a drawn corner people pass it.
const CUTS: f64 = 3.0;
/// Bends wider than this slow nobody down.
const STRAIGHT: f64 = 900.0;

/// The widest arc that leaves one line and joins another turned by `angle`, begins at most `room`
/// metres before the corner and passes it at most [`CUTS`] inside.
#[must_use]
pub fn fillet(angle: f64, room: f64) -> f64 {
    let half = (angle.abs() / 2.0).min(1.5);
    if half < 1e-4 {
        return f64::MAX;
    }
    let inside = CUTS / (1.0 / libm::cos(half) - 1.0);
    inside.min(room / libm::tan(half))
}

/// Corners of one curve that lie no further apart than this are looked at together.
const TOGETHER: f64 = 10.0;

/// The bends of a path that is drawn with straight strokes. A curve drawn with many strokes has
/// the radius of the circle they touch; a corner drawn with two is rounded as people drive it.
#[must_use]
pub fn bends(path: &[DVec2]) -> Vec<Bend> {
    let mut runs = vec![0.0];
    for pair in path.windows(2) {
        runs.push(runs[runs.len() - 1] + pair[0].distance(pair[1]));
    }
    let kept = simplified(path);
    let last = kept.len().saturating_sub(3);
    // Each corner by itself, with the angle it turns by.
    let mut corners: Vec<(Bend, f64)> = Vec::new();
    for (index, corner) in kept.windows(3).enumerate() {
        let [a, b, c] = [path[corner[0]], path[corner[1]], path[corner[2]]];
        let angle = bend(b - a, c - b);
        // The next corner needs half of the stroke between.
        let before = a.distance(b) * if index == 0 { 1.0 } else { 0.5 };
        let after = b.distance(c) * if index == last { 1.0 } else { 0.5 };
        let radius = fillet(angle, before.min(after));
        let reach = (radius * libm::tan((angle.abs() / 2.0).min(1.5))).min(before.min(after));
        let at = runs[corner[1]];
        let one = Bend {
            begin: at - reach,
            end: at + reach,
            radius,
        };
        corners.push((one, angle));
    }
    // Strokes of unequal length make a curve look tighter here and wider there than it is.
    let evened = |index: usize| {
        let (own, angle) = corners[index];
        let (mut begin, mut end, mut turned) = (own.begin, own.end, angle);
        if let Some((other, by)) = index.checked_sub(1).map(|index| corners[index])
            && by * angle > 0.0
            && own.begin - other.end < TOGETHER
        {
            (begin, turned) = (other.begin, turned + by);
        }
        if let Some((other, by)) = corners.get(index + 1)
            && by * angle > 0.0
            && other.begin - own.end < TOGETHER
        {
            (end, turned) = (other.end, turned + by);
        }
        let together = (end - begin) / turned.abs().max(1e-6);
        Bend {
            radius: together.clamp(own.radius, 2.0 * own.radius),
            ..own
        }
    };
    (0..corners.len())
        .map(evened)
        .filter(|bend| bend.radius < STRAIGHT)
        .collect()
}

/// The points of a path without which it would run more than [`DRAWN`] metres off (Douglas and
/// Peucker's rule).
fn simplified(path: &[DVec2]) -> Vec<usize> {
    let mut kept = vec![0];
    let mut open = vec![(0, path.len().saturating_sub(1))];
    while let Some((first, last)) = open.pop() {
        let chord = [path[first], path[last]];
        let farthest = (first + 1..last)
            .map(|index| (nearest(&chord, path[index]).0, index))
            .max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)));
        match farthest {
            Some((apart, index)) if apart > DRAWN => {
                open.push((index, last));
                open.push((first, index));
            }
            _ if last > first => kept.push(last),
            _ => {}
        }
    }
    kept
}

/// Where two paths first cross, as distances along each.
#[must_use]
pub fn crossing(a: &[DVec2], b: &[DVec2]) -> Option<(f64, f64)> {
    let mut run_a = 0.0;
    for one in a.windows(2) {
        let r = one[1] - one[0];
        let mut run_b = 0.0;
        for other in b.windows(2) {
            let s = other[1] - other[0];
            let det = r.perp_dot(s);
            if det.abs() > 1e-9 {
                let between = other[0] - one[0];
                let t = between.perp_dot(s) / det;
                let u = between.perp_dot(r) / det;
                if (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u) {
                    return Some((run_a + t * r.length(), run_b + u * s.length()));
                }
            }
            run_b += s.length();
        }
        run_a += r.length();
    }
    None
}

/// From where on two paths that end together are nearer to each other than `near`.
#[must_use]
pub fn joining(a: &[DVec2], b: &[DVec2], near: f64) -> (f64, f64) {
    let (long_a, long_b) = (length(a), length(b));
    let mut back = 0.0;
    while back < long_a.min(long_b) {
        let apart = along(a, long_a - back)
            .0
            .distance(along(b, long_b - back).0);
        if apart > near {
            break;
        }
        back += 1.0;
    }
    ((long_a - back).max(0.0), (long_b - back).max(0.0))
}

/// Whether the point lies within the ring.
#[must_use]
pub fn within(ring: &[DVec2], at: DVec2) -> bool {
    let mut inside = false;
    for (index, a) in ring.iter().enumerate() {
        let b = ring[(index + 1) % ring.len()];
        if (a.y > at.y) != (b.y > at.y) && at.x < (b.x - a.x) * (at.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
    }
    inside
}

/// The ring's area and its middle.
#[must_use]
pub fn area(ring: &[DVec2]) -> (f64, DVec2) {
    let mut doubled = 0.0;
    let mut middle = DVec2::ZERO;
    for (index, a) in ring.iter().enumerate() {
        doubled += a.perp_dot(ring[(index + 1) % ring.len()]);
        middle += *a;
    }
    (doubled.abs() / 2.0, middle / ring.len().max(1) as f64)
}

/// How far the point is from the path, and how far along it the nearest place lies.
#[must_use]
pub fn nearest(path: &[DVec2], at: DVec2) -> (f64, f64) {
    let mut best = (f64::MAX, 0.0);
    let mut run = 0.0;
    for pair in path.windows(2) {
        let step = pair[1] - pair[0];
        let long = step.length();
        let t = ((at - pair[0]).dot(step) / (long * long).max(1e-9)).clamp(0.0, 1.0);
        let apart = at.distance(pair[0] + step * t);
        if apart < best.0 {
            best = (apart, run + t * long);
        }
        run += long;
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn right_is_right_and_left_is_positive() {
        assert_eq!(side(DVec2::Y), DVec2::X);
        assert!(bend(DVec2::Y, DVec2::NEG_X) > 1.5);
        assert!(bend(DVec2::Y, DVec2::X) < -1.5);
    }

    /// A quarter of a circle of this radius after 100 m straight on, drawn with `strokes`.
    fn quarter(radius: f64, strokes: u32, jog: f64) -> Vec<DVec2> {
        let mut path = vec![DVec2::new(-100.0, 0.0)];
        for step in 0..=strokes {
            let angle = std::f64::consts::FRAC_PI_2 * f64::from(step) / f64::from(strokes);
            let off = if step % 2 == 0 { jog } else { -jog };
            let radius = radius + off;
            path.push(DVec2::new(
                radius * libm::sin(angle),
                radius + off - radius * libm::cos(angle),
            ));
        }
        path.push(*path.last().unwrap() + DVec2::new(0.0, 100.0));
        path
    }

    #[test]
    fn a_drawn_curve_has_the_radius_it_was_drawn_with() {
        for (radius, strokes, jog) in [(30.0, 6, 0.0), (120.0, 8, 0.0), (60.0, 12, 0.3)] {
            let bends = bends(&quarter(radius, strokes, jog));
            assert!(!bends.is_empty());
            let least = bends.iter().map(|one| one.radius).fold(f64::MAX, f64::min);
            assert!(
                (radius * 0.6..radius * 1.6).contains(&least),
                "{least} instead of {radius}: {bends:?}"
            );
        }
    }

    #[test]
    fn jogs_are_no_bends_and_a_corner_of_three_points_is_a_street_corner() {
        let jog = [
            (0.0, 0.0),
            (50.0, 0.4),
            (60.0, -0.5),
            (70.0, 0.3),
            (140.0, 0.0),
        ];
        let jog: Vec<DVec2> = jog.iter().map(|(x, y)| DVec2::new(*x, *y)).collect();
        assert_eq!(bends(&jog), []);
        let corner = [DVec2::ZERO, DVec2::new(80.0, 0.0), DVec2::new(80.0, 80.0)];
        let [one] = bends(&corner)[..] else {
            panic!("one corner")
        };
        assert!((5.0..12.0).contains(&one.radius), "{one:?}");
        assert!(one.begin < 80.0 && one.end > 80.0);
    }

    #[test]
    fn paths_that_cross_say_where() {
        let a = [DVec2::new(-5.0, 0.0), DVec2::new(5.0, 0.0)];
        let b = [DVec2::new(1.0, -2.0), DVec2::new(1.0, 6.0)];
        assert_eq!(crossing(&a, &b), Some((6.0, 2.0)));
        assert_eq!(
            crossing(&a, &[DVec2::new(1.0, 1.0), DVec2::new(1.0, 6.0)]),
            None
        );
    }
}
