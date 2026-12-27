//! The panels around an open sketch, and what is done with a finished one.

use egui::{Button, ComboBox, Panel, RichText, ScrollArea, Ui};
use pc_doc::{BooleanOp, CornerRefused};
use pc_geom::Aabb;
use pc_sketch::{
    ConstraintType, CornerCut, CornerFault, EntityKind, Plane, SAME, SOLVED, Sketch, ValueRule, corner_size,
    profile,
};
use serde_json::json;

use crate::app::Dialog;
use crate::field::{self, Target};
use crate::panels::{row_label, show_number};
use crate::sketcher::{Message, Tool};
use crate::{App, Platform, strings, theme};

/// Height of a new pad, and depth of a new pocket.
const HEIGHT: f64 = 10.0;
const DEPTH: f64 = 5.0;
/// Steps of a new arc in a corner.
const CORNER_STEPS: u32 = 8;
/// How far the tool of a pocket sticks out of the part, so that it does not end exactly on its face.
const OUT: f64 = 1.0;

/// The lowest and highest height above a plane.
fn heights(plane: Plane, bounds: &Aabb) -> (f64, f64) {
    let (a, b) = (plane.local(bounds.min)[2], plane.local(bounds.max)[2]);
    (a.min(b), a.max(b))
}

/// `h` and `h2` of a pocket into something between two heights: from a face or from outside it goes inward, and
/// inside the part the plane of the sketch becomes the floor.
fn pocket_reach(offset: f64, (low, high): (f64, f64)) -> [f64; 2] {
    let depth = DEPTH.min((high - low) / 2.0);
    if offset >= high - SAME {
        [OUT, offset - high + depth]
    } else if offset <= low + SAME {
        [low - offset + depth, OUT]
    } else {
        [high - offset + OUT, 0.0]
    }
}

/// Green when nothing can move.
pub(crate) fn freedom_text(ui: &Ui, dof: usize, text: String) -> RichText {
    let text = RichText::new(text).strong();
    if dof == 0 { text.color(theme::palette(ui.theme()).sketch.settled) } else { text }
}

impl<P: Platform> App<P> {
    pub(crate) fn new_sketch(&mut self, plane: Plane) {
        self.use_drafts();
        if self.apply(self.doc.with_new_sketch(plane, 0.0)) {
            self.selected = self.doc.features().len() - 1;
            self.edit_sketch(self.selected);
        }
    }

    pub(crate) fn sketch_number(&self, feature: usize, id: &str, field: &str) -> Option<f64> {
        let sketch = self.doc.sketch(feature)?;
        if let Some(k) = sketch.find_constraint(id) {
            return sketch.constraints[k].value;
        }
        match (&sketch.entities[sketch.find(id)?].kind, field) {
            (EntityKind::Point { at }, "x") => Some(at[0]),
            (EntityKind::Point { at }, "y") => Some(at[1]),
            (EntityKind::Circle { r, .. }, "r") => Some(*r),
            (EntityKind::Circle { segments, .. } | EntityKind::Arc { segments, .. }, "segments") => {
                Some(f64::from(*segments))
            }
            _ => None,
        }
    }

    /// The row of drawing tools over the view.
    pub(crate) fn sketch_tools(&mut self, ui: &mut Ui) {
        ui.add_space(2.0);
        ui.horizontal_wrapped(|ui| {
            self.tool_buttons(ui);
            self.delete_button(ui);
            ui.separator();
            self.finish_button(ui);
        });
        ui.add_space(2.0);
    }

    pub(crate) fn finish_button(&mut self, ui: &mut Ui) {
        if self.button(ui, strings::FINISH) {
            self.finish_sketch();
        }
    }

    pub(crate) fn delete_button(&mut self, ui: &mut Ui) {
        let some = self.editor.as_ref().is_some_and(|e| !e.selection.is_empty());
        let delete = ui.add_enabled(some, Button::new(strings::DELETE));
        self.note(strings::DELETE, &delete);
        if delete.clicked() {
            self.delete_in_sketch();
        }
    }

    /// The tools, and how they draw.
    pub(crate) fn tool_buttons(&mut self, ui: &mut Ui) {
        for tool in Tool::ALL {
            let Some(now) = self.editor.as_ref().map(|e| e.tool) else { return };
            let response = ui.selectable_label(now == tool, strings::tool(tool));
            self.note(format!("tool:{}", strings::tool(tool)), &response);
            if response.clicked() {
                self.use_drafts();
                self.editor.iter_mut().for_each(|e| e.use_tool(tool));
            }
        }
        ui.separator();
        self.construction_box(ui);
        let auto = ui.checkbox(&mut self.auto_level, strings::AUTO_LEVEL);
        self.note(strings::AUTO_LEVEL, &auto);
        auto.on_hover_text(strings::AUTO_LEVEL_HELP);
    }

    /// For the selected curves, or for the next ones when none is selected.
    fn construction_box(&mut self, ui: &mut Ui) {
        let Some(editor) = &self.editor else { return };
        let Some(sketch) = self.doc.sketch(editor.feature) else { return };
        let curves: Vec<(String, bool)> = editor
            .selection
            .iter()
            .filter_map(|id| Some(&sketch.entities[sketch.find(id)?]))
            .filter(|e| !matches!(e.kind, EntityKind::Point { .. }))
            .map(|e| (e.id.clone(), e.construction))
            .collect();
        let mut on = if curves.is_empty() { editor.construction } else { curves.iter().all(|c| c.1) };
        let response = ui.checkbox(&mut on, strings::CONSTRUCTION).on_hover_text(strings::CONSTRUCTION_HELP);
        self.note(strings::CONSTRUCTION, &response);
        if !response.changed() {
            return;
        }
        if curves.is_empty() {
            self.editor.iter_mut().for_each(|e| e.construction = on);
            return;
        }
        self.change_sketch(|s| {
            for (id, _) in &curves {
                if on { s.set(id, "construction", true.into()) } else { s.unset(id, "construction") }
            }
        });
    }

    /// How free the sketch is and what to do next, in a line over the view.
    pub(crate) fn sketch_hint(&mut self, ui: &mut Ui) {
        let Some(editor) = &self.editor else { return };
        ui.horizontal_wrapped(|ui| {
            ui.label(freedom_text(ui, editor.analysis.dof, strings::freedom(editor.analysis.dof)));
            ui.label(strings::hint(editor.tool, editor.placed()));
        });
    }

    /// Why a change was not made, under the view until it is closed.
    pub(crate) fn sketch_message(&mut self, ui: &mut Ui) {
        let Some(message) = self.editor.as_ref().and_then(|e| e.message.as_ref()) else { return };
        let (text, offer) = (self.words(&message.text), message.offer.clone());
        let mut add = None;
        let mut close = false;
        let most = ui.available_height() * 0.4;
        Panel::bottom("sketch message").show(ui, |ui| {
            ScrollArea::vertical().max_height(most).auto_shrink([false, true]).show(ui, |ui| {
                ui.colored_label(theme::error(ui.visuals()), text);
            });
            ui.horizontal(|ui| {
                if offer.is_some() && self.button(ui, strings::MEASURE_INSTEAD) {
                    add = offer;
                }
                close = self.button(ui, strings::CLOSE);
            });
        });
        if let Some((kind, refs)) = add {
            let refs: Vec<&str> = refs.iter().map(String::as_str).collect();
            self.change_sketch(|s| {
                let id = s.constrain(kind, &refs, None);
                s.set(&id, "driving", false.into());
            });
        } else if close && let Some(editor) = &mut self.editor {
            editor.message = None;
            editor.blamed.clear();
        }
    }

    pub(crate) fn constraint_buttons(&mut self, ui: &mut Ui) {
        ui.add_space(4.0);
        ui.heading(strings::ADD_CONSTRAINT);
        ui.horizontal_wrapped(|ui| self.constraint_choice(ui, true));
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| self.corner_buttons(ui, true));
    }

    /// The two lines of the selected corner: chosen themselves, or by a point they share. Two points in one place
    /// count as one. None when that is not what is selected; a point where the ends are not of two lines gives none.
    fn chosen_corner(&self) -> Option<Option<[usize; 2]>> {
        let editor = self.editor.as_ref()?;
        let sketch = self.doc.sketch(editor.feature)?;
        let chosen: Vec<usize> = editor.selection.iter().filter_map(|id| sketch.find(id)).collect();
        let is_line = |e: &usize| matches!(sketch.entities[*e].kind, EntityKind::Line { .. });
        match chosen[..] {
            [a, b] if is_line(&a) && is_line(&b) => Some(Some([a, b])),
            [p] if matches!(sketch.entities[p].kind, EntityKind::Point { .. }) => {
                let joined = |k: &&pc_sketch::Constraint| {
                    k.kind == Some(ConstraintType::Coincident) && k.driving && k.refs.contains(&p)
                };
                let mut points: Vec<usize> =
                    sketch.constraints.iter().filter(joined).flat_map(|k| k.refs.clone()).collect();
                points.push(p);
                let ends = |e: &usize| {
                    let e = &sketch.entities[*e];
                    !e.construction
                        && e.kind.ends().is_some_and(|ends| ends.iter().any(|q| points.contains(q)))
                };
                let curves: Vec<usize> = (0..sketch.entities.len()).filter(ends).collect();
                match curves[..] {
                    [] | [_] => None,
                    [a, b] if is_line(&a) && is_line(&b) => Some(Some([a, b])),
                    _ => Some(None),
                }
            }
            _ => None,
        }
    }

    /// Rounds or bevels the selected corner. Without `all`, the buttons are there only for a corner. Returns whether
    /// one is selected.
    pub(crate) fn corner_buttons(&mut self, ui: &mut Ui, all: bool) -> bool {
        let corner = self.chosen_corner();
        if corner.is_none() && !all {
            return false;
        }
        for (text, name, round) in
            [(strings::ROUND_CORNER, "corner:round", true), (strings::BEVEL_CORNER, "corner:bevel", false)]
        {
            let response = ui.add_enabled(corner.is_some(), Button::new(text));
            self.note(name, &response);
            let response = response.on_hover_text(strings::CORNER_NEEDS);
            if response.on_disabled_hover_text(strings::CORNER_NEEDS).clicked() {
                self.cut_corner(ui, corner.flatten(), round);
            }
        }
        corner.is_some()
    }

    fn cut_corner(&mut self, ui: &Ui, lines: Option<[usize; 2]>, round: bool) {
        self.use_drafts();
        let Some(editor) = &mut self.editor else { return };
        let feature = editor.feature;
        let Some(sketch) = self.doc.sketch(feature) else { return };
        let result = match lines {
            None => Err(CornerRefused::Fault(CornerFault::Corner)),
            Some(lines) => {
                // The size counts only when there is a corner to cut.
                let size = corner_size(sketch, lines, round).unwrap_or(1.0);
                let cut = if round {
                    CornerCut::Fillet { r: size, segments: CORNER_STEPS }
                } else {
                    CornerCut::Chamfer { d: size, d2: size }
                };
                self.doc.with_corner(feature, lines.map(|l| sketch.entities[l].id.as_str()), cut)
            }
        };
        match result {
            Ok((doc, corner)) => {
                self.set(doc);
                let id = corner.sizes[0].clone();
                if let Some(editor) = &mut self.editor {
                    editor.selection = vec![id.clone()];
                }
                field::focus(ui, &Target::Sketch { feature, id, field: "value" });
            }
            Err(why) => {
                editor.message = Some(Message { text: strings::corner_refused(sketch, &why), offer: None });
            }
        }
    }

    /// Buttons for the constraints that fit the selected parts, and disabled ones for the others when `all` are
    /// wanted. Returns how many fit.
    pub(crate) fn constraint_choice(&mut self, ui: &mut Ui, all: bool) -> usize {
        let Some(editor) = &self.editor else { return 0 };
        let Some(sketch) = self.doc.sketch(editor.feature) else { return 0 };
        let chosen: Vec<usize> = editor.selection.iter().filter_map(|id| sketch.find(id)).collect();
        let fits: Vec<(ConstraintType, Option<Vec<usize>>)> =
            ConstraintType::ALL.iter().map(|&kind| (kind, sketch.arrange(kind, &chosen))).collect();
        let count = fits.iter().filter(|(_, refs)| refs.is_some()).count();
        let mut clicked = None;
        for (kind, refs) in fits.into_iter().filter(|(_, refs)| all || refs.is_some()) {
            let response = ui.add_enabled(refs.is_some(), Button::new(strings::constraint(kind)));
            self.note(format!("constrain:{}", kind.as_str()), &response);
            let response = response.on_hover_text(strings::needs(kind));
            if response.on_disabled_hover_text(strings::needs(kind)).clicked() {
                clicked = refs.map(|refs| (kind, refs));
            }
        }
        if let Some((kind, refs)) = clicked {
            self.add_constraint(ui, kind, &refs);
        }
        count
    }

    fn add_constraint(&mut self, ui: &Ui, kind: ConstraintType, refs: &[usize]) {
        let Some(editor) = &mut self.editor else { return };
        let feature = editor.feature;
        let Some(sketch) = self.doc.sketch(feature) else { return };
        let names: Vec<String> = refs.iter().map(|&r| sketch.entities[r].id.clone()).collect();
        // A size starts at what it is now, so adding one moves nothing.
        let value = sketch.measure(kind, refs);
        if kind.value_rule() == ValueRule::Positive && value.is_some_and(|v| v <= SAME) {
            editor.message = Some(Message { text: strings::TOO_SMALL.into(), offer: None });
            return;
        }
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let mut id = String::new();
        if self.change_sketch(|s| id = s.constrain(kind, &refs, value)) {
            let Some(editor) = &mut self.editor else { return };
            editor.selection.clear();
            if value.is_some() {
                editor.selection.push(id.clone());
                let target = Target::Sketch { feature, id, field: "value" };
                field::focus(ui, &target);
            }
        } else if value.is_some()
            && let Some(message) = self.editor.as_mut().and_then(|e| e.message.as_mut())
            && self.doc.sketch(feature).is_some_and(|s| s.unknown_constraint().is_none())
        {
            message.offer = Some((kind, names));
        }
    }

    pub(crate) fn sketch_properties(&mut self, ui: &mut Ui) {
        let Some(editor) = &self.editor else { return };
        let feature = editor.feature;
        let Some(sketch) = self.doc.sketch(feature).cloned() else { return };
        let (analysis, open) = (editor.analysis.clone(), editor.open.clone());
        let selection = editor.selection.clone();
        ui.add_space(4.0);
        ui.heading(format!("{}  {}", self.name(&self.doc.features()[feature].id), strings::SKETCH));
        self.plane_rows(ui, feature, &sketch);

        let error = theme::error(ui.visuals());
        if sketch.unknown_constraint().is_some() {
            ui.colored_label(error, strings::LOCKED);
        }
        if analysis.worst > SOLVED {
            ui.colored_label(error, strings::UNSOLVED);
        }
        if let Some(open) = open {
            ui.weak(self.words(&format!("{}: {open}.", strings::NO_PAD)));
        }

        let chosen: Vec<usize> = selection.iter().filter_map(|id| sketch.find(id)).collect();
        if !chosen.is_empty() {
            ui.separator();
            ui.strong(strings::SELECTED);
            for e in chosen {
                self.entity_rows(ui, feature, &sketch, e);
            }
        }
        ui.separator();
        ui.strong(strings::CONSTRAINTS);
        if !analysis.redundant.is_empty() {
            let list: Vec<String> = analysis
                .redundant
                .iter()
                .map(|&k| strings::describe(&sketch, &sketch.constraints[k]))
                .collect();
            ui.colored_label(error, self.words(&format!("{} {}.", strings::REDUNDANT, list.join("; "))));
        }
        for k in 0..sketch.constraints.len() {
            let marked = analysis.redundant.contains(&k);
            ui.push_id(k, |ui| self.constraint_rows(ui, feature, &sketch, k, marked));
        }
    }

    fn plane_rows(&mut self, ui: &mut Ui, feature: usize, sketch: &Sketch) {
        let mut picked = None;
        ui.horizontal(|ui| {
            row_label(ui, strings::PLANE);
            ComboBox::from_id_salt("plane").selected_text(sketch.plane.as_str()).width(90.0).show_ui(
                ui,
                |ui| {
                    for plane in Plane::ALL {
                        if ui.selectable_label(plane == sketch.plane, strings::plane(plane)).clicked() {
                            picked = Some(plane);
                        }
                    }
                },
            );
        });
        self.target_row(ui, strings::OFFSET, &Target::Number { feature, path: &["offset"] }, "mm");
        if let Some(plane) = picked.filter(|p| *p != sketch.plane) {
            self.use_drafts();
            self.apply(self.doc.with_field(feature, "plane", plane.as_str().into()));
        }
    }

    fn entity_rows(&mut self, ui: &mut Ui, feature: usize, sketch: &Sketch, entity: usize) {
        let e = &sketch.entities[entity];
        ui.label(format!("{} {}", strings::entity(&e.kind), self.name(&e.id)));
        let rows: &[(&str, &'static str, &str)] = match e.kind {
            EntityKind::Point { .. } => &[("X", "x", "mm"), ("Y", "y", "mm")],
            EntityKind::Line { a, b } => {
                let ([x, y], [u, v]) = (sketch.at(a), sketch.at(b));
                ui.weak(format!("{} mm long", show_number((u - x).hypot(v - y))));
                &[]
            }
            EntityKind::Circle { .. } => &[("Radius", "r", "mm"), ("Segments", "segments", "")],
            EntityKind::Arc { .. } => {
                let r = sketch.round(entity).map_or(0.0, |r| r.1);
                ui.weak(format!("Radius {} mm", show_number(r)));
                &[("Segments", "segments", "")]
            }
        };
        for &(label, field, unit) in rows {
            self.target_row(ui, label, &Target::Sketch { feature, id: e.id.clone(), field }, unit);
        }
    }

    fn constraint_rows(&mut self, ui: &mut Ui, feature: usize, sketch: &Sketch, k: usize, marked: bool) {
        let constraint = &sketch.constraints[k];
        let id = constraint.id.clone();
        let (chosen, blamed) = self
            .editor
            .as_ref()
            .map_or((false, false), |e| (e.selection.contains(&id), e.blamed.contains(&id)));
        let refs: Vec<String> = constraint.refs.iter().map(|&r| self.name(&sketch.entities[r].id)).collect();
        let words = constraint.kind.map_or(strings::UNKNOWN, strings::constraint);
        let named = if constraint.kind.is_some() { refs.join(", ") } else { self.name(&id) };
        let mut remove = false;
        ui.horizontal(|ui| {
            let cross = Button::new("×");
            let small = if theme::is_touch(ui) {
                cross.min_size(egui::Vec2::splat(theme::FINGER))
            } else {
                cross.small()
            };
            let response = ui.add(small).on_hover_text(strings::REMOVE);
            self.note(format!("remove:{id}"), &response);
            remove = response.clicked();
            let mut text = RichText::new(format!("{words}  {named}"));
            if marked || blamed {
                text = text.color(theme::error(ui.visuals()));
            }
            let response = ui.selectable_label(chosen, text);
            self.note(format!("constraint:{id}"), &response);
            if response.clicked()
                && let Some(editor) = &mut self.editor
            {
                editor.toggle(sketch, &id);
            }
        });
        if remove {
            self.change_sketch(|s| s.remove(&[id]));
            return;
        }
        let Some(kind) = constraint.kind.filter(|kind| kind.value_rule() != ValueRule::None) else {
            return;
        };
        let measured = sketch.measure(kind, &constraint.refs);
        let mut only = !constraint.driving;
        if constraint.driving {
            let target = Target::Sketch { feature, id: id.clone(), field: "value" };
            self.target_row(ui, "", &target, strings::unit(kind));
        }
        // For a size that holds, the box is shown only when it matters.
        if constraint.driving && !chosen {
            return;
        }
        ui.horizontal(|ui| {
            row_label(ui, "");
            if !constraint.driving {
                ui.label(format!("{} {}", show_number(measured.unwrap_or_default()), strings::unit(kind)));
            }
            let response = ui.checkbox(&mut only, strings::MEASURE).on_hover_text(strings::MEASURE_HELP);
            self.note(format!("measure:{id}"), &response);
        });
        if only == constraint.driving {
            self.change_sketch(|s| {
                if only {
                    s.set(&id, "driving", false.into());
                } else {
                    s.unset(&id, "driving");
                    s.set(&id, "value", json!(measured));
                }
            });
        }
    }

    /// The properties of a sketch that is not open. What comes next is first, to be in reach on a phone.
    pub(crate) fn finished_sketch(&mut self, ui: &mut Ui, sketch: &Sketch) {
        let index = self.selected;
        ui.horizontal_wrapped(|ui| {
            if self.button(ui, strings::EDIT_SKETCH) {
                self.edit_sketch(index);
                return;
            }
            for (text, help, op) in [
                (strings::PAD, strings::PAD_HELP, None),
                (strings::PAD_JOIN, strings::PAD_JOIN_HELP, Some(BooleanOp::Union)),
                (strings::POCKET, strings::POCKET_HELP, Some(BooleanOp::Subtract)),
            ] {
                // Without a result there is nothing to join or to cut.
                let can = op.is_none() || self.result.solid.is_some();
                let response = ui.add_enabled(can, Button::new(text)).on_hover_text(help);
                self.note(text, &response);
                if response.clicked() {
                    self.pad(op);
                }
            }
        });
        if self.selected == index && self.editor.is_none() {
            ui.add_space(4.0);
            self.plane_rows(ui, index, sketch);
        }
    }

    /// Pads the selected sketch: on its own, onto the result, or out of it.
    fn pad(&mut self, op: Option<BooleanOp>) {
        self.use_drafts();
        let Some(sketch) = self.doc.sketch(self.selected) else { return };
        if let Err(e) = profile(sketch) {
            let lines = vec![format!("It cannot be used: {}.", e.message)];
            self.dialog = Some(Dialog::Notice { title: strings::NO_PAD.into(), lines });
            return;
        }
        let bounds = self.result.solid.as_ref().map(|s| s.bounds);
        let reach = match (op, bounds) {
            (Some(BooleanOp::Subtract), Some(b)) => pocket_reach(sketch.offset, heights(sketch.plane, &b)),
            _ => [HEIGHT, 0.0],
        };
        // The root can only be built on what comes before it, which the new steps do.
        let root = self.doc.root().to_owned();
        let target = op.map(|op| (root.as_str(), op));
        if self.apply(self.doc.with_pad(self.selected, reach, target)) {
            let made = self.doc.features().len() - 1;
            // For a union the pad has the heights.
            self.select(if op == Some(BooleanOp::Union) { made - 1 } else { made });
            self.viewport.fit = true;
        }
    }

    /// Makes a pocket reach out of the part on both sides.
    pub(crate) fn cut_through(&mut self, pad: usize, base: &str) {
        self.use_drafts();
        let pc_doc::Shape::Pad { sketch, .. } = &self.doc.features()[pad].shape else { return };
        let Some(sketch) = self.doc.position(sketch).and_then(|i| self.doc.sketch(i)) else { return };
        let (plane, offset) = (sketch.plane, sketch.offset);
        let Some(bounds) = self.bounds_of(base) else { return };
        let (low, high) = heights(plane, &bounds);
        let up = (high - offset + OUT).max(0.0);
        let down = (offset - low + OUT).max(0.0);
        let edited = self.doc.with_number(pad, &["h"], up).and_then(|d| d.with_number(pad, &["h2"], down));
        self.apply(edited);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pockets_go_into_the_part() {
        assert_eq!(pocket_reach(20.0, (0.0, 20.0)), [1.0, 5.0]);
        assert_eq!(pocket_reach(25.0, (0.0, 20.0)), [1.0, 10.0]);
        assert_eq!(pocket_reach(0.0, (0.0, 20.0)), [5.0, 1.0]);
        assert_eq!(pocket_reach(12.0, (0.0, 20.0)), [9.0, 0.0]);
        assert_eq!(pocket_reach(4.0, (0.0, 4.0)), [1.0, 2.0]);
        let bounds = Aabb { min: [0.0, -7.0, 1.0], max: [5.0, 3.0, 2.0] };
        assert_eq!(heights(Plane::XZ, &bounds), (-3.0, 7.0));
        assert_eq!(heights(Plane::YZ, &bounds), (0.0, 5.0));
    }
}
