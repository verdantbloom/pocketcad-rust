//! The equations of a sketch, each with its exact derivatives. A `Dual` is a number that carries its derivatives by
//! the few unknowns one equation has, so every rule below is written once, as in the format's table.

use std::ops::{Add, Mul, Sub};

use crate::model::{ConstraintType as T, EntityKind, Sketch};

/// No equation has more unknowns: two arcs and a line's worth of points.
const MOST: usize = 10;

#[derive(Clone, Copy)]
struct Dual {
    v: f64,
    d: [f64; MOST],
}

impl Dual {
    /// f(self, other), given its value and its derivatives by both.
    fn join(self, other: Self, v: f64, by_self: f64, by_other: f64) -> Self {
        Self { v, d: std::array::from_fn(|k| by_self * self.d[k] + by_other * other.d[k]) }
    }

    fn scale(self, by: f64) -> Self {
        Self { v: self.v * by, d: self.d.map(|x| x * by) }
    }

    fn minus(self, constant: f64) -> Self {
        Self { v: self.v - constant, ..self }
    }

    fn over(self, other: Self) -> Self {
        let v = self.v / other.v;
        self.join(other, v, 1.0 / other.v, -v / other.v)
    }
}

impl Add for Dual {
    type Output = Self;
    fn add(self, o: Self) -> Self {
        self.join(o, self.v + o.v, 1.0, 1.0)
    }
}

impl Sub for Dual {
    type Output = Self;
    fn sub(self, o: Self) -> Self {
        self.join(o, self.v - o.v, 1.0, -1.0)
    }
}

impl Mul for Dual {
    type Output = Self;
    fn mul(self, o: Self) -> Self {
        self.join(o, self.v * o.v, o.v, self.v)
    }
}

type Pair = [Dual; 2];

fn from_to(a: Pair, b: Pair) -> Pair {
    [b[0] - a[0], b[1] - a[1]]
}

fn dot(a: Pair, b: Pair) -> Dual {
    a[0] * b[0] + a[1] * b[1]
}

fn cross(a: Pair, b: Pair) -> Dual {
    a[0] * b[1] - a[1] * b[0]
}

fn length([x, y]: Pair) -> Dual {
    let v = x.v.hypot(y.v);
    // The length of nothing has no derivative. Growing along x is as good as any, and lets a solver move on.
    if v == 0.0 { Dual { v, d: x.d } } else { x.join(y, v, x.v / v, y.v / v) }
}

/// Position of the x of a point among the unknowns; y follows it.
#[derive(Clone, Copy, Debug)]
struct Point(usize);

#[derive(Clone, Copy, Debug)]
struct Line {
    a: Point,
    b: Point,
}

/// A circle, or the full circle an arc is part of.
#[derive(Clone, Copy, Debug)]
struct Round {
    center: Point,
    radius: Radius,
}

#[derive(Clone, Copy, Debug)]
enum Radius {
    Unknown(usize),
    To(Point),
}

#[derive(Clone, Copy, Debug)]
enum Touch {
    Outside,
    /// The second one is inside the first.
    InFirst,
    InSecond,
}

#[derive(Clone, Copy, Debug)]
enum Rule {
    /// Sum of factor * unknown, minus a constant. Unused places have factor 0.
    Linear([(usize, f64); 3], f64),
    /// Distance of a point from a line, on the side given by the sign, minus a constant.
    Beside(Point, Line, f64, f64),
    /// Distance of the centre from the line, on the side given by the sign, minus the radius.
    LineTouches(Line, Round, f64),
    OnRound(Point, Round),
    Distance(Point, Point, f64),
    Parallel(Line, Line),
    Perpendicular(Line, Line),
    EqualLength(Line, Line),
    EqualRadius(Round, Round),
    RoundsTouch(Round, Round, Touch),
    /// The line runs square to the radius at the point.
    LineLeaves(Line, Round, Point),
    /// Both radii at the point are in line.
    RoundsMeet(Round, Round, Point),
    /// The middle of two points is on the line.
    MiddleOn(Point, Point, Line),
    /// The way from one point to the other is square to the line.
    Across(Point, Point, Line),
    Radius(Round, f64, f64),
    Angle(Line, Line, f64),
}

/// The value of a residual and its derivatives, as (unknown, derivative).
pub struct Row {
    pub value: f64,
    by: [(usize, f64); MOST],
    count: usize,
}

impl Row {
    pub fn derivatives(&self) -> &[(usize, f64)] {
        &self.by[..self.count]
    }
}

/// Collects the unknowns that one equation uses.
struct Reader<'a> {
    all: &'a [f64],
    used: [usize; MOST],
    count: usize,
}

impl Reader<'_> {
    fn number(&mut self, unknown: usize) -> Dual {
        let known = self.used[..self.count].iter().position(|&u| u == unknown);
        let place = known.unwrap_or_else(|| {
            self.used[self.count] = unknown;
            self.count += 1;
            self.count - 1
        });
        let mut d = [0.0; MOST];
        d[place] = 1.0;
        Dual { v: self.all[unknown], d }
    }

    fn point(&mut self, p: Point) -> Pair {
        [self.number(p.0), self.number(p.0 + 1)]
    }

    fn between(&mut self, a: Point, b: Point) -> Pair {
        let (a, b) = (self.point(a), self.point(b));
        from_to(a, b)
    }

    fn along(&mut self, l: Line) -> Pair {
        self.between(l.a, l.b)
    }

    fn radius(&mut self, k: Round) -> Dual {
        match k.radius {
            Radius::Unknown(r) => self.number(r),
            Radius::To(start) => length(self.between(k.center, start)),
        }
    }

    /// Signed distance of a point from a line, positive on the left.
    fn beside(&mut self, p: Pair, l: Line) -> Dual {
        let d = self.along(l);
        let a = self.point(l.a);
        cross(d, from_to(a, p)).over(length(d))
    }

    fn middle(&mut self, p: Point, q: Point) -> Pair {
        let (p, q) = (self.point(p), self.point(q));
        [(p[0] + q[0]).scale(0.5), (p[1] + q[1]).scale(0.5)]
    }
}

impl Rule {
    fn read(&self, r: &mut Reader<'_>) -> Dual {
        match *self {
            Self::Linear(terms, constant) => {
                let mut sum = Dual { v: -constant, d: [0.0; MOST] };
                for (unknown, factor) in terms.into_iter().filter(|t| t.1 != 0.0) {
                    sum = sum + r.number(unknown).scale(factor);
                }
                sum
            }
            Self::Beside(p, l, sign, away) => {
                let p = r.point(p);
                r.beside(p, l).scale(sign).minus(away)
            }
            Self::LineTouches(l, k, sign) => {
                let c = r.point(k.center);
                r.beside(c, l).scale(sign) - r.radius(k)
            }
            Self::OnRound(p, k) => length(r.between(k.center, p)) - r.radius(k),
            Self::Distance(p, q, value) => length(r.between(p, q)).minus(value),
            Self::Parallel(l, m) => {
                let (u, v) = (r.along(l), r.along(m));
                cross(u, v).over(length(u) * length(v))
            }
            Self::Perpendicular(l, m) => {
                let (u, v) = (r.along(l), r.along(m));
                dot(u, v).over(length(u) * length(v))
            }
            Self::EqualLength(l, m) => length(r.along(m)) - length(r.along(l)),
            Self::EqualRadius(k, m) => r.radius(m) - r.radius(k),
            Self::RoundsTouch(k, m, how) => {
                let gap = length(r.between(k.center, m.center));
                let (one, two) = (r.radius(k), r.radius(m));
                match how {
                    Touch::Outside => gap - (one + two),
                    Touch::InFirst => gap - (one - two),
                    Touch::InSecond => gap - (two - one),
                }
            }
            Self::LineLeaves(l, k, p) => {
                let (d, u) = (r.along(l), r.between(k.center, p));
                dot(d, u).over(length(d) * length(u))
            }
            Self::RoundsMeet(k, m, p) => {
                let (u, v) = (r.between(k.center, p), r.between(m.center, p));
                cross(u, v).over(length(u) * length(v))
            }
            Self::MiddleOn(p, q, l) => {
                let middle = r.middle(p, q);
                r.beside(middle, l)
            }
            Self::Across(p, q, l) => {
                let (d, way) = (r.along(l), r.between(p, q));
                dot(d, way).over(length(d))
            }
            Self::Radius(k, times, value) => r.radius(k).scale(times).minus(value),
            Self::Angle(l, m, value) => {
                let (u, v) = (r.along(l), r.along(m));
                let (s, c) = (cross(u, v), dot(u, v));
                let square = s.v * s.v + c.v * c.v;
                let turn = std::f64::consts::TAU;
                let off = s.v.atan2(c.v) - value;
                s.join(c, off - turn * (off / turn).round(), c.v / square, -s.v / square)
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct Equation {
    /// Position of the constraint it belongs to. None for the equation every arc brings along.
    pub owner: Option<usize>,
    rule: Rule,
}

impl Equation {
    pub fn row(&self, all: &[f64]) -> Row {
        let mut reader = Reader { all, used: [0; MOST], count: 0 };
        let result = self.rule.read(&mut reader);
        let by = std::array::from_fn(|k| (reader.used[k], result.d[k]));
        Row { value: result.v, by, count: reader.count }
    }
}

/// The unknowns of a sketch: x and y of every point and r of every circle, in the order of the entities.
#[derive(Clone, Debug)]
pub struct Unknowns {
    /// Position of the first unknown of each entity; meaningless for lines and arcs.
    pub first: Vec<usize>,
    pub count: usize,
}

impl Unknowns {
    pub fn of(sketch: &Sketch) -> Self {
        let mut count = 0;
        let first = sketch
            .entities
            .iter()
            .map(|e| {
                let own = count;
                count += match e.kind {
                    EntityKind::Point { .. } => 2,
                    EntityKind::Circle { .. } => 1,
                    _ => 0,
                };
                own
            })
            .collect();
        Self { first, count }
    }

    pub fn read(&self, sketch: &Sketch) -> Vec<f64> {
        let mut out = Vec::with_capacity(self.count);
        for e in &sketch.entities {
            match e.kind {
                EntityKind::Point { at } => out.extend(at),
                EntityKind::Circle { r, .. } => out.push(r),
                _ => {}
            }
        }
        out
    }

    pub fn write(&self, sketch: &mut Sketch, values: &[f64]) {
        for (e, &i) in sketch.entities.iter_mut().zip(&self.first) {
            match &mut e.kind {
                EntityKind::Point { at } => *at = [values[i], values[i + 1]],
                EntityKind::Circle { r, .. } => *r = values[i],
                _ => {}
            }
        }
    }
}

/// The equations of a sketch whose constraints are all known. Sides, and the places held by `fix`, are those of the
/// coordinates now in the sketch.
pub fn equations(sketch: &Sketch, unknowns: &Unknowns) -> Vec<Equation> {
    let first = |e: usize| unknowns.first[e];
    let point = |e: usize| Point(first(e));
    let line = |e: usize| match sketch.entities[e].kind {
        EntityKind::Line { a, b } => Line { a: point(a), b: point(b) },
        _ => unreachable!("refs are checked when a sketch is read"),
    };
    let round = |e: usize| match sketch.entities[e].kind {
        EntityKind::Circle { center, .. } => {
            Round { center: point(center), radius: Radius::Unknown(first(e)) }
        }
        EntityKind::Arc { center, start, .. } => {
            Round { center: point(center), radius: Radius::To(point(start)) }
        }
        _ => unreachable!("refs are checked when a sketch is read"),
    };
    let is_point = |e: usize| matches!(sketch.entities[e].kind, EntityKind::Point { .. });
    let is_line = |e: usize| matches!(sketch.entities[e].kind, EntityKind::Line { .. });
    let values = unknowns.read(sketch);
    let now = |rule: Rule| Equation { owner: None, rule }.row(&values).value;
    // A side of 0 counts as the left one.
    let side = |s: f64| if s < 0.0 { -1.0 } else { 1.0 };
    // b - a - constant, for one coordinate.
    let apart = |a: usize, b: usize, constant: f64| Rule::Linear([(b, 1.0), (a, -1.0), (0, 0.0)], constant);
    // p - (a + b) / 2, for one coordinate.
    let halfway = |p: usize, a: usize, b: usize| Rule::Linear([(p, 1.0), (a, -0.5), (b, -0.5)], 0.0);
    let hold = |x: usize| Rule::Linear([(x, 1.0), (0, 0.0), (0, 0.0)], values[x]);

    let mut out = Vec::new();
    for e in &sketch.entities {
        if let EntityKind::Arc { center, start, end, .. } = e.kind {
            let k = Round { center: point(center), radius: Radius::To(point(start)) };
            out.push(Equation { owner: None, rule: Rule::OnRound(point(end), k) });
        }
    }
    for (owner, k) in sketch.constraints.iter().enumerate().filter(|(_, k)| k.driving) {
        let Some(kind) = k.kind else { continue };
        let r = &k.refs;
        let value = k.value.unwrap_or_default();
        let (one, two) = match kind {
            T::Coincident => {
                let (p, q) = (first(r[0]), first(r[1]));
                (apart(p, q, 0.0), Some(apart(p + 1, q + 1, 0.0)))
            }
            T::PointOn if is_line(r[1]) => (Rule::Beside(point(r[0]), line(r[1]), 1.0, 0.0), None),
            T::PointOn => (Rule::OnRound(point(r[0]), round(r[1])), None),
            T::Horizontal | T::Vertical => {
                let (Point(p), Point(q)) = match r[..] {
                    [l] => (line(l).a, line(l).b),
                    _ => (point(r[0]), point(r[1])),
                };
                let axis = usize::from(kind == T::Horizontal);
                (apart(p + axis, q + axis, 0.0), None)
            }
            T::Parallel => (Rule::Parallel(line(r[0]), line(r[1])), None),
            T::Perpendicular => (Rule::Perpendicular(line(r[0]), line(r[1])), None),
            T::Equal if is_line(r[0]) => (Rule::EqualLength(line(r[0]), line(r[1])), None),
            T::Equal => (Rule::EqualRadius(round(r[0]), round(r[1])), None),
            T::Tangent => (
                match (is_line(r[0]), r.get(2)) {
                    (true, Some(&p)) => Rule::LineLeaves(line(r[0]), round(r[1]), point(p)),
                    (false, Some(&p)) => Rule::RoundsMeet(round(r[0]), round(r[1]), point(p)),
                    (true, None) => {
                        let (l, k) = (line(r[0]), round(r[1]));
                        Rule::LineTouches(l, k, side(now(Rule::Beside(k.center, l, 1.0, 0.0))))
                    }
                    (false, None) => {
                        let (k, m) = (round(r[0]), round(r[1]));
                        let bigger = now(Rule::EqualRadius(m, k));
                        let inside = if bigger < 0.0 { Touch::InSecond } else { Touch::InFirst };
                        let off = |how| now(Rule::RoundsTouch(k, m, how)).abs();
                        let how = if off(inside) < off(Touch::Outside) { inside } else { Touch::Outside };
                        Rule::RoundsTouch(k, m, how)
                    }
                },
                None,
            ),
            T::Symmetric if is_point(r[2]) => {
                let (p, q, m) = (first(r[0]), first(r[1]), first(r[2]));
                (halfway(m, p, q), Some(halfway(m + 1, p + 1, q + 1)))
            }
            T::Symmetric => {
                let (p, q, l) = (point(r[0]), point(r[1]), line(r[2]));
                (Rule::MiddleOn(p, q, l), Some(Rule::Across(p, q, l)))
            }
            T::Midpoint => {
                let (p, Line { a, b }) = (first(r[0]), line(r[1]));
                (halfway(p, a.0, b.0), Some(halfway(p + 1, a.0 + 1, b.0 + 1)))
            }
            T::Fix => (hold(first(r[0])), Some(hold(first(r[0]) + 1))),
            T::Distance if is_point(r[1]) => (Rule::Distance(point(r[0]), point(r[1]), value), None),
            T::Distance => {
                let (p, l) = (point(r[0]), line(r[1]));
                (Rule::Beside(p, l, side(now(Rule::Beside(p, l, 1.0, 0.0))), value), None)
            }
            T::DistanceX => (apart(first(r[0]), first(r[1]), value), None),
            T::DistanceY => (apart(first(r[0]) + 1, first(r[1]) + 1, value), None),
            T::Radius => (Rule::Radius(round(r[0]), 1.0, value), None),
            T::Diameter => (Rule::Radius(round(r[0]), 2.0, value), None),
            T::Angle => (Rule::Angle(line(r[0]), line(r[1]), value.to_radians()), None),
        };
        out.extend([Some(one), two].into_iter().flatten().map(|rule| Equation { owner: Some(owner), rule }));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every rule against differences of its own values.
    #[test]
    fn derivatives_are_exact() {
        let at = |i: usize| Point(2 * i);
        let line = |i| Line { a: at(i), b: at(i + 1) };
        let arc = |i| Round { center: at(i), radius: Radius::To(at(i + 1)) };
        let circle = Round { center: at(5), radius: Radius::Unknown(12) };
        let values = [3.0, 1.0, 12.0, 5.0, -4.0, 7.0, 2.0, -6.0, 9.0, 9.5, -8.0, 0.5, 4.0];
        for rule in [
            Rule::Linear([(0, 1.0), (3, -0.5), (5, -0.5)], 2.0),
            Rule::Beside(at(4), line(0), -1.0, 2.0),
            Rule::LineTouches(line(0), circle, 1.0),
            Rule::LineTouches(line(0), arc(2), -1.0),
            Rule::OnRound(at(0), circle),
            Rule::OnRound(at(4), arc(2)),
            Rule::Distance(at(1), at(3), 7.0),
            Rule::Parallel(line(0), line(2)),
            // Two lines that share a point.
            Rule::Perpendicular(line(0), line(1)),
            Rule::EqualLength(line(0), line(3)),
            Rule::EqualRadius(circle, arc(0)),
            Rule::RoundsTouch(circle, arc(0), Touch::Outside),
            Rule::RoundsTouch(circle, arc(0), Touch::InFirst),
            Rule::RoundsTouch(arc(2), arc(0), Touch::InSecond),
            Rule::LineLeaves(line(1), arc(3), at(1)),
            Rule::RoundsMeet(arc(0), arc(2), at(1)),
            Rule::MiddleOn(at(0), at(1), line(2)),
            Rule::Across(at(0), at(1), line(2)),
            Rule::Radius(arc(1), 2.0, 5.0),
            Rule::Angle(line(0), line(2), 1.0),
        ] {
            let equation = Equation { owner: None, rule };
            let row = equation.row(&values);
            let mut exact = [0.0; 13];
            row.derivatives().iter().for_each(|&(u, d)| exact[u] += d);
            for u in 0..13 {
                let shifted = |by: f64| {
                    let mut v = values;
                    v[u] += by;
                    equation.row(&v).value
                };
                let rough = (shifted(1e-5) - shifted(-1e-5)) / 2e-5;
                assert!((rough - exact[u]).abs() < 1e-8, "{rule:?} by {u}: {} and {rough}", exact[u]);
            }
        }
    }
}
