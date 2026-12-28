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
