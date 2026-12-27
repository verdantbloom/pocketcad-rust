//! Rounding and bevelling the outline of a solid: where that can be done, which edges it takes, and picking those in
//! the view.

use egui::{Button, Pos2, Rect, Response, Stroke, Ui};
use pc_doc::{BooleanOp, Cut, Document, Edges, Place, Rim, Shape};
use pc_eval::{Evaluator, Prism};
use pc_geom::mesh::{cross, dot, sub};
use pc_geom::polygon::segment_distance;
use pc_geom::{Mesh, Vec3};
use pc_kernel::ManifoldKernel;
use pc_sketch::Plane;

use crate::app::Dialog;
use crate::field::{self, Target};
use crate::{App, Platform, strings, theme};

/// Sizes to start with, in millimetres: the first that fits.
const SIZES: [f64; 8] = [2.0, 1.0, 0.5, 0.2, 0.1, 0.05, 0.02, 0.01];
/// Steps of a new quarter circle.
const STEPS: u32 = 8;
/// At most this many edges of a loop are used to see what is around it.
const SAMPLES: usize = 64;

/// What the solid of a prism is used for, which decides what its ends are called.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// On its own, or something to start from.
    Plain,
    /// Cut out of something.
    Cutter,
    /// Joined to something.
    Boss,
}

/// Where the prism of the selected step can be rounded, kept until the document changes.
pub struct Spots {
    /// Position of the prism.
    prism: usize,
    role: Role,
    places: Vec<Place>,
}

/// An edge in the view that can be picked.
struct Edge {
    at: Place,
    ring: usize,
    side: u32,
    line: [Pos2; 2],
}

/// Is the point in a closed mesh? Counts the triangles in one direction that is unlikely to meet an edge.
fn inside(mesh: &Mesh, p: Vec3) -> bool {
    const WAY: Vec3 = [0.436_427_1, 0.587_318_9, 0.681_641_3];
    let hits = mesh.triangles.iter().filter(|&&t| {
        let [a, b, c] = mesh.corners(t);
        let (u, v, s) = (sub(b, a), sub(c, a), sub(p, a));
        let across = cross(WAY, v);
        let det = dot(u, across);
        if det == 0.0 {
            return false;
        }
        let x = dot(s, across) / det;
        let other = cross(s, u);
        let y = dot(WAY, other) / det;
        x >= 0.0 && y >= 0.0 && x + y <= 1.0 && dot(v, other) / det > 0.0
    });
    hits.count() % 2 == 1
}

/// The last of the rounds and bevels on a prism.
fn tip(doc: &Document, prism: usize) -> usize {
    let mut tip = prism;
    let next = |tip: usize| {
        let on_it = |s: &Shape| matches!(s, Shape::Rim(rim) if rim.input == doc.features()[tip].id);
        doc.features().iter().position(|f| on_it(&f.shape))
    };
    while let Some(rim) = next(tip) {
        tip = rim;
    }
    tip
}

/// What the feature at `tip` is used for, and the solids it is cut out of or joined to.
fn role(doc: &Document, tip: usize) -> (Role, Vec<String>) {
    let id = &doc.features()[tip].id;
    for f in doc.features() {
        match &f.shape {
            Shape::Boolean { op: BooleanOp::Subtract, inputs } if inputs[1..].contains(id) => {
                return (Role::Cutter, vec![inputs[0].clone()]);
            }
            Shape::Boolean { op: BooleanOp::Union, inputs } if inputs.contains(id) && inputs.len() > 1 => {
                return (Role::Boss, inputs.iter().filter(|i| *i != id).cloned().collect());
            }
            _ => {}
        }
    }
    (Role::Plain, vec![])
}

/// The rounds and bevels of a chain that ends at `tip`, with their positions.
fn rims(doc: &Document, tip: usize) -> Vec<(usize, &Rim)> {
    let chain = doc.chain(tip).map_or_else(Vec::new, |c| c.1);
    let rim = |i: usize| if let Shape::Rim(rim) = &doc.features()[i].shape { Some((i, rim)) } else { None };
    chain.into_iter().filter_map(rim).collect()
}

fn find_spots(doc: &Document, prism: usize, probe: &mut Evaluator<ManifoldKernel>) -> Spots {
    let (role, others) = role(doc, tip(doc, prism));
    let mut spots = Spots { prism, role, places: vec![Place::Top, Place::Bottom] };
    if role == Role::Plain {
        return spots;
    }
    let Ok(outline) = Prism::new(doc, prism) else { return spots };
    let solids: Vec<_> =
        others.iter().filter_map(|id| probe.evaluate(&doc.with_root(id).ok()?).solid).collect();
    let is_pad = matches!(doc.features()[prism].shape, Shape::Pad { .. });
    let near = 1e-4 * solids.iter().map(|s| s.bounds.diagonal()).fold(1.0, f64::max);
    // Points beside the outline, away from the solid of the prism and into it.
    let mut out = vec![];
    let mut into = vec![];
    for ring in outline.rings() {
        let n = ring.points.len();
        for k in (0..n).step_by(n.div_ceil(SAMPLES)) {
            let ([ax, ay], [bx, by]) = (ring.points[k], ring.points[(k + 1) % n]);
            let by_length = near / (bx - ax).hypot(by - ay);
            let ([x, y], [u, v]) =
                ([(ax + bx) / 2.0, (ay + by) / 2.0], [(ay - by) * by_length, (bx - ax) * by_length]);
            out.push([x - u, y - v]);
            into.push([x + u, y + v]);
        }
    }
    let material = |p: [f64; 2], w: f64| solids.iter().any(|s| inside(&s.mesh, outline.place(p, w)));
    // The sketch lies on a face where there is material on one side of it only.
    let face = |solid: f64, free: f64| {
        is_pad && out.iter().any(|&p| material(p, solid * near) && !material(p, free * near))
    };
    let (faces_up, faces_down) = (face(-1.0, 1.0), face(1.0, -1.0));
    let ends = [(Place::Top, outline.high + near), (Place::Bottom, outline.low - near)];
    spots.places = match role {
        Role::Cutter => {
            // An end inside the part is a floor; one outside cuts nothing.
            let floors = ends.into_iter().filter(|&(_, w)| into.iter().any(|&p| material(p, w)));
            let mouth = faces_up.then_some(Place::Mouth);
            mouth.or(faces_down.then_some(Place::Foot)).into_iter().chain(floors.map(|e| e.0)).collect()
        }
        _ => {
            // An end against the part has no edge of its own.
            let free = ends.into_iter().filter(|&(_, w)| into.iter().any(|&p| !material(p, w)));
            let foot = faces_up.then_some(Place::Foot);
            free.map(|e| e.0).chain(foot.or(faces_down.then_some(Place::Mouth))).collect()
        }
    };
    spots
}

/// Whether a round or bevel can be there beside `others` on the same prism.
fn fits_beside(at: Place, others: &[(usize, &Rim)]) -> bool {
    others.iter().all(|(_, rim)| rim.at.goes_with(at))
}

/// The choice of edges written the way that survives the most: everything, whole loops, or single sides. None when
/// nothing is chosen.
fn write_choice(outline: &Prism<'_>, chosen: &[Vec<bool>], single: bool) -> Option<Edges> {
    if !chosen.iter().flatten().any(|c| *c) {
        return None;
    }
    let mut names: Vec<String> = vec![];
    if single {
        for (ring, chosen) in outline.rings().zip(chosen) {
            for (side, _) in ring.sides.iter().zip(chosen).filter(|(_, c)| **c) {
                let name = outline.name(*side);
                if !names.contains(&name) {
                    names.push(name);
                }
            }
        }
        return Some(Edges::Sides(names));
    }
    if chosen.iter().all(|ring| ring.contains(&true)) {
        return Some(Edges::All);
    }
    let rings = outline.rings().zip(chosen).filter(|(_, c)| c.contains(&true));
    Some(Edges::Loops(rings.map(|(ring, _)| outline.name(ring.sides[0])).collect()))
}

/// The edges a choice takes, without names that are lost.
fn read_choice(outline: &Prism<'_>, edges: &Edges) -> Vec<Vec<bool>> {
    if let Ok(chosen) = outline.chosen(edges) {
        return chosen;
    }
    let mut out: Vec<Vec<bool>> = outline.rings().map(|r| vec![false; r.sides.len()]).collect();
    for name in edges.names() {
        let one = vec![name.clone()];
        let one = if let Edges::Loops(_) = edges { Edges::Loops(one) } else { Edges::Sides(one) };
        for (all, more) in out.iter_mut().zip(outline.chosen(&one).unwrap_or_default()) {
            all.iter_mut().zip(more).for_each(|(a, m)| *a |= m);
        }
    }
    out
}

impl<P: Platform> App<P> {
    /// Where the prism can be rounded. Looks at the solids around it once for every document.
    fn spots(&mut self, prism: usize) -> (Role, Vec<Place>) {
        if self.spots.as_ref().is_none_or(|s| s.prism != prism) {
            self.spots = Some(find_spots(&self.doc, prism, &mut self.probe));
        }
        self.spots.as_ref().map_or((Role::Plain, vec![]), |s| (s.role, s.places.clone()))
    }

    fn plane_of(&self, prism: usize) -> Plane {
        let Shape::Pad { sketch, .. } = &self.doc.features()[prism].shape else { return Plane::XY };
        self.doc.position(sketch).and_then(|i| self.doc.sketch(i)).map_or(Plane::XY, |s| s.plane)
    }

    /// The buttons that round or bevel the outline of the prism.
    pub(crate) fn edge_buttons(&mut self, ui: &mut Ui, prism: usize) {
        ui.add_space(8.0);
        ui.strong(strings::EDGES);
        let (role, places) = self.spots(prism);
        let plane = self.plane_of(prism);
        let mut wanted = None;
        for &at in &places {
            let label = strings::place(role, at, plane);
            let room = self.free_edges(prism, at).is_some();
            ui.label(label);
            ui.horizontal(|ui| {
                for (text, round) in [(strings::ROUND, true), (strings::BEVEL, false)] {
                    let response = ui.add_enabled(room, Button::new(text));
                    let kind = if round { "round" } else { "bevel" };
                    self.note(format!("{kind}:{}", at.as_str()), &response);
                    if response.clicked() {
                        wanted = Some((at, round));
                    }
                }
                if !room {
                    ui.weak(strings::EDGES_TAKEN);
                }
            });
        }
        let opening = places.iter().any(|p| p.on_plane());
        ui.weak(match role {
            Role::Cutter if !opening => strings::NO_OPENING,
            Role::Cutter => strings::OTHER_OPENINGS,
            Role::Boss if !opening => strings::NO_FOOT,
            _ => strings::UPRIGHT_EDGES,
        });
        if let Some((at, round)) = wanted {
            self.add_rim(ui, prism, at, round);
        }
    }

    /// The whole loops at a place that have no round or bevel at that end yet. None when nothing is left, or when
    /// the place does not go with what is there.
    fn free_edges(&self, prism: usize, at: Place) -> Option<Edges> {
        let others = rims(&self.doc, tip(&self.doc, prism));
        if !fits_beside(at, &others) {
            return None;
        }
        let Ok(outline) = Prism::new(&self.doc, prism) else {
            return others.is_empty().then_some(Edges::All);
        };
        let mut free: Vec<Vec<bool>> = outline.rings().map(|r| vec![true; r.sides.len()]).collect();
        for (_, rim) in others.iter().filter(|(_, rim)| rim.at == at) {
            for (free, taken) in free.iter_mut().zip(read_choice(&outline, &rim.edges)) {
                if taken.contains(&true) {
                    free.fill(false);
                }
            }
        }
        write_choice(&outline, &free, false)
    }

    /// Puts a round or bevel on the prism, before anything that is done with it, with a size that fits.
    fn add_rim(&mut self, ui: &Ui, prism: usize, at: Place, round: bool) {
        self.use_drafts();
        let Some(edges) = self.free_edges(prism, at) else { return };
        let tip = tip(&self.doc, prism);
        let cut = |size: f64| {
            if round { Cut::Round { r: size, segments: STEPS } } else { Cut::Bevel { d: size, d2: size } }
        };
        let chosen = match self.fitting_size(prism, tip, at, &edges, &cut) {
            Ok(size) => cut(size),
            Err(reason) => {
                self.dialog =
                    Some(Dialog::Notice { title: strings::NOT_ROUNDED.into(), lines: vec![reason] });
                return;
            }
        };
        let edited = self.doc.with_rim(tip, at, chosen, &edges);
        // The positions of the steps after it change.
        self.drafts.retain(|target, _| *target == Target::Name);
        if self.apply(edited) {
            self.select(tip + 1);
            let path: &[&str] = if round { &["r"] } else { &["d"] };
            field::focus(ui, &Target::Number { feature: tip + 1, path });
        }
    }

    /// The first usual size that fits with what is there, or why even the smallest does not.
    fn fitting_size(
        &self,
        prism: usize,
        tip: usize,
        at: Place,
        edges: &Edges,
        cut: &dyn Fn(f64) -> Cut,
    ) -> Result<f64, String> {
        let outline = Prism::new(&self.doc, prism).map_err(|e| e.message)?;
        // No feature has an empty id.
        const NEW: &str = "";
        let mut reason = String::new();
        for size in SIZES {
            let rim = Rim { input: String::new(), at, cut: cut(size), edges: edges.clone() };
            let there = rims(&self.doc, tip);
            let mut all: Vec<(&str, &Rim)> =
                there.iter().map(|&(i, rim)| (self.doc.features()[i].id.as_str(), rim)).collect();
            all.push((NEW, &rim));
            match outline.solid(&all) {
                Err(e) if e.feature.as_deref() == Some(NEW) => reason = e.message,
                // What is wrong with another step is shown there.
                _ => return Ok(size),
            }
        }
        Err(reason.split_once("\"\": ").map_or(reason.clone(), |(_, why)| why.to_owned()))
    }

    /// The properties of a round or bevel.
    pub(crate) fn rim_rows(&mut self, ui: &mut Ui, rim: &Rim) {
        let index = self.selected;
        let Some((prism, _)) = self.doc.chain(index) else { return };
        let mut row = |app: &mut Self, label: &str, path: &'static [&'static str], unit: &str| {
            app.target_row(ui, label, &Target::Number { feature: index, path }, unit);
        };
        match rim.cut {
            Cut::Round { .. } => {
                row(self, strings::RADIUS, &["r"], "mm");
                row(self, strings::STEPS, &["segments"], "");
            }
            Cut::Bevel { .. } => {
                row(self, strings::ALONG_FACE, &["d"], "mm");
                row(self, strings::ALONG_WALL, &["d2"], "mm");
            }
        }

        ui.add_space(4.0);
        ui.strong(strings::WHERE);
        let (role, places) = self.other_places(index, prism, rim);
        let plane = self.plane_of(prism);
        for at in places {
            let response = ui.radio(at == rim.at, strings::place(role, at, plane));
            self.note(format!("at:{}", at.as_str()), &response);
            if response.clicked() && at != rim.at {
                self.move_rim(at);
                return;
            }
        }
        self.edge_choice(ui, prism, rim);
        if let Shape::Pad { sketch, .. } = &self.doc.features()[prism].shape {
            let sketch = sketch.clone();
            self.edit_sketch_button(ui, &sketch);
        }
    }

    /// Where the round or bevel at `index` is, and where else it could go.
    fn other_places(&mut self, index: usize, prism: usize, rim: &Rim) -> (Role, Vec<Place>) {
        let (role, mut places) = self.spots(prism);
        if !places.contains(&rim.at) {
            places.insert(0, rim.at);
        }
        let mut others = rims(&self.doc, tip(&self.doc, prism));
        others.retain(|(i, _)| *i != index);
        // Nor where one of its outlines has a round or bevel already.
        let taken = |at: Place| {
            let Ok(outline) = Prism::new(&self.doc, prism) else { return false };
            let own = read_choice(&outline, &rim.edges);
            others.iter().filter(|(_, other)| other.at == at).any(|(_, other)| {
                let theirs = read_choice(&outline, &other.edges);
                own.iter().zip(&theirs).any(|(a, b)| a.contains(&true) && b.contains(&true))
            })
        };
        places.retain(|at| *at == rim.at || (fits_beside(*at, &others) && !taken(*at)));
        (role, places)
    }

    fn move_rim(&mut self, at: Place) {
        self.use_drafts();
        self.apply(self.doc.with_field(self.selected, "at", at.as_str().into()));
    }

    /// The list of outlines, or of single sides.
    fn edge_choice(&mut self, ui: &mut Ui, prism: usize, rim: &Rim) {
        ui.add_space(4.0);
        ui.strong(strings::WHICH);
        let doc = self.doc.clone();
        let Ok(outline) = Prism::new(&doc, prism) else {
            ui.weak(strings::NO_OUTLINE);
            return;
        };
        let mut chosen = read_choice(&outline, &rim.edges);
        let mut single = matches!(rim.edges, Edges::Sides(_));
        let sides = outline.rings().flat_map(|r| &r.sides).collect::<std::collections::HashSet<_>>().len();
        let count = outline.rings().count();
        let mut changed = false;
        if sides > 1 {
            let response = ui.checkbox(&mut single, strings::SINGLE_SIDES);
            self.note("single sides", &response);
            changed = response.changed();
            if changed && !single {
                // Back to whole loops, those that had a side chosen.
                for ring in &mut chosen {
                    let any = ring.contains(&true);
                    ring.fill(any);
                }
            }
        }
        let holes = outline.regions.iter().flat_map(|r| (0..=r.holes.len()).map(|k| k > 0));
        for (i, (ring, hole)) in outline.rings().zip(holes).enumerate() {
            let words = |side: u32| strings::side(&doc, prism, &outline.name(side), |n| self.name(n));
            let name = strings::outline(hole, &words(ring.sides[0]), ring.sides.len());
            if !single {
                let mut on = chosen[i].contains(&true);
                // With one outline there is nothing to choose.
                let response = ui.add_enabled(count > 1 || !on, egui::Checkbox::new(&mut on, name));
                self.note(format!("loop:{i}"), &response);
                if response.changed() {
                    chosen[i].fill(on);
                    changed = true;
                }
                continue;
            }
            if count > 1 {
                ui.label(name);
            }
            let mut last = None;
            for &side in &ring.sides {
                if last.replace(side) == Some(side) {
                    continue;
                }
                let mut on = ring.sides.iter().zip(&chosen[i]).any(|(s, c)| *s == side && *c);
                let response =
                    ui.checkbox(&mut on, strings::side(&doc, prism, &outline.name(side), |n| self.name(n)));
                self.note(format!("side:{}", outline.name(side)), &response);
                if response.changed() {
                    set_side(&outline, &mut chosen, side, on);
                    changed = true;
                }
            }
        }
        ui.weak(strings::PICK_EDGES);
        if changed {
            self.choose_edges(&outline, &chosen, single);
        }
    }

    fn choose_edges(&mut self, outline: &Prism<'_>, chosen: &[Vec<bool>], single: bool) {
        self.use_drafts();
        match write_choice(outline, chosen, single) {
            Some(edges) => {
                self.apply(self.doc.with_edges(self.selected, &edges));
            }
            None => {
                let (title, lines) = (strings::REFUSED.into(), vec![strings::ONE_EDGE.into()]);
                self.dialog = Some(Dialog::Notice { title, lines });
            }
        }
    }

    /// The edges the selected round or bevel has or could have, drawn over the solid, and what a click on one does.
    pub(crate) fn pick_edges(&mut self, ui: &Ui, response: &Response) {
        let Shape::Rim(rim) = self.doc.features()[self.selected].shape.clone() else { return };
        let Some((prism, _)) = self.doc.chain(self.selected) else { return };
        let (_, places) = self.other_places(self.selected, prism, &rim);
        let doc = self.doc.clone();
        let Ok(outline) = Prism::new(&doc, prism) else { return };
        let mut edges = vec![];
        for at in places {
            let height = outline.height(at);
            for (i, ring) in outline.rings().enumerate() {
                let points: Vec<Option<Pos2>> =
                    ring.points.iter().map(|&p| self.viewport.project(outline.place(p, height))).collect();
                for (k, &side) in ring.sides.iter().enumerate() {
                    if let (Some(a), Some(b)) = (points[k], points[(k + 1) % points.len()]) {
                        edges.push(Edge { at, ring: i, side, line: [a, b] });
                    }
                }
            }
        }
        let mut chosen = read_choice(&outline, &rim.edges);
        let single = matches!(rim.edges, Edges::Sides(_));
        let is_chosen = |e: &Edge| {
            let sides = outline.rings().nth(e.ring).map_or(&[][..], |r| &r.sides);
            e.at == rim.at && sides.iter().zip(&chosen[e.ring]).any(|(s, c)| *s == e.side && *c)
        };

        let touch = ui.input(|i| i.any_touches()) || self.small;
        let reach = if touch { crate::sketcher::REACH_TOUCH } else { crate::sketcher::REACH_MOUSE };
        let point = |p: Pos2| [f64::from(p.x), f64::from(p.y)];
        let nearest = |p: Pos2| {
            let far =
                |e: &Edge| segment_distance(point(p), point(p), point(e.line[0]), point(e.line[1])) as f32;
            // Of edges in the same place on the screen, the ones it is on now come first.
            let near = edges.iter().map(|e| (far(e) + if e.at == rim.at { 0.0 } else { 1.0 }, e));
            near.filter(|(d, _)| *d <= reach).min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, e)| e)
        };
        let hover = response.hover_pos().and_then(nearest);
        let colours = theme::palette(ui.theme()).sketch;
        let painter = ui.painter().with_clip_rect(response.rect);
        for e in &edges {
            let under =
                hover.is_some_and(|h| (h.at, h.ring) == (e.at, e.ring) && (!single || h.side == e.side));
            let (width, colour) = match (is_chosen(e), e.at == rim.at) {
                (true, _) => (2.5, colours.selected),
                (_, true) => (1.5, colours.free),
                _ => (1.0, colours.construction),
            };
            painter.line_segment(e.line, Stroke::new(if under { width + 1.5 } else { width }, colour));
            let middle = e.line[0] + (e.line[1] - e.line[0]) * 0.5;
            let name = format!("edge:{}:{}", e.at.as_str(), outline.name(e.side));
            self.places.insert(name, Rect::from_center_size(middle, egui::vec2(2.0, 2.0)));
        }

        let picked = response.interact_pointer_pos().filter(|_| response.clicked()).and_then(nearest);
        let Some(&Edge { at, ring, side, .. }) = picked else { return };
        if at != rim.at {
            self.move_rim(at);
        } else if single {
            let on = !picked.is_some_and(is_chosen);
            set_side(&outline, &mut chosen, side, on);
            self.choose_edges(&outline, &chosen, true);
        } else if chosen.len() > 1 {
            let on = !chosen[ring].contains(&true);
            chosen[ring].fill(on);
            self.choose_edges(&outline, &chosen, false);
        }
        ui.ctx().request_repaint();
    }
}

fn set_side(outline: &Prism<'_>, chosen: &mut [Vec<bool>], side: u32, on: bool) {
    for (ring, chosen) in outline.rings().zip(chosen) {
        ring.sides.iter().zip(chosen).filter(|(s, _)| **s == side).for_each(|(_, c)| *c = on);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_is_in_a_box_or_not() {
        let mut evaluator = Evaluator::new(ManifoldKernel);
        let solid = evaluator.evaluate(&Document::default()).solid.expect("a solid");
        for (p, want) in [
            ([0.0, 0.0, 10.0], true),
            ([9.99, -9.99, 0.01], true),
            ([10.01, 0.0, 10.0], false),
            ([0.0, 0.0, -0.01], false),
            ([-30.0, -30.0, -30.0], false),
        ] {
            assert_eq!(inside(&solid.mesh, p), want, "{p:?}");
        }
    }
}
