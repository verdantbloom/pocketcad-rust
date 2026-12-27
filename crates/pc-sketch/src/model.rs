use pc_geom::{Vec2, Vec3};

/// The one length, in mm, that separates "the same place" from "apart" throughout a sketch.
pub const SAME: f64 = 1e-6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plane {
    XY,
    XZ,
    YZ,
}

impl Plane {
    pub const ALL: [Self; 3] = [Self::XY, Self::XZ, Self::YZ];

    /// The word used in the file.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::XY => "XY",
            Self::XZ => "XZ",
            Self::YZ => "YZ",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.as_str() == name)
    }

    /// Where the sketch point (x, y) at height `w` along the normal is. The normal of XZ is -Y.
    pub fn place(self, [x, y]: Vec2, w: f64) -> Vec3 {
        match self {
            Self::XY => [x, y, w],
            Self::XZ => [x, -w, y],
            Self::YZ => [w, x, y],
        }
    }

    /// Sketch x, sketch y and height of a point in space.
    pub fn local(self, [x, y, z]: Vec3) -> Vec3 {
        match self {
            Self::XY => [x, y, z],
            Self::XZ => [x, z, -y],
            Self::YZ => [y, z, x],
        }
    }
}

/// Other entities are named by their position in `Sketch::entities`.
#[derive(Clone, Debug, PartialEq)]
pub enum EntityKind {
    Point { at: Vec2 },
    Line { a: usize, b: usize },
    Circle { center: usize, r: f64, segments: u32 },
    Arc { center: usize, start: usize, end: usize, segments: u32 },
}

impl EntityKind {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Point { .. } => "point",
            Self::Line { .. } => "line",
            Self::Circle { .. } => "circle",
            Self::Arc { .. } => "arc",
        }
    }

    fn slot(&self) -> Slot {
        match self {
            Self::Point { .. } => Slot::Point,
            Self::Line { .. } => Slot::Line,
            Self::Circle { .. } | Self::Arc { .. } => Slot::Curve,
        }
    }

    /// The points a line or arc runs between.
    pub fn ends(&self) -> Option<[usize; 2]> {
        match *self {
            Self::Line { a, b } => Some([a, b]),
            Self::Arc { start, end, .. } => Some([start, end]),
            _ => None,
        }
    }

    /// Every point this entity refers to.
    pub fn points(&self) -> Vec<usize> {
        match *self {
            Self::Point { .. } => vec![],
            Self::Line { a, b } => vec![a, b],
            Self::Circle { center, .. } => vec![center],
            Self::Arc { center, start, end, .. } => vec![center, start, end],
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entity {
    pub id: String,
    pub construction: bool,
    pub kind: EntityKind,
}

/// What one ref of a constraint may name. A curve is a circle or an arc.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Point,
    Line,
    Curve,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValueRule {
    None,
    Positive,
    Any,
}

macro_rules! constraint_types {
    ($($variant:ident $name:literal),* $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum ConstraintType { $($variant),* }

        impl ConstraintType {
            pub const ALL: &[Self] = &[$(Self::$variant),*];

            /// The word used in the file.
            pub fn as_str(self) -> &'static str {
                match self { $(Self::$variant => $name),* }
            }
        }
    };
}

constraint_types! {
    Coincident "coincident",
    PointOn "point_on",
    Horizontal "horizontal",
    Vertical "vertical",
    Parallel "parallel",
    Perpendicular "perpendicular",
    Equal "equal",
    Tangent "tangent",
    Symmetric "symmetric",
    Midpoint "midpoint",
    Fix "fix",
    Distance "distance",
    DistanceX "distance_x",
    DistanceY "distance_y",
    Radius "radius",
    Diameter "diameter",
    Angle "angle",
}

impl ConstraintType {
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|t| t.as_str() == name)
    }

    /// The lists of refs it takes, in their order.
    pub fn forms(self) -> &'static [&'static [Slot]] {
        use Slot::{Curve, Line, Point};
        match self {
            Self::Coincident | Self::DistanceX | Self::DistanceY => &[&[Point, Point]],
            Self::PointOn => &[&[Point, Line], &[Point, Curve]],
            Self::Horizontal | Self::Vertical => &[&[Line], &[Point, Point]],
            Self::Parallel | Self::Perpendicular | Self::Angle => &[&[Line, Line]],
            Self::Equal => &[&[Line, Line], &[Curve, Curve]],
            Self::Tangent => {
                &[&[Line, Curve], &[Curve, Curve], &[Line, Curve, Point], &[Curve, Curve, Point]]
            }
            Self::Symmetric => &[&[Point, Point, Line], &[Point, Point, Point]],
            Self::Midpoint => &[&[Point, Line]],
            Self::Fix => &[&[Point]],
            Self::Distance => &[&[Point, Point], &[Point, Line]],
            Self::Radius | Self::Diameter => &[&[Curve]],
        }
    }

    pub fn value_rule(self) -> ValueRule {
        match self {
            Self::Distance | Self::Radius | Self::Diameter => ValueRule::Positive,
            Self::DistanceX | Self::DistanceY | Self::Angle => ValueRule::Any,
            _ => ValueRule::None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Constraint {
    pub id: String,
    /// None for a type this app does not know. Such a constraint has no refs here and stops the solver.
    pub kind: Option<ConstraintType>,
    pub refs: Vec<usize>,
    /// Present on every driving constraint that needs one.
    pub value: Option<f64>,
    pub driving: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sketch {
    pub plane: Plane,
    pub offset: f64,
    pub entities: Vec<Entity>,
    pub constraints: Vec<Constraint>,
}

pub(crate) fn distance(a: Vec2, b: Vec2) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

impl Sketch {
    pub fn find(&self, id: &str) -> Option<usize> {
        self.entities.iter().position(|e| e.id == id)
    }

    pub fn find_constraint(&self, id: &str) -> Option<usize> {
        self.constraints.iter().position(|k| k.id == id)
    }

    /// Coordinates of a point. Every reference has been checked to name one.
    pub fn at(&self, point: usize) -> Vec2 {
        match self.entities[point].kind {
            EntityKind::Point { at } => at,
            _ => unreachable!("references to points are checked when a sketch is read"),
        }
    }

    /// Centre and radius of a circle or arc.
    pub fn round(&self, entity: usize) -> Option<(Vec2, f64)> {
        match self.entities[entity].kind {
            EntityKind::Circle { center, r, .. } => Some((self.at(center), r)),
            EntityKind::Arc { center, start, .. } => {
                Some((self.at(center), distance(self.at(center), self.at(start))))
            }
            _ => None,
        }
    }

    /// Start angle and sweep of an arc in radians; the sweep is counter-clockwise, above 0 and below a full turn.
    pub fn sweep(&self, center: usize, start: usize, end: usize) -> (f64, f64) {
        let ([cx, cy], [sx, sy], [ex, ey]) = (self.at(center), self.at(start), self.at(end));
        let from = (sy - cy).atan2(sx - cx);
        (from, ((ey - cy).atan2(ex - cx) - from).rem_euclid(std::f64::consts::TAU))
    }

    /// The first constraint of a type this app does not know. A sketch with one must not be solved.
    pub fn unknown_constraint(&self) -> Option<&Constraint> {
        self.constraints.iter().find(|k| k.kind.is_none())
    }

    /// What is wrong with a constraint's refs, without its value.
    pub fn check_refs(&self, kind: ConstraintType, refs: &[usize]) -> Result<(), String> {
        let fits = |form: &&[Slot]| {
            form.len() == refs.len()
                && form.iter().zip(refs).all(|(s, &r)| *s == self.entities[r].kind.slot())
        };
        if !kind.forms().iter().any(fits) {
            let names: Vec<_> = refs.iter().map(|&r| self.entities[r].kind.name()).collect();
            let given = if names.is_empty() { "nothing".into() } else { names.join(", ") };
            return Err(format!("\"{}\" does not take {given}", kind.as_str()));
        }
        if kind == ConstraintType::Tangent {
            let ends = |r: usize| self.entities[r].kind.ends().unwrap_or([usize::MAX; 2]);
            let (one, two) = (ends(refs[0]), ends(refs[1]));
            match refs.get(2) {
                Some(p) if !one.contains(p) && !two.contains(p) => {
                    return Err("the third ref must be an end point of one of the two curves".into());
                }
                None if one.iter().any(|p| *p != usize::MAX && two.contains(p)) => {
                    return Err("the curves share an end point, which must be the third ref".into());
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// Everything about sizes that makes a sketch invalid, as (entity, what is wrong).
    pub fn check_sizes(&self) -> Vec<(usize, String)> {
        let mut out = Vec::new();
        for (i, e) in self.entities.iter().enumerate() {
            // Written so that NaN fails.
            let long = |d: f64| d > SAME && d.is_finite();
            match e.kind {
                EntityKind::Point { .. } => {}
                EntityKind::Line { a, b } => {
                    if !long(distance(self.at(a), self.at(b))) {
                        out.push((i, "the line has no length".into()));
                    }
                }
                EntityKind::Circle { r, .. } => {
                    if !long(r) {
                        out.push((i, format!("\"r\" must be greater than 0, not {r}")));
                    }
                }
                EntityKind::Arc { center, start, end, .. } => {
                    let (c, s, t) = (self.at(center), self.at(start), self.at(end));
                    let (one, two) = (distance(c, s), distance(c, t));
                    if !long(one) {
                        out.push((i, "the arc has no radius".into()));
                    } else if !long(distance(s, t)) {
                        out.push((i, "the ends of the arc are in the same place; use a circle".into()));
                    } else if !((one - two).abs() <= SAME) {
                        out.push((i, format!("its start and end are {one} and {two} mm from the center")));
                    }
                }
            }
        }
        out
    }

    /// A line that a new size of a rounded or bevelled corner has turned around, compared with the sketch `before`.
    /// The solver is content with that, as a line stands for one without ends, but the size was too large for it.
    pub fn overrun(&self, before: &Self, constraint: usize) -> Option<usize> {
        use ConstraintType as T;
        let k = &self.constraints[constraint];
        let points = match (k.kind?, &k.refs[..]) {
            (T::Radius | T::Diameter, [arc]) => self.entities[*arc].kind.ends()?,
            (T::Distance, &[p, q]) => [p, q],
            _ => return None,
        };
        // Of the lines that end in one of these points, those that such a corner cuts short.
        let cut = |l: usize| {
            self.constraints.iter().any(|k| match (k.kind, &k.refs[..]) {
                (Some(T::Tangent), &[line, _, p]) => line == l && points.contains(&p),
                (Some(T::PointOn), &[p, line]) => line == l && points.contains(&p),
                _ => false,
            })
        };
        (0..self.entities.len().min(before.entities.len())).find(|&l| {
            let EntityKind::Line { a, b } = self.entities[l].kind else {
                return false;
            };
            let along = |s: &Self| [s.at(b)[0] - s.at(a)[0], s.at(b)[1] - s.at(a)[1]];
            let (u, v) = (along(before), along(self));
            (points.contains(&a) || points.contains(&b)) && cut(l) && u[0] * v[0] + u[1] * v[1] <= 0.0
        })
    }

    /// Puts the refs of a selection into the order `kind` takes them in, keeping the order of refs of the same sort.
    /// Adds the shared end point that `tangent` needs, and takes the ends of a line for a length. None when the
    /// selection does not fit.
    pub fn arrange(&self, kind: ConstraintType, selection: &[usize]) -> Option<Vec<usize>> {
        use ConstraintType as T;
        let mut chosen = selection.to_vec();
        if let (T::Distance | T::DistanceX | T::DistanceY, [line]) = (kind, selection)
            && let EntityKind::Line { a, b } = self.entities[*line].kind
        {
            chosen = vec![a, b];
        }
        if let (T::Tangent, [one, two]) = (kind, selection) {
            chosen.extend(self.joint(*one, *two));
        }
        for form in kind.forms().iter().filter(|f| f.len() == chosen.len()) {
            let mut left = chosen.clone();
            let refs: Vec<usize> = form
                .iter()
                .map_while(|slot| {
                    let i = left.iter().position(|&r| self.entities[r].kind.slot() == *slot)?;
                    Some(left.remove(i))
                })
                .collect();
            if refs.len() == form.len() && self.check_refs(kind, &refs).is_ok() {
                return Some(refs);
            }
        }
        None
    }

    /// The end point where two curves meet: a shared one, or two in the same place.
    fn joint(&self, one: usize, two: usize) -> Option<usize> {
        let (one, two) = (self.entities[one].kind.ends()?, self.entities[two].kind.ends()?);
        one.into_iter().find(|p| two.contains(p)).or_else(|| {
            one.into_iter().find(|&p| two.iter().any(|&q| distance(self.at(p), self.at(q)) <= SAME))
        })
    }

    /// The size a dimension shows: what its value would be if it were satisfied now.
    pub fn measure(&self, kind: ConstraintType, refs: &[usize]) -> Option<f64> {
        use ConstraintType as T;
        let line = |l: usize| match self.entities[l].kind {
            EntityKind::Line { a, b } => {
                let (a, b) = (self.at(a), self.at(b));
                Some((a, [b[0] - a[0], b[1] - a[1]]))
            }
            _ => None,
        };
        match kind {
            T::Distance => match self.entities[refs[1]].kind {
                EntityKind::Point { at } => Some(distance(self.at(refs[0]), at)),
                _ => {
                    let (a, d) = line(refs[1])?;
                    let p = self.at(refs[0]);
                    Some(((d[0] * (p[1] - a[1]) - d[1] * (p[0] - a[0])) / d[0].hypot(d[1])).abs())
                }
            },
            T::DistanceX => Some(self.at(refs[1])[0] - self.at(refs[0])[0]),
            T::DistanceY => Some(self.at(refs[1])[1] - self.at(refs[0])[1]),
            T::Radius => Some(self.round(refs[0])?.1),
            T::Diameter => Some(2.0 * self.round(refs[0])?.1),
            T::Angle => {
                let ((_, u), (_, v)) = (line(refs[0])?, line(refs[1])?);
                Some((u[0] * v[1] - u[1] * v[0]).atan2(u[0] * v[0] + u[1] * v[1]).to_degrees())
            }
            _ => None,
        }
    }
}
