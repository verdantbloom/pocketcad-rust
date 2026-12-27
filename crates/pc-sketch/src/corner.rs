//! Rounding or bevelling the corner of two lines. This only finds the places of the new points; the entities and
//! constraints are made where the sketch is written.

use pc_geom::Vec2;

use crate::model::{ConstraintType, EntityKind, SAME, Sketch, distance};
use crate::solver::{SOLVED, analyse};

/// What to do to a corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CornerCut {
    Fillet {
        r: f64,
        segments: u32,
    },
    /// `d` along the first line, `d2` along the second.
    Chamfer {
        d: f64,
        d2: f64,
    },
}

/// Why a corner cannot be cut, in the order in which they are judged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CornerFault {
    Locked,
    Unsolved,
    Corner,
    Angle,
    Size,
    Tangent,
}

impl CornerFault {
    /// The word used in the shared format.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Locked => "locked",
            Self::Unsolved => "unsolved",
            Self::Corner => "corner",
            Self::Angle => "angle",
            Self::Size => "size",
            Self::Tangent => "tangent",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CornerPlan {
    /// The end of each line at the corner; both may be one point.
    pub ends: [usize; 2],
    /// Where the lines end instead.
    pub tips: [Vec2; 2],
    /// The centre of a fillet.
    pub center: Option<Vec2>,
    /// The arc runs from the first line to the second, or else the other way.
    pub forward: bool,
}

/// The end of each line at the corner they share: one point, or two that a driving `coincident` joins directly.
/// Nothing else that is drawn may end there.
pub fn shared_corner(sketch: &Sketch, lines: [usize; 2]) -> Option<[usize; 2]> {
    let line = |l: usize| match &sketch.entities[l] {
        e if e.construction => None,
        e => matches!(e.kind, EntityKind::Line { .. }).then(|| e.kind.ends())?,
    };
    let (one, two) = (line(lines[0])?, line(lines[1])?);
    let joined = |p: usize, q: usize| {
        sketch.constraints.iter().any(|k| {
            let joins = k.refs == [p, q] || k.refs == [q, p];
            k.kind == Some(ConstraintType::Coincident) && k.driving && joins
        })
    };
    let pairs = one.into_iter().flat_map(|p| two.map(|q| [p, q]));
    let mut pairs = pairs.filter(|&[p, q]| p == q || joined(p, q));
    let (Some(ends), None) = (pairs.next(), pairs.next()) else {
        return None;
    };
    let drawn = sketch.entities.iter().filter(|e| !e.construction).filter_map(|e| e.kind.ends());
    (drawn.flatten().filter(|p| ends.contains(p)).count() == 2).then_some(ends)
}

/// The setback of a fillet on both lines, or the sizes of a chamfer.
fn setbacks(cut: CornerCut, [u, v]: [Vec2; 2]) -> [f64; 2] {
    match cut {
        CornerCut::Fillet { r, .. } => {
            [r * (1.0 + u[0] * v[0] + u[1] * v[1]) / (u[0] * v[1] - u[1] * v[0]).abs(); 2]
        }
        CornerCut::Chamfer { d, d2 } => [d, d2],
    }
}

/// The length of each line, and the unit vectors along them away from the corner.
fn arms(sketch: &Sketch, lines: [usize; 2], ends: [usize; 2]) -> ([f64; 2], [Vec2; 2]) {
    let arm = |k: usize| {
        let [a, b] = sketch.entities[lines[k]].kind.ends().expect("checked to be a line");
        let (from, to) = (sketch.at(ends[k]), sketch.at(if a == ends[k] { b } else { a }));
        let size = distance(from, to);
        (size, [(to[0] - from[0]) / size, (to[1] - from[1]) / size])
    };
    let (one, two) = (arm(0), arm(1));
    ([one.0, two.0], [one.1, two.1])
}

/// Where the parts of a rounded or bevelled corner go. Nothing old moves.
pub fn plan_corner(sketch: &Sketch, lines: [usize; 2], cut: CornerCut) -> Result<CornerPlan, CornerFault> {
    if sketch.unknown_constraint().is_some() {
        return Err(CornerFault::Locked);
    }
    if !(analyse(sketch).worst <= SOLVED) {
        return Err(CornerFault::Unsolved);
    }
    let ends = shared_corner(sketch, lines).ok_or(CornerFault::Corner)?;
    let (room, along) = arms(sketch, lines, ends);
    let [u, v] = along;
    let sine = u[0] * v[1] - u[1] * v[0];
    if !(sine.abs() >= 1_f64.to_radians().sin()) {
        return Err(CornerFault::Angle);
    }
    let back = setbacks(cut, along);
    let r = if let CornerCut::Fillet { r, .. } = cut { r } else { f64::INFINITY };
    if !(r > SAME && (0..2).all(|k| back[k] > SAME && room[k] - back[k] > SAME)) {
        return Err(CornerFault::Size);
    }
    let held = sketch.constraints.iter().any(|k| {
        k.kind == Some(ConstraintType::Tangent)
            && matches!(k.refs[..], [a, b, p] if ends.contains(&p) && (lines.contains(&a) || lines.contains(&b)))
    });
    if held {
        return Err(CornerFault::Tangent);
    }
    let tip = sketch.at(ends[0]);
    let tips = [(back[0], u), (back[1], v)].map(|(t, w)| [tip[0] + t * w[0], tip[1] + t * w[1]]);
    let left = if sine > 0.0 { 1.0 } else { -1.0 };
    let center = matches!(cut, CornerCut::Fillet { .. })
        .then(|| [tips[0][0] - left * r * u[1], tips[0][1] + left * r * u[0]]);
    Ok(CornerPlan { ends, tips, center, forward: sine < 0.0 })
}

/// A size to start with for the corner: a round number that leaves most of both lines.
pub fn corner_size(sketch: &Sketch, lines: [usize; 2], fillet: bool) -> Option<f64> {
    let ends = shared_corner(sketch, lines)?;
    let (room, along) = arms(sketch, lines, ends);
    let one = if fillet { setbacks(CornerCut::Fillet { r: 1.0, segments: 1 }, along)[0] } else { 1.0 };
    let most = room[0].min(room[1]) / one / 3.0;
    let size = [5.0, 2.0, 1.0, 0.5, 0.2, 0.1].into_iter().find(|s| *s <= most).unwrap_or(most);
    (size.is_finite() && size > SAME).then_some(size)
}
