//! Prisms with rounded or bevelled rims, built as stacked sections. No boolean is needed.

use pc_doc::{Cut, Diagnostic, Document, Edges, ErrorCode, Place, Rim, Shape};
use pc_geom::angle::{cos_deg, sin_deg};
use pc_geom::polygon::{Loop, Region, contains, signed_area};
use pc_geom::{Face, Mesh, Vec2, Vec3, primitives};
use pc_sketch::{Plane, SAME, Sketch, contact, profile};

/// Heights closer than this, in mm, are one level.
const LEVEL: f64 = 1e-9;

/// The outline of a box, cylinder, extrude or pad, with the names of its sides. The solid is to the left of every
/// edge. Heights count from the ground, or for a pad from its sketch.
pub struct Prism<'a> {
    pub regions: Vec<Region>,
    pub low: f64,
    pub high: f64,
    source: Source<'a>,
}

enum Source<'a> {
    Pad(&'a Sketch),
    Box,
    Cylinder,
    Extrude(usize),
}

const BOX: [(&str, Face); 4] =
    [("y-", Face::YMin), ("x+", Face::XMax), ("y+", Face::YMax), ("x-", Face::XMin)];

/// Whether a length counts as more than nothing. NaN does not.
fn is_some(length: f64) -> bool {
    length > SAME
}

fn rings(regions: &[Region]) -> impl Iterator<Item = &Loop> {
    regions.iter().flat_map(Region::rings)
}

impl<'a> Prism<'a> {
    /// The prism at `index`. A pad of a sketch without a usable outline has none.
    pub fn new(doc: &'a Document, index: usize) -> Result<Self, Diagnostic> {
        let feature = &doc.features()[index];
        let solid = |outer, high, source| {
            let regions = vec![Region { outer, holes: vec![] }];
            Self { regions, low: 0.0, high, source }
        };
        Ok(match &feature.shape {
            Shape::Box { size: [x, y, z] } => {
                let corners = [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)];
                let points = corners.map(|(u, v)| [u * x, v * y]).to_vec();
                solid(Loop { points, sides: vec![0, 1, 2, 3] }, *z, Source::Box)
            }
            Shape::Cylinder { r, h, segments } => {
                let at = |k: u32| 360.0 * f64::from(k) / f64::from(*segments);
                let points = (0..*segments).map(|k| [r * cos_deg(at(k)), r * sin_deg(at(k))]).collect();
                solid(Loop { points, sides: vec![0; *segments as usize] }, *h, Source::Cylinder)
            }
            Shape::Extrude { points, h } => {
                let sides = (0..points.len() as u32).collect();
                let ring = Loop { points: points.clone(), sides }.turned(signed_area(points) < 0.0);
                solid(ring, *h, Source::Extrude(points.len()))
            }
            Shape::Pad { sketch: id, h, h2 } => {
                let sketch = doc.position(id).and_then(|i| doc.sketch(i)).expect("checked to be a sketch");
                let regions = profile(sketch).map_err(|e| {
                    let message = format_args!("sketch \"{id}\" cannot be padded: {}.", e.message);
                    Diagnostic::feature(ErrorCode::Profile, &feature.id, message)
                })?;
                Self { regions, low: -h2, high: *h, source: Source::Pad(sketch) }
            }
            _ => unreachable!("not a prism"),
        })
    }

    pub fn rings(&self) -> impl Iterator<Item = &Loop> {
        rings(&self.regions)
    }

    /// The name of a side in the file.
    pub fn name(&self, side: u32) -> String {
        match self.source {
            Source::Pad(sketch) => sketch.entities[side as usize].id.clone(),
            Source::Box => BOX[side as usize].0.into(),
            Source::Cylinder => "side".into(),
            Source::Extrude(_) => side.to_string(),
        }
    }

    /// The side of a name in the file, if the outline has it.
    fn side(&self, name: &str) -> Option<u32> {
        let side = match self.source {
            Source::Pad(sketch) => sketch.find(name)? as u32,
            Source::Box => BOX.iter().position(|(n, _)| *n == name)? as u32,
            Source::Cylinder => (name == "side").then_some(0)?,
            Source::Extrude(n) => (0..n as u32).find(|k| k.to_string() == name)?,
        };
        self.rings().any(|r| r.sides.contains(&side)).then_some(side)
    }

    pub fn place(&self, p: Vec2, w: f64) -> Vec3 {
        match self.source {
            Source::Pad(sketch) => sketch.plane.place(p, sketch.offset + w),
            _ => Plane::XY.place(p, w),
        }
    }

    /// The height of the edges that a rim there treats.
    pub fn height(&self, at: Place) -> f64 {
        match at {
            Place::Top => self.high,
            Place::Bottom => self.low,
            Place::Mouth | Place::Foot => 0.0,
        }
    }

    /// For every edge of every loop, whether the choice takes it. The error is a name that is no edge.
    pub fn chosen(&self, edges: &Edges) -> Result<Vec<Vec<bool>>, String> {
        let find = |name: &String| self.side(name).ok_or_else(|| name.clone());
        let sides: Vec<u32> = edges.names().iter().map(find).collect::<Result<_, _>>()?;
        let ring = |r: &Loop| match edges {
            Edges::All => vec![true; r.sides.len()],
            Edges::Loops(_) => vec![r.sides.iter().any(|s| sides.contains(s)); r.sides.len()],
            Edges::Sides(_) => r.sides.iter().map(|s| sides.contains(s)).collect(),
        };
        Ok(self.rings().map(ring).collect())
    }

    /// The solid with all the rims of a chain, given with their ids. There must be at least one.
    pub fn solid(&self, rims: &[(&str, &Rim)]) -> Result<Mesh, Diagnostic> {
        let last = rims[rims.len() - 1].0;
        let mut treated = Vec::with_capacity(rims.len());
        for (id, rim) in rims {
            let edges = self.chosen(&rim.edges).map_err(|name| {
                let message =
                    format_args!("\"{name}\" is no longer an edge of the outline; choose the edges again.");
                Diagnostic::feature(ErrorCode::BrokenRef, id, message)
            })?;
            treated.push(Treated { at: rim.at, steps: steps(rim), edges });
        }
        let sections = self.sections(&treated).map_err(|message| {
            // The first rim that does not fit with those before it is the one at fault.
            let alone = |n: usize| Some((rims[n - 1].0, self.sections(&treated[..n]).err()?));
            let (id, message) = (1..rims.len()).find_map(alone).unwrap_or((last, message));
            Diagnostic::feature(ErrorCode::Rim, id, format_args!("{message}."))
        })?;

        let sides: Vec<u32> = self.rings().flat_map(|r| &r.sides).copied().collect();
        let ends =
            if let Source::Box = self.source { [Face::ZMin, Face::ZMax] } else { [Face::Bottom, Face::Top] };
        let wall = |level: usize, edge: usize| {
            let side = sides[edge];
            if sections[level].moved[edge] != sections[level + 1].moved[edge] {
                return Face::Rim(side);
            }
            match self.source {
                Source::Pad(_) => Face::SideOfEntity(side),
                Source::Box => BOX[side as usize].1,
                Source::Cylinder => Face::Side,
                Source::Extrude(_) => Face::SideOfEdge(side),
            }
        };
        let levels: Vec<_> = sections.iter().map(|s| (s.height, s.regions.clone())).collect();
        primitives::stack(&levels, ends, wall, |p, w| self.place(p, w)).ok_or_else(|| {
            Diagnostic::feature(ErrorCode::Kernel, last, "the outline could not be split into triangles.")
        })
    }

    /// All sections from the bottom to the top, or why the rims do not fit.
    fn sections(&self, rims: &[Treated]) -> Result<Vec<Section>, String> {
        let at_top = |r: &&Treated| matches!(r.at, Place::Top | Place::Mouth);
        let (above, below): (Vec<&Treated>, Vec<&Treated>) = rims.iter().partition(at_top);
        for end in [&above, &below] {
            for (i, one) in end.iter().enumerate() {
                let both = |(a, b): (&Vec<bool>, &Vec<bool>)| a.contains(&true) && b.contains(&true);
                if end[..i].iter().any(|other| one.edges.iter().zip(&other.edges).any(both)) {
                    return Err("the same outline has a round or bevel here already".into());
                }
            }
        }
        let below = self.levels(&below, self.low, -1.0);
        let above = self.levels(&above, self.high, 1.0);
        if !is_some(above[0].0 - below[below.len() - 1].0) {
            return Err("it is too large: no straight wall is left between it and the opposite end".into());
        }
        // The widest section of each end must still be the same outline.
        for (_, moved) in [&below[0], &above[above.len() - 1]] {
            if moved.iter().flatten().any(|x| *x != 0.0) {
                self.check_widest(moved)?;
            }
        }
        let section = |(height, moved): (f64, Vec<Vec<f64>>)| {
            Ok(Section { height, regions: self.moved(&moved)?, moved: moved.concat() })
        };
        below.into_iter().chain(above).map(section).collect()
    }

    /// The heights of one end, rising, with the inset of every edge there. `up` is 1 at the top and -1 at the bottom.
    fn levels(&self, rims: &[&Treated], limit: f64, up: f64) -> Vec<(f64, Vec<Vec<f64>>)> {
        // A chain has rims at the end or at the sketch plane, not at both.
        let start = if rims.iter().any(|r| r.at.on_plane()) { 0.0 } else { limit };
        let mut heights: Vec<f64> = rims.iter().flat_map(|r| &r.steps).map(|s| start - up * s[1]).collect();
        heights.sort_by(f64::total_cmp);
        heights.retain(|w| (w - limit).abs() > LEVEL);
        heights.dedup_by(|a, b| *a - *b <= LEVEL);
        heights.push(limit);
        heights.sort_by(f64::total_cmp);
        let level = |w: f64| {
            let mut moved: Vec<Vec<f64>> = self.rings().map(|r| vec![0.0; r.points.len()]).collect();
            for rim in rims {
                let x = rim.inset(up * (start - w));
                for (moved, edges) in moved.iter_mut().zip(&rim.edges) {
                    moved.iter_mut().zip(edges).filter(|(_, yes)| **yes).for_each(|(m, _)| *m = x);
                }
            }
            (w, moved)
        };
        heights.into_iter().map(level).collect()
    }

    /// The outline with every edge moved to its left by its inset.
    fn moved(&self, inset: &[Vec<f64>]) -> Result<Vec<Region>, String> {
        let mut insets = inset.iter();
        let mut ring = |r: &Loop| -> Result<Loop, String> {
            let points = self.moved_ring(r, insets.next().expect("one list for every loop"))?;
            Ok(Loop { points, sides: r.sides.clone() })
        };
        let mut out = Vec::with_capacity(self.regions.len());
        for region in &self.regions {
            let outer = ring(&region.outer)?;
            out.push(Region { outer, holes: region.holes.iter().map(&mut ring).collect::<Result<_, _>>()? });
        }
        Ok(out)
    }

    /// Every corner goes to where the moved lines of its two edges meet.
    fn moved_ring(&self, ring: &Loop, inset: &[f64]) -> Result<Vec<Vec2>, String> {
        let n = ring.points.len();
        if inset.iter().all(|x| *x == 0.0) {
            return Ok(ring.points.clone());
        }
        let unit = |k: usize| {
            let ([ax, ay], [bx, by]) = (ring.points[k], ring.points[(k + 1) % n]);
            let size = (bx - ax).hypot(by - ay);
            [(bx - ax) / size, (by - ay) / size]
        };
        let along: Vec<Vec2> = (0..n).map(unit).collect();
        let corner = |k: usize| {
            let before = (k + n - 1) % n;
            let ([x, y], u, v) = (ring.points[k], along[before], along[k]);
            let (x1, x2) = (inset[before], inset[k]);
            if x1 == x2 {
                // This also works where the edges are in line.
                let t = x1 / (1.0 + u[0] * v[0] + u[1] * v[1]);
                return Ok([x - t * (u[1] + v[1]), y + t * (u[0] + v[0])]);
            }
            let sine = u[0] * v[1] - u[1] * v[0];
            if !is_some(sine.abs()) {
                let (one, two) = (self.name(ring.sides[before]), self.name(ring.sides[k]));
                return Err(format!(
                    "\"{one}\" runs straight on into \"{two}\", so choose both of them, or the whole outline"
                ));
            }
            Ok([x + (x1 * v[0] - x2 * u[0]) / sine, y + (x1 * v[1] - x2 * u[1]) / sine])
        };
        (0..n).map(corner).collect()
    }

    fn check_widest(&self, inset: &[Vec<f64>]) -> Result<(), String> {
        let regions = self.moved(inset)?;
        for (old, new) in self.rings().zip(rings(&regions)) {
            let n = old.points.len();
            let run = |r: &Loop, k: usize| {
                let (a, b) = (r.points[k], r.points[(k + 1) % n]);
                [b[0] - a[0], b[1] - a[1]]
            };
            for k in 0..n {
                let (u, v) = (run(old, k), run(new, k));
                if !is_some((u[0] * v[0] + u[1] * v[1]) / u[0].hypot(u[1])) {
                    let name = self.name(old.sides[k]);
                    return Err(format!("it is too large: nothing would be left of the edge at \"{name}\""));
                }
            }
        }
        let new: Vec<&Loop> = rings(&regions).collect();
        if let Some((a, b)) = contact(&new) {
            let (one, two) = (self.name(a), self.name(b));
            return Err(if a == b {
                format!("it is too large: the outline would run into itself at \"{one}\"")
            } else {
                format!("it is too large: the edges at \"{one}\" and \"{two}\" would run into each other")
            });
        }
        // Without contact, a loop is still inside the same others unless it has jumped right past one.
        let around = |loops: &[&Loop]| -> Vec<bool> {
            let n = loops.len();
            let inside = |i: usize, o: usize| o != i && contains(&loops[o].points, loops[i].points[0]);
            (0..n * n).map(|k| inside(k / n, k % n)).collect()
        };
        if around(&self.rings().collect::<Vec<_>>()) != around(&new) {
            return Err("it is too large: one outline would pass right through another".into());
        }
        Ok(())
    }
}

struct Section {
    height: f64,
    regions: Vec<Region>,
    /// The inset of every edge, through all loops.
    moved: Vec<f64>,
}

/// A rim with its edges looked up.
struct Treated {
    at: Place,
    /// Inset and distance from the end or the sketch plane, starting at the untreated wall.
    steps: Vec<Vec2>,
    edges: Vec<Vec<bool>>,
}

impl Treated {
    /// The inset at a distance from the end or the sketch plane, towards the untreated middle.
    fn inset(&self, away: f64) -> f64 {
        let last = self.steps[self.steps.len() - 1];
        if away <= last[1] + LEVEL {
            return last[0];
        }
        for pair in self.steps.windows(2) {
            let ([x0, y0], [x1, y1]) = (pair[0], pair[1]);
            if (away - y0).abs() <= LEVEL {
                return x0;
            }
            // Only the levels of another rim fall between two steps.
            if away < y0 && away > y1 + LEVEL {
                return x0 + (x1 - x0) * (y0 - away) / (y0 - y1);
            }
        }
        0.0
    }
}

fn steps(rim: &Rim) -> Vec<Vec2> {
    let sign = if rim.at.on_plane() { -1.0 } else { 1.0 };
    match rim.cut {
        Cut::Bevel { d, d2 } => vec![[0.0, d2], [sign * d, 0.0]],
        Cut::Round { r, segments } => (0..=segments)
            .map(|k| {
                let angle = 90.0 * f64::from(k) / f64::from(segments);
                [sign * r * (1.0 - cos_deg(angle)), r * (1.0 - sin_deg(angle))]
            })
            .collect(),
    }
}

/// Everything the solid of a chain depends on besides its prism. In a sketch the position of an entity counts, not
/// its name. None when a name is no entity, which no solid has.
pub(crate) fn rims_key(sketch: Option<&Sketch>, rims: &[(&str, &Rim)]) -> Option<String> {
    let mut key = String::new();
    for (_, rim) in rims {
        let word = if let Edges::Loops(_) = rim.edges { "loops" } else { "sides" };
        key += &format!(" | {:?} {:?} {word}", rim.at, rim.cut);
        for name in rim.edges.names() {
            key += &match sketch {
                Some(sketch) => format!(" {}", sketch.find(name)?),
                None => format!(" {name:?}"),
            };
        }
    }
    Some(key)
}
