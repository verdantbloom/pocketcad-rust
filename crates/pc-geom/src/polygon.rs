use crate::Vec2;

/// Which way the path a -> b -> c turns: 1 left, -1 right, 0 straight. Results smaller than the rounding
/// error of the calculation count as straight, so no caller ever acts on noise.
fn turn(a: Vec2, b: Vec2, c: Vec2) -> i8 {
    let left = (b[0] - a[0]) * (c[1] - a[1]);
    let right = (b[1] - a[1]) * (c[0] - a[0]);
    let det = left - right;
    if det.abs() <= 4.0 * f64::EPSILON * (left.abs() + right.abs()) {
        0
    } else if det > 0.0 {
        1
    } else {
        -1
    }
}

/// Area, positive when the points run counter-clockwise, and the size of its rounding error.
fn shoelace(points: &[Vec2]) -> (f64, f64) {
    let [ox, oy] = points[0];
    let (mut sum, mut magnitude) = (0.0, 0.0);
    for w in points[1..].windows(2) {
        let left = (w[0][0] - ox) * (w[1][1] - oy);
        let right = (w[0][1] - oy) * (w[1][0] - ox);
        sum += left - right;
        magnitude += left.abs() + right.abs();
    }
    (sum / 2.0, 4.0 * f64::EPSILON * magnitude)
}

pub fn signed_area(points: &[Vec2]) -> f64 {
    if points.len() < 3 { 0.0 } else { shoelace(points).0 }
}

/// For p already known to be on the line through a and b: is it between them, ends included?
fn between(a: Vec2, b: Vec2, p: Vec2) -> bool {
    (0..2).all(|k| p[k] >= a[k].min(b[k]) && p[k] <= a[k].max(b[k]))
}

/// Do the closed segments ab and cd share any point?
fn segments_meet(a: Vec2, b: Vec2, c: Vec2, d: Vec2) -> bool {
    let (c1, c2) = (turn(a, b, c), turn(a, b, d));
    let (c3, c4) = (turn(c, d, a), turn(c, d, b));
    (c1 * c2 < 0 && c3 * c4 < 0)
        || (c1 == 0 && between(a, b, c))
        || (c2 == 0 && between(a, b, d))
        || (c3 == 0 && between(c, d, a))
        || (c4 == 0 && between(c, d, b))
}

fn folds_back(a: Vec2, b: Vec2, c: Vec2) -> bool {
    turn(a, b, c) == 0 && (a[0] - b[0]) * (c[0] - b[0]) + (a[1] - b[1]) * (c[1] - b[1]) > 0.0
}

/// Do edges i and j touch anywhere they should not? Edge i runs from point i to point i + 1.
fn edges_conflict(points: &[Vec2], i: usize, j: usize) -> bool {
    let n = points.len();
    let (a, b) = (points[i], points[(i + 1) % n]);
    let (c, d) = (points[j], points[(j + 1) % n]);
    // Neighbours share one point by design. They conflict only when one folds back over the other.
    if (i + 1) % n == j {
        folds_back(a, b, d)
    } else if (j + 1) % n == i {
        folds_back(c, a, b)
    } else {
        segments_meet(a, b, c, d)
    }
}

/// Says what stops the points from being a simple polygon.
pub fn check_simple(points: &[Vec2]) -> Result<(), String> {
    let n = points.len();
    if n < 3 {
        return Err(format!("the polygon needs at least 3 points, it has {n}"));
    }
    if let Some(i) = (0..n).find(|&i| points[i] == points[(i + 1) % n]) {
        return Err(if i == n - 1 {
            "the last polygon point repeats the first; the polygon closes by itself, so remove it".into()
        } else {
            format!("polygon points {} and {} are the same", i + 1, i + 2)
        });
    }
    let (area, noise) = shoelace(points);
    if !area.is_finite() {
        return Err("the polygon is too large".into());
    }
    if area.abs() <= noise {
        return Err("the polygon has zero area".into());
    }
    // Sorted by left end, only edges that overlap in x need comparing.
    let low = |i: usize| points[i][0].min(points[(i + 1) % n][0]);
    let high = |i: usize| points[i][0].max(points[(i + 1) % n][0]);
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&i, &j| low(i).total_cmp(&low(j)));
    for (s, &i) in order.iter().enumerate() {
        for &j in order[s + 1..].iter().take_while(|&&j| low(j) <= high(i)) {
            if edges_conflict(points, i, j) {
                return Err(format!(
                    "the polygon crosses or touches itself (edge {} and edge {})",
                    i.min(j) + 1,
                    i.max(j) + 1
                ));
            }
        }
    }
    Ok(())
}

/// Splits a simple counter-clockwise polygon into triangles by cutting off ears. Points in the middle of
/// a straight side stay in the result (leaving them out would open the solid), and no triangle has zero
/// area. None when rounding defeats it.
pub fn triangulate(points: &[Vec2]) -> Option<Vec<[u32; 3]>> {
    let mut ring: Vec<usize> = (0..points.len()).collect();
    let mut out = Vec::with_capacity(points.len().saturating_sub(2));
    let (mut i, mut misses) = (0, 0);
    while ring.len() > 3 {
        let n = ring.len();
        i %= n;
        let ear = [ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]];
        if is_ear(points, &ring, ear) {
            out.push(ear.map(|v| v as u32));
            ring.remove(i);
            misses = 0;
        } else {
            misses += 1;
            if misses > n {
                return None;
            }
        }
        // Stepping on from a cut spreads the triangles instead of fanning them all from one point.
        i += 1;
    }
    let last: [usize; 3] = ring.try_into().ok()?;
    if turn(points[last[0]], points[last[1]], points[last[2]]) <= 0 {
        return None;
    }
    out.push(last.map(|v| v as u32));
    Some(out)
}

fn is_ear(points: &[Vec2], ring: &[usize], ear: [usize; 3]) -> bool {
    let [a, b, c] = ear.map(|v| points[v]);
    turn(a, b, c) > 0
        && !ring.iter().filter(|v| !ear.contains(v)).any(|&v| {
            let p = points[v];
            turn(a, b, p) >= 0 && turn(b, c, p) >= 0 && turn(c, a, p) >= 0
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area_of(points: &[Vec2], triangles: &[[u32; 3]]) -> f64 {
        triangles
            .iter()
            .map(|t| signed_area(&t.map(|v| points[v as usize])))
            .inspect(|a| assert!(*a > 0.0))
            .sum()
    }

    #[test]
    fn a_point_on_a_straight_side_is_kept() {
        let p = [[0.0, 0.0], [5.0, 0.0], [10.0, 0.0], [10.0, 4.0], [0.0, 4.0]];
        let t = triangulate(&p).expect("triangles");
        assert_eq!(t.len(), 3);
        assert!(t.iter().flatten().any(|&v| v == 1));
        assert!((area_of(&p, &t) - 40.0).abs() < 1e-12);
    }

    #[test]
    fn concave_shapes_are_split_inside_the_outline() {
        // A comb with three teeth.
        let mut p: Vec<Vec2> = vec![[0.0, 0.0], [50.0, 0.0]];
        for tooth in (0..3).rev() {
            let x = 20.0 * f64::from(tooth);
            p.extend([[x + 10.0, 30.0], [x + 0.5, 30.0]]);
            if tooth > 0 {
                p.extend([[x, 5.0], [x - 9.0, 5.0]]);
            }
        }
        assert_eq!(check_simple(&p), Ok(()));
        let t = triangulate(&p).expect("triangles");
        assert_eq!(t.len(), p.len() - 2);
        assert!((area_of(&p, &t) - signed_area(&p)).abs() < 1e-9);
    }

    #[test]
    fn bad_polygons_are_named() {
        let says = |p: &[Vec2], text: &str| {
            let e = check_simple(p).expect_err("must be refused");
            assert!(e.contains(text), "{e}");
        };
        says(&[[0.0, 0.0], [1.0, 0.0]], "at least 3");
        says(&[[0.0, 0.0], [1.0, 0.0], [1.0, 0.0], [0.0, 1.0]], "2 and 3 are the same");
        says(&[[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 0.0]], "repeats the first");
        says(&[[0.0, 0.0], [0.1, 0.1], [0.3, 0.3]], "zero area");
        says(&[[0.0, 0.0], [10.0, 0.0], [2.0, 10.0], [8.0, 10.0]], "crosses");
        // One corner touches the opposite side.
        says(&[[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [5.0, 0.0], [0.0, 10.0]], "touches");
        // A spike that folds back over its own edge.
        says(&[[0.0, 0.0], [10.0, 0.0], [5.0, 0.0], [5.0, 5.0]], "touches");
    }
}
