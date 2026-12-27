//! Editing a sketch in the view: the tools, selecting, dragging, and the drawing itself.

use std::f64::consts::{PI, TAU};

use egui::{
    Align2, Color32, FontId, Key, PointerButton, Pos2, Rect, Response, Shape, Stroke, Ui, Vec2 as Way,
};
use pc_doc::{Document, SketchDraft};
use pc_geom::polygon::segment_distance;
use pc_geom::{Aabb, Vec2};
use pc_sketch::{Analysis, ConstraintType, Drag, EntityKind, Sketch, analyse, polyline, profile};
use serde_json::{Value, json};

use crate::field::{self, Target};
use crate::panels::show_number;
use crate::theme::{SketchPalette, palette};
use crate::viewport::Viewport;
use crate::{App, Platform, strings, theme};

/// Steps of a full circle, as for the solids of version 1.
const SEGMENTS: u32 = 32;
/// How near to something a click must be, in screen points.
pub(crate) const REACH_MOUSE: f32 = 8.0;
pub(crate) const REACH_TOUCH: f32 = 18.0;
/// The smallest step new points snap to, in screen points.
const SNAP: f64 = 5.0;

/// The view of an empty sketch shows at least this much on each side of the origin, in millimetres.
const EMPTY_REACH: f64 = 40.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Select,
    Line,
    Rectangle,
    Circle,
    Arc,
    Point,
}

impl Tool {
    pub const ALL: [Self; 6] =
        [Self::Select, Self::Line, Self::Rectangle, Self::Circle, Self::Arc, Self::Point];
}

/// Where a click landed.
#[derive(Clone, Debug)]
struct Place {
    at: Vec2,
    /// The point that is there already.
    point: Option<String>,
    /// The curve it is on.
    on: Option<String>,
}

/// Something held by the pointer.
struct Grab {
    drag: Drag,
    from: Vec2,
    points: Vec<(usize, Vec2)>,
    /// A circle, and its centre.
    circle: Option<(usize, Vec2)>,
}

pub struct Message {
    /// Quotes the names in it.
    pub text: String,
    /// A size that did not fit, and could be added without holding anything.
    pub offer: Option<(ConstraintType, Vec<String>)>,
}

pub struct Editor {
    /// Position and id of the sketch.
    pub feature: usize,
    id: String,
    /// The step that was selected before, to go back to.
    back: usize,
    pub tool: Tool,
    pub construction: bool,
    /// Ids of entities, or of one constraint, in the order they were clicked.
    pub selection: Vec<String>,
    /// Clicks of an unfinished curve.
    placed: Vec<Place>,
    /// The first click came from a press that is still held.
    pressed: bool,
    /// Last direction of the pointer from the centre of a new arc, and how far it has turned since the start.
    turn: Option<(f64, f64)>,
    grab: Option<Grab>,
    panning: bool,
    pub message: Option<Message>,
    /// Constraints to point at.
    pub blamed: Vec<String>,
    pub analysis: Analysis,
    /// Why it cannot be padded.
    pub open: Option<String>,
}

impl Editor {
    pub fn new(doc: &Document, feature: usize, back: usize) -> Self {
        let mut editor = Self {
            feature,
            id: doc.features()[feature].id.clone(),
            back,
            tool: Tool::Select,
            construction: false,
            selection: Vec::new(),
            placed: Vec::new(),
            pressed: false,
            turn: None,
            grab: None,
            panning: false,
            message: None,
            blamed: Vec::new(),
            analysis: Analysis::default(),
            open: None,
        };
        editor.refresh(doc);
        editor
    }

    /// Follows a change of the document. False when the sketch is gone.
    pub fn refresh(&mut self, doc: &Document) -> bool {
        let same = doc.features().get(self.feature).is_some_and(|f| f.id == self.id);
        let Some(sketch) = doc.sketch(self.feature).filter(|_| same) else {
            return false;
        };
        self.analysis = analyse(sketch);
        self.open = profile(sketch).err().map(|e| e.message);
        self.message = None;
        self.blamed.clear();
        self.grab = None;
        self.selection.retain(|id| sketch.find(id).or_else(|| sketch.find_constraint(id)).is_some());
        let lost = |p: &Place| [&p.point, &p.on].into_iter().flatten().any(|id| sketch.find(id).is_none());
        if self.placed.iter().any(lost) {
            self.placed.clear();
        }
        true
    }

    pub fn use_tool(&mut self, tool: Tool) {
        self.tool = tool;
        self.placed.clear();
        self.turn = None;
        self.grab = None;
        if tool != Tool::Select {
            self.selection.clear();
        }
    }

    pub fn placed(&self) -> usize {
        self.placed.len()
    }

    /// Adds an entity to the selection or takes it out. A constraint is always selected alone.
    pub fn toggle(&mut self, sketch: &Sketch, id: &str) {
        let alone = |id: &str| sketch.find_constraint(id).is_some();
        if let Some(i) = self.selection.iter().position(|s| s == id) {
            self.selection.remove(i);
        } else {
            if alone(id) || self.selection.iter().any(|s| alone(s)) {
                self.selection.clear();
            }
            self.selection.push(id.into());
        }
    }

    /// For tests that drive the app from outside.
    pub fn snapshot(&self, view: &Viewport) -> Value {
        let zero = view.to_screen([0.0, 0.0]);
        json!({
            "tool": strings::tool(self.tool),
            "placed": self.placed.len(),
            "selection": self.selection,
            "dof": self.analysis.dof,
            "redundant": self.analysis.redundant.len(),
            "worst": self.analysis.worst,
            "message": self.message.as_ref().map(|m| &m.text),
            "open": self.open,
            // Screen place of the sketch origin, and screen points per millimetre.
            "origin": [zero.x, zero.y],
            "scale": view.scale(),
        })
    }
}

/// The way around, between -180 and 180 degrees.
fn wrap(angle: f64) -> f64 {
    angle - TAU * (angle / TAU).round()
}

fn length([x, y]: Vec2) -> f64 {
    x.hypot(y)
}

fn minus(a: Vec2, b: Vec2) -> Vec2 {
    [a[0] - b[0], a[1] - b[1]]
}

/// Rounds to a step of 1 or 5 times a power of ten that is easy to hit at this scale.
fn snap(x: f64, scale: f64) -> f64 {
    let least = SNAP / scale;
    let ten = least.log10().ceil() as i32;
    let step = if 5.0 * 10_f64.powi(ten - 1) >= least { (5.0, ten - 1) } else { (1.0, ten) };
    let steps = (x / (step.0 * 10_f64.powi(step.1))).round() * step.0;
    // Dividing by a whole number gives the nearest double to the short decimal.
    let out = if step.1 < 0 { steps / 10_f64.powi(-step.1) } else { steps * 10_f64.powi(step.1) };
    // No negative zero.
    out + 0.0
}

/// The point there, or a new one.
fn point(draft: &mut SketchDraft<'_>, place: &Place) -> String {
    if let Some(id) = &place.point {
        return id.clone();
    }
    let id = draft.point(place.at);
    if let Some(curve) = &place.on {
        draft.constrain(ConstraintType::PointOn, &[&id, curve], None);
    }
    id
}

/// Everything of a sketch in the view.
struct Drawing<'a> {
    sketch: &'a Sketch,
    view: &'a Viewport,
}

impl Drawing<'_> {
    fn line(&self, entity: usize) -> Vec<Pos2> {
        let kind = &self.sketch.entities[entity].kind;
        let mut points: Vec<Pos2> =
            polyline(kind, |p| self.sketch.at(p)).into_iter().map(|p| self.view.to_screen(p)).collect();
        if matches!(kind, EntityKind::Circle { .. }) {
            points.push(points[0]);
        }
        points
    }

    fn distance(&self, entity: usize, to: Pos2) -> f32 {
        let point = |p: Pos2| [f64::from(p.x), f64::from(p.y)];
        let line = self.line(entity);
        match line[..] {
            [only] => only.distance(to),
            _ => line
                .windows(2)
                .map(|w| segment_distance(point(to), point(to), point(w[0]), point(w[1])) as f32)
                .fold(f32::INFINITY, f32::min),
        }
    }

    /// The nearest entity within reach. A point wins over the curves that end in it.
    fn hit(&self, at: Pos2, reach: f32) -> Option<usize> {
        let nearest = |points: bool| {
            let entities = self.sketch.entities.iter().enumerate();
            entities
                .filter(|(_, e)| matches!(e.kind, EntityKind::Point { .. }) == points)
                .map(|(i, _)| (i, self.distance(i, at)))
                .filter(|(_, d)| *d <= reach)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(i, _)| i)
        };
        nearest(true).or_else(|| nearest(false))
    }

    /// Where on an entity its marks go, and the direction away from it.
    fn anchor(&self, entity: usize) -> (Pos2, Way) {
        let s = self.sketch;
        match s.entities[entity].kind {
            EntityKind::Point { at } => (self.view.to_screen(at), Way::new(0.7, 0.7)),
            EntityKind::Line { a, b } => {
                let (a, b) = (self.view.to_screen(s.at(a)), self.view.to_screen(s.at(b)));
                (a + (b - a) * 0.5, (b - a).normalized().rot90())
            }
            _ => {
                let line = self.line(entity);
                let middle = match s.entities[entity].kind {
                    // Up and to the left, away from sizes.
                    EntityKind::Circle { .. } => line[line.len() * 3 / 8],
                    _ => line[line.len() / 2],
                };
                let centre = self.view.to_screen(s.round(entity).map_or([0.0; 2], |r| r.0));
                (middle, (middle - centre).normalized())
            }
        }
    }

    /// The marks and sizes: position of the constraint, where its text goes, the text, and lines to draw with it.
    fn labels(&self) -> Vec<(usize, Pos2, String, Vec<[Pos2; 2]>)> {
        use ConstraintType as T;
        let s = self.sketch;
        let mut crowd = vec![0_u8; s.entities.len()];
        let mut out = Vec::new();
        for (i, k) in s.constraints.iter().enumerate() {
            let Some(kind) = k.kind else { continue };
            let size = s.measure(kind, &k.refs);
            let Some(size) = size else {
                // Marks of one entity stand in a row. A pair is marked on both.
                let both = matches!(kind, T::Parallel | T::Perpendicular | T::Equal);
                for &e in k.refs.iter().take(if both { 2 } else { 1 }) {
                    let (at, away) = self.anchor(e);
                    let along = away.rot90() * 18.0 * f32::from(crowd[e]);
                    crowd[e] += 1;
                    out.push((i, at + away * 13.0 + along, strings::mark(k.kind).into(), vec![]));
                }
                continue;
            };
            let shown = if k.driving { k.value.unwrap_or(size) } else { size };
            let mut text = show_number(shown);
            if !k.driving {
                text = format!("({text})");
            }
            let at = |p: usize| self.view.to_screen(s.at(p));
            let (a, b, away) = match kind {
                T::Radius | T::Diameter => {
                    let (centre, r) = s.round(k.refs[0]).unwrap_or_default();
                    let way = Way::new(1.0, -1.0).normalized();
                    let (c, reach) = (self.view.to_screen(centre), (r * self.view.scale()) as f32);
                    let sign = if kind == T::Radius { "R" } else { "Ø" };
                    let end = c + way * (reach + 22.0);
                    let start = if kind == T::Radius { c } else { c - way * reach };
                    out.push((i, end + Way::new(12.0, -4.0), format!("{sign}{text}"), vec![[start, end]]));
                    continue;
                }
                T::Angle => {
                    let ((p, _), (q, _)) = (self.anchor(k.refs[0]), self.anchor(k.refs[1]));
                    out.push((i, p + (q - p) * 0.5, format!("{text}°"), vec![[p, q]]));
                    continue;
                }
                T::Distance => match s.entities[k.refs[1]].kind {
                    EntityKind::Line { a, b } => {
                        let (p, u, v) = (s.at(k.refs[0]), s.at(a), s.at(b));
                        let d = minus(v, u);
                        let t = (d[0] * (p[0] - u[0]) + d[1] * (p[1] - u[1])) / (d[0] * d[0] + d[1] * d[1]);
                        let foot = self.view.to_screen([u[0] + t * d[0], u[1] + t * d[1]]);
                        (at(k.refs[0]), foot, 0.0)
                    }
                    _ => (at(k.refs[0]), at(k.refs[1]), 26.0),
                },
                T::DistanceX => {
                    let (p, q) = (at(k.refs[0]), at(k.refs[1]));
                    let y = p.y.max(q.y);
                    (Pos2::new(p.x, y), Pos2::new(q.x, y), 26.0)
                }
                _ => {
                    let (p, q) = (at(k.refs[0]), at(k.refs[1]));
                    let x = p.x.min(q.x);
                    (Pos2::new(x, p.y), Pos2::new(x, q.y), 26.0)
                }
            };
            let mut side = (b - a).normalized().rot90();
            // Below, or to the left.
            if side.y < -0.01 || (side.y.abs() <= 0.01 && side.x > 0.0) {
                side = -side;
            }
            let shift = side * away;
            let lines = vec![[a + shift, b + shift], [a, a + shift], [b, b + shift]];
            out.push((i, a + (b - a) * 0.5 + shift + side * 9.0, text, lines));
        }
        out
    }
}

fn label_rect(at: Pos2, text: &str) -> Rect {
    Rect::from_center_size(at, egui::vec2(7.5 * text.chars().count() as f32 + 6.0, 16.0))
}

/// What a sketch takes up in space.
fn bounds_of(sketch: &Sketch) -> Option<Aabb> {
    let mut bounds: Option<Aabb> = None;
    for i in 0..sketch.entities.len() {
        for p in polyline(&sketch.entities[i].kind, |p| sketch.at(p)) {
            let p = sketch.plane.place(p, sketch.offset);
            let b = bounds.get_or_insert(Aabb { min: p, max: p });
            for (k, x) in p.into_iter().enumerate() {
                b.min[k] = b.min[k].min(x);
                b.max[k] = b.max[k].max(x);
            }
        }
    }
    bounds
}

impl<P: Platform> App<P> {
    /// Starts editing the sketch at `feature`.
    pub(crate) fn edit_sketch(&mut self, feature: usize) {
        self.use_drafts();
        let Some(sketch) = self.doc.sketch(feature) else { return };
        let bounds = bounds_of(sketch).filter(|b| b.diagonal() > 1e-3).or_else(|| {
            // Nothing is drawn yet, so show the origin and all of the part, when it is larger than the usual view.
            let b = self.result.solid.as_ref()?.bounds;
            let reach = b.min.iter().chain(&b.max).fold(0.0_f64, |m, x| m.max(x.abs()));
            let zero = |k: usize| (b.min[k].min(0.0), b.max[k].max(0.0));
            let (x, y, z) = (zero(0), zero(1), zero(2));
            (reach > EMPTY_REACH).then_some(Aabb { min: [x.0, y.0, z.0], max: [x.1, y.1, z.1] })
        });
        self.viewport.look_at(sketch.plane, sketch.offset, bounds);
        self.editor = Some(Editor::new(&self.doc, feature, self.selected));
        self.selected = feature;
        self.show_outline();
    }

    pub(crate) fn finish_sketch(&mut self) {
        self.use_drafts();
        if let Some(editor) = self.editor.take() {
            self.selected = editor.back.min(self.doc.features().len() - 1);
        }
        self.drafts.retain(|target, _| *target == Target::Name);
        self.viewport.leave_plane();
        self.show_outline();
    }

    pub(crate) fn refresh_editor(&mut self) {
        let Some(editor) = &mut self.editor else { return };
        if !editor.refresh(&self.doc) {
            self.editor = None;
            self.viewport.leave_plane();
            return;
        }
        // The plane can be changed, and undone, while the sketch is open.
        let sketch = self.doc.sketch(editor.feature).expect("just refreshed");
        self.drafts.retain(|target, _| match target {
            Target::Sketch { id, .. } => sketch.find(id).or_else(|| sketch.find_constraint(id)).is_some(),
            _ => true,
        });
        match &mut self.viewport.flat {
            Some(flat) if flat.plane == sketch.plane => {
                flat.offset = sketch.offset;
                flat.bounds = bounds_of(sketch);
            }
            _ => self.viewport.look_at(sketch.plane, sketch.offset, bounds_of(sketch)),
        }
    }

    /// Shows the selected sketch, or the one of the selected pad, in space.
    pub(crate) fn show_outline(&mut self) {
        self.viewport.outline.clear();
        if self.editor.is_some() {
            return;
        }
        let Some(sketch) = self.doc.sketch(self.selected) else { return };
        let mut lines = Vec::new();
        for e in &sketch.entities {
            let points = polyline(&e.kind, |p| sketch.at(p));
            let place = |p: Vec2| sketch.plane.place(p, sketch.offset);
            lines.extend(points.windows(2).map(|w| [place(w[0]), place(w[1])]));
            if let (EntityKind::Circle { .. }, [first, .., last]) = (&e.kind, &points[..]) {
                lines.push([place(*last), place(*first)]);
            }
        }
        self.viewport.outline = lines;
    }

    /// Changes the open sketch and solves it. When that is refused the reason is shown, and false returned.
    pub(crate) fn change_sketch(&mut self, change: impl FnOnce(&mut SketchDraft<'_>)) -> bool {
        self.use_drafts();
        let Some(editor) = &mut self.editor else { return false };
        match self.doc.with_sketch(editor.feature, change) {
            Ok(doc) => {
                self.set(doc);
                true
            }
            Err(why) => {
                let sketch = self.doc.sketch(editor.feature).expect("the editor has a sketch");
                editor.message = Some(Message { text: strings::refused(sketch, &why), offer: None });
                editor.blamed = match why {
                    pc_doc::Refused::Conflicting(ids) => ids,
                    _ => vec![],
                };
                false
            }
        }
    }

    pub(crate) fn delete_in_sketch(&mut self) {
        let Some(editor) = &mut self.editor else { return };
        let ids = std::mem::take(&mut editor.selection);
        if !ids.is_empty() && !self.change_sketch(|s| s.remove(&ids)) {
            // Still there, so still selected.
            if let Some(editor) = &mut self.editor {
                editor.selection = ids;
            }
        }
    }

    /// Finds what is under the pointer, or a round place for a new point.
    fn place(&self, sketch: &Sketch, at: Pos2, reach: f32) -> Place {
        let view = &self.viewport;
        let drawing = Drawing { sketch, view };
        let [x, y] = view.to_sketch(at);
        let Some(hit) = drawing.hit(at, reach) else {
            let at = [snap(x, view.scale()), snap(y, view.scale())];
            return Place { at, point: None, on: None };
        };
        let id = Some(sketch.entities[hit].id.clone());
        match sketch.entities[hit].kind {
            EntityKind::Point { at } => Place { at, point: id, on: None },
            EntityKind::Line { a, b } => {
                let (a, d) = (sketch.at(a), minus(sketch.at(b), sketch.at(a)));
                let t = (d[0] * (x - a[0]) + d[1] * (y - a[1])) / (d[0] * d[0] + d[1] * d[1]);
                Place { at: [a[0] + t * d[0], a[1] + t * d[1]], point: None, on: id }
            }
            _ => {
                let (c, r) = sketch.round(hit).unwrap_or_default();
                let way = minus([x, y], c);
                let by = r / length(way).max(1e-9);
                Place { at: [c[0] + way[0] * by, c[1] + way[1] * by], point: None, on: id }
            }
        }
    }

    /// Takes one click of a drawing tool.
    fn click_with_tool(&mut self, at: Pos2, reach: f32) {
        let Some(editor) = &self.editor else { return };
        let Some(sketch) = self.doc.sketch(editor.feature) else { return };
        let (tool, construction) = (editor.tool, editor.construction);
        let auto = self.auto_level;
        let raw = self.viewport.to_sketch(at);
        let scale = self.viewport.scale();
        let place = self.place(sketch, at, reach);
        let mut placed = editor.placed.clone();
        let turn = editor.turn;
        placed.push(place);
        let same = |a: &Place, b: &Place| {
            (a.point.is_some() && a.point == b.point) || length(minus(a.at, b.at)) * scale < 1.0
        };

        let mut next = vec![];
        match (tool, &placed[..]) {
            (Tool::Point, [p]) => {
                if p.point.is_none() {
                    self.change_sketch(|s| {
                        point(s, p);
                    });
                }
            }
            // Clicking the last point again ends a chain.
            (Tool::Line, [a, b]) if same(a, b) => {}
            (Tool::Line, [a, b]) => {
                let mut end = None;
                let level = auto && b.point.is_none() && b.on.is_none();
                let done = self.change_sketch(|s| {
                    let (p, q) = (point(s, a), point(s, b));
                    let line = s.line(&p, &q, construction);
                    if level && a.at[1] == b.at[1] {
                        s.constrain(ConstraintType::Horizontal, &[&line], None);
                    } else if level && a.at[0] == b.at[0] {
                        s.constrain(ConstraintType::Vertical, &[&line], None);
                    }
                    end = Some(q);
                });
                // A point that was there already closes the outline, or ends it on purpose.
                if done && b.point.is_none() {
                    let sketch = self.editor.as_ref().and_then(|e| self.doc.sketch(e.feature));
                    let found = sketch.zip(end).and_then(|(s, id)| Some((s.at(s.find(&id)?), id)));
                    next.extend(found.map(|(at, id)| Place { at, point: Some(id), on: None }));
                }
            }
            (Tool::Rectangle, [a, c]) => {
                let [w, h] = minus(c.at, a.at);
                if w.abs().min(h.abs()) * scale < 1.0 {
                    placed.pop();
                    next = placed;
                } else {
                    self.change_sketch(|s| {
                        let corner = |at| Place { at, point: None, on: None };
                        let p = point(s, a);
                        let q = point(s, &corner([c.at[0], a.at[1]]));
                        let r = point(s, c);
                        let t = point(s, &corner([a.at[0], c.at[1]]));
                        for (k, (from, to)) in
                            [(&p, &q), (&q, &r), (&r, &t), (&t, &p)].into_iter().enumerate()
                        {
                            let line = s.line(from, to, construction);
                            if !auto {
                                continue;
                            }
                            let kind = if k % 2 == 0 {
                                ConstraintType::Horizontal
                            } else {
                                ConstraintType::Vertical
                            };
                            s.constrain(kind, &[&line], None);
                        }
                    });
                }
            }
            (Tool::Circle, [c, edge]) => {
                let r = match &edge.point {
                    Some(_) => length(minus(edge.at, c.at)),
                    None => snap(length(minus(raw, c.at)), scale),
                };
                if r * scale < 1.0 {
                    placed.pop();
                    next = placed;
                } else {
                    self.change_sketch(|s| {
                        let centre = point(s, c);
                        let circle = s.circle(&centre, r, SEGMENTS, construction);
                        if let Some(p) = &edge.point {
                            s.constrain(ConstraintType::PointOn, &[p, &circle], None);
                        }
                    });
                }
            }
            (Tool::Arc, [c, a]) if same(c, a) => {
                placed.pop();
                next = placed;
            }
            (Tool::Arc, [c, a, b]) => {
                if same(a, b) || same(c, b) {
                    placed.pop();
                    next = placed;
                } else {
                    let from = minus(a.at, c.at);
                    let to = minus(if b.point.is_some() { b.at } else { raw }, c.at);
                    let (start, end) = (from[1].atan2(from[0]), to[1].atan2(to[0]));
                    // Without a pointer that moves, as on a phone, the short way.
                    let turned = turn.map_or(0.0, |(last, total)| total + wrap(end - last));
                    let left = if turned == 0.0 { wrap(end - start) >= 0.0 } else { turned > 0.0 };
                    let mut b = b.clone();
                    if b.point.is_none() {
                        let r = length(from);
                        b.at = [c.at[0] + r * end.cos(), c.at[1] + r * end.sin()];
                    }
                    let sweep = if left { end - start } else { start - end }.rem_euclid(TAU);
                    let segments = ((sweep / TAU * f64::from(SEGMENTS)).ceil() as u32).max(1);
                    self.change_sketch(|s| {
                        let (c, a, b) = (point(s, c), point(s, a), point(s, &b));
                        // The file knows only arcs that run counter-clockwise.
                        let ends = if left { [&*c, &*a, &*b] } else { [&*c, &*b, &*a] };
                        s.arc(ends, segments, construction);
                    });
                }
            }
            _ => next = placed,
        }
        if let Some(editor) = &mut self.editor {
            editor.placed = next;
            editor.turn = None;
        }
    }

    fn grab(&mut self, entity: usize, from: Vec2) {
        let Some(editor) = &mut self.editor else { return };
        let sketch = self.doc.sketch(editor.feature).expect("the editor has a sketch");
        let drag = match Drag::new(sketch) {
            Ok(drag) => drag,
            Err(_) => {
                // Changing nothing fails for the same reason, and says so.
                self.change_sketch(|_| {});
                return;
            }
        };
        let solved = drag.sketch();
        let (points, circle) = match solved.entities[entity].kind {
            EntityKind::Point { at } => (vec![(entity, at)], None),
            EntityKind::Circle { center, .. } => (vec![], Some((entity, solved.at(center)))),
            ref kind => (kind.points().into_iter().map(|p| (p, solved.at(p))).collect(), None),
        };
        editor.grab = Some(Grab { drag, from, points, circle });
    }

    /// Everything the pointer and the keys do in the view while a sketch is open, and its picture.
    pub(crate) fn canvas(&mut self, ui: &mut Ui, response: &Response) {
        let (touch, many) = ui.input(|i| (i.any_touches(), i.multi_touch().is_some()));
        let reach = if touch { REACH_TOUCH } else { REACH_MOUSE };
        let pointer = response.interact_pointer_pos().or_else(|| response.hover_pos());
        self.sketch_keys(ui);
        let Some(editor) = &mut self.editor else { return };
        let drawing = editor.tool != Tool::Select;

        if many {
            // Two fingers move and zoom the view.
            editor.grab = None;
            editor.panning = false;
            if std::mem::take(&mut editor.pressed) {
                editor.placed.clear();
            }
        } else if response.drag_started_by(PointerButton::Primary) {
            let start = ui.input(|i| i.pointer.press_origin()).or(pointer).unwrap_or_default();
            if drawing {
                if editor.placed.is_empty() && editor.tool != Tool::Point {
                    self.click_with_tool(start, reach);
                }
                if let Some(editor) = &mut self.editor {
                    editor.pressed = true;
                }
            } else {
                self.use_drafts();
                let hit = self.sketch_drawing().and_then(|d| d.hit(start, reach));
                match hit {
                    Some(entity) => self.grab(entity, self.viewport.to_sketch(start)),
                    None => self.editor.iter_mut().for_each(|e| e.panning = true),
                }
            }
        } else if response.drag_stopped_by(PointerButton::Primary) {
            editor.panning = false;
            let pressed = std::mem::take(&mut editor.pressed);
            if let Some(grab) = editor.grab.take() {
                let edited = self.doc.with_solved(editor.feature, grab.drag.sketch());
                self.apply(edited);
            } else if drawing
                && pressed
                && let Some(at) = pointer
            {
                self.click_with_tool(at, reach);
            }
        } else if response.clicked_by(PointerButton::Primary)
            && let Some(at) = pointer
        {
            if drawing {
                self.click_with_tool(at, reach);
            } else {
                self.click_to_select(ui, at, reach);
            }
        }

        if response.dragged_by(PointerButton::Primary)
            && let (Some(editor), Some(at)) = (&mut self.editor, pointer)
        {
            if let Some(grab) = &mut editor.grab {
                let to = self.viewport.to_sketch(at);
                let by = minus(to, grab.from);
                let points: Vec<(usize, Vec2)> =
                    grab.points.iter().map(|&(p, [x, y])| (p, [x + by[0], y + by[1]])).collect();
                let radii: Vec<(usize, f64)> =
                    grab.circle.iter().map(|&(c, centre)| (c, length(minus(to, centre)))).collect();
                grab.drag.pull(&points, &radii);
            } else if editor.panning {
                self.viewport.pan(response.drag_delta());
            }
        }
        self.follow_turn(pointer);
        self.draw(ui, response.rect, pointer.filter(|_| !many), reach);
        if response.clicked() || response.dragged() || response.drag_stopped() {
            ui.ctx().request_repaint();
        }
    }

    /// Keeps count of the way the pointer takes around the centre of a new arc.
    fn follow_turn(&mut self, pointer: Option<Pos2>) {
        let Some(editor) = &mut self.editor else { return };
        let (Tool::Arc, [centre, start], Some(at)) = (editor.tool, &editor.placed[..], pointer) else {
            return;
        };
        let angle = |p: Vec2| {
            let [x, y] = minus(p, centre.at);
            y.atan2(x)
        };
        let now = angle(self.viewport.to_sketch(at));
        let (last, total) = editor.turn.unwrap_or((angle(start.at), 0.0));
        // Back over the start the arc changes its direction.
        let total = total + wrap(now - last);
        editor.turn = Some((now, if total.abs() > TAU { total % TAU } else { total }));
    }

    fn sketch_keys(&mut self, ui: &Ui) {
        if ui.ctx().egui_wants_keyboard_input() || self.dialog.is_some() {
            return;
        }
        let pressed = |key| ui.input(|i| i.key_pressed(key) && i.modifiers.is_none());
        if pressed(Key::Delete) || pressed(Key::Backspace) {
            self.delete_in_sketch();
        }
        if pressed(Key::Escape)
            && let Some(editor) = &mut self.editor
        {
            if editor.grab.is_some() || !editor.placed.is_empty() {
                editor.grab = None;
                editor.placed.clear();
                editor.turn = None;
            } else if editor.tool != Tool::Select {
                editor.use_tool(Tool::Select);
            } else {
                editor.selection.clear();
            }
        }
    }

    fn sketch_drawing(&self) -> Option<Drawing<'_>> {
        let sketch = self.doc.sketch(self.editor.as_ref()?.feature)?;
        Some(Drawing { sketch, view: &self.viewport })
    }

    fn click_to_select(&mut self, ui: &Ui, at: Pos2, reach: f32) {
        let Some(drawing) = self.sketch_drawing() else { return };
        let sketch = drawing.sketch;
        let point = |e: &usize| matches!(sketch.entities[*e].kind, EntityKind::Point { .. });
        let hit = drawing.hit(at, reach);
        // A label may lie over a curve, but not over a point.
        let label = drawing.labels().into_iter().find(|(_, p, text, _)| label_rect(*p, text).contains(at));
        let id = match (hit.filter(point), label) {
            (None, Some((k, ..))) => Some(sketch.constraints[k].id.clone()),
            _ => hit.map(|e| sketch.entities[e].id.clone()),
        };
        self.use_drafts();
        let Some(editor) = &mut self.editor else { return };
        editor.message = None;
        editor.blamed.clear();
        match id {
            None => editor.selection.clear(),
            Some(id) => {
                let feature = editor.feature;
                if let Some(sketch) = self.doc.sketch(feature) {
                    editor.toggle(sketch, &id);
                    // A size is there to be typed over.
                    let size = sketch.find_constraint(&id).map(|k| &sketch.constraints[k]);
                    if size.is_some_and(|k| k.driving && k.value.is_some()) && editor.selection.contains(&id)
                    {
                        let target = Target::Sketch { feature, id, field: "value" };
                        field::focus(ui, &target);
                    }
                }
            }
        }
    }

    /// Draws the sketch, or how it is while something is dragged.
    fn draw(&mut self, ui: &Ui, rect: Rect, pointer: Option<Pos2>, reach: f32) {
        let Some(editor) = &self.editor else { return };
        let Some(stored) = self.doc.sketch(editor.feature) else { return };
        let sketch = editor.grab.as_ref().map_or(stored, |g| g.drag.sketch());
        let view = &self.viewport;
        let drawing = Drawing { sketch, view };
        let colours = palette(ui.theme()).sketch;
        let wrong = theme::error(ui.visuals());
        let painter = ui.painter().with_clip_rect(rect);
        let hover = pointer.filter(|_| editor.grab.is_none()).and_then(|p| drawing.hit(p, reach));
        let chosen = |id: &String| editor.selection.contains(id);
        let mut places = Vec::new();

        let is_point = |i: &usize| matches!(sketch.entities[*i].kind, EntityKind::Point { .. });
        let (points, curves): (Vec<usize>, Vec<usize>) = (0..sketch.entities.len()).partition(is_point);
        for i in curves.into_iter().chain(points) {
            let e = &sketch.entities[i];
            let settled = editor.analysis.settled.get(i).copied().unwrap_or(false);
            let colour = self.colour(&colours, chosen(&e.id), e.construction, settled);
            let line = drawing.line(i);
            if let [at] = line[..] {
                let r = if hover == Some(i) || chosen(&e.id) { 5.5 } else { 3.5 };
                painter.circle_filled(at, r, colour);
                places.push((format!("entity:{}", e.id), at));
                continue;
            }
            let width = if hover == Some(i) || chosen(&e.id) { 3.5 } else { 2.0 };
            let stroke = Stroke::new(if e.construction { width * 0.7 } else { width }, colour);
            if e.construction {
                painter.extend(Shape::dashed_line(&line, stroke, 7.0, 5.0));
            } else {
                painter.add(Shape::line(line, stroke));
            }
            places.push((format!("entity:{}", e.id), drawing.anchor(i).0));
        }
        let font = FontId::proportional(12.0);
        let back = palette(ui.theme()).background.gamma_multiply(0.8);
        let redundant = &editor.analysis.redundant;
        for (k, at, text, lines) in drawing.labels() {
            let id = &sketch.constraints[k].id;
            let colour = if editor.blamed.contains(id) || redundant.contains(&k) {
                wrong
            } else if chosen(id) {
                colours.selected
            } else {
                colours.mark
            };
            for [a, b] in lines {
                painter.line_segment([a, b], Stroke::new(1.0, colour.gamma_multiply(0.7)));
            }
            painter.rect_filled(label_rect(at, &text), 3.0, back);
            painter.text(at, Align2::CENTER_CENTER, text, font.clone(), colour);
            places.push((format!("mark:{id}"), at));
        }

        if editor.tool != Tool::Select {
            let place = pointer.map(|p| (self.place(stored, p, reach), view.to_sketch(p)));
            let stroke = Stroke::new(1.5, colours.selected);
            for line in preview(editor, place.as_ref(), view.scale()) {
                painter.add(Shape::line(line.into_iter().map(|p| view.to_screen(p)).collect(), stroke));
            }
            for p in &editor.placed {
                painter.circle_filled(view.to_screen(p.at), 4.0, colours.selected);
            }
            if let Some((p, _)) = &place {
                // A ring where the click would use what is there.
                let at = view.to_screen(p.at);
                if p.point.is_some() || p.on.is_some() {
                    painter.circle_stroke(at, 7.0, stroke);
                } else {
                    painter.circle_filled(at, 2.5, colours.selected);
                }
            }
        }
        for (name, at) in places {
            self.places.insert(name, Rect::from_center_size(at, egui::vec2(2.0, 2.0)));
        }
    }

    fn colour(&self, c: &SketchPalette, chosen: bool, construction: bool, settled: bool) -> Color32 {
        match (chosen, construction, settled) {
            (true, ..) => c.selected,
            (_, _, true) => c.settled,
            (_, true, _) => c.construction,
            _ => c.free,
        }
    }
}

/// The unfinished curve, up to the pointer.
fn preview(editor: &Editor, pointer: Option<&(Place, Vec2)>, scale: f64) -> Vec<Vec<Vec2>> {
    let Some((place, raw)) = pointer else { return vec![] };
    let round = |c: Vec2, r: f64, from: f64, by: f64| -> Vec<Vec2> {
        let at = |k: i32| from + by * f64::from(k) / 48.0;
        (0..=48).map(|k| [c[0] + r * at(k).cos(), c[1] + r * at(k).sin()]).collect()
    };
    match (editor.tool, &editor.placed[..]) {
        (Tool::Line, [a]) => vec![vec![a.at, place.at]],
        (Tool::Rectangle, [a]) => {
            let ([x, y], [u, v]) = (a.at, place.at);
            vec![vec![[x, y], [u, y], [u, v], [x, v], [x, y]]]
        }
        (Tool::Circle, [c]) => {
            let near = length(minus(*raw, c.at));
            let r = if place.point.is_some() { length(minus(place.at, c.at)) } else { snap(near, scale) };
            vec![round(c.at, r, 0.0, TAU)]
        }
        (Tool::Arc, [c]) => vec![vec![c.at, place.at]],
        (Tool::Arc, [c, a]) => {
            let from = minus(a.at, c.at);
            let total = editor.turn.map_or(0.0, |t| t.1).clamp(-2.0 * PI, 2.0 * PI);
            vec![round(c.at, length(from), from[1].atan2(from[0]), total)]
        }
        _ => vec![],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_points_get_short_numbers() {
        // 5 screen points are 0.83 mm, so steps of 1 mm; then 0.05, 5 and 50.
        for (x, scale, want) in
            [(12.34, 6.0, 12.0), (12.34, 120.0, 12.35), (12.34, 1.5, 10.0), (-130.0, 0.1, -150.0)]
        {
            assert_eq!(snap(x, scale), want, "{x} at {scale}");
        }
        assert!(snap(-0.1, 6.0).is_sign_positive());
    }
}
