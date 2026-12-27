//! What each part of the window shows.

use egui::{Align, ComboBox, Frame, Grid, Id, Layout, Modal, Rect, Response, RichText, Ui, UiBuilder};
use pc_doc::{BooleanOp, Cut, Document, FeatureType, Rim, Shape};
use pc_sketch::Plane;
use serde_json::json;

use crate::app::Dialog;
use crate::camera::StandardView;
use crate::field::{self, Action, Target};
use crate::{App, Platform, strings, theme};

const LABEL_WIDTH: f32 = 76.0;
const NUMBER_WIDTH: f32 = 90.0;
const LICENCES_PAGE: &str = "licences.html";

/// At most three decimals, without trailing zeros; very large and small values in powers of ten.
pub(crate) fn show_number(x: f64) -> String {
    if x != 0.0 && !(1e-3..1e9).contains(&x.abs()) {
        return format!("{x:.4e}");
    }
    let text = format!("{x:.3}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// A label at the left of a fixed width, so that the fields after it line up.
pub(crate) fn row_label(ui: &mut Ui, text: &str) {
    let size = egui::vec2(LABEL_WIDTH, ui.spacing().interact_size.y);
    ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
        ui.set_min_width(LABEL_WIDTH);
        ui.label(text);
    });
}

impl<P: Platform> App<P> {
    /// Remembers where a widget is, for tests.
    pub(crate) fn note(&mut self, name: impl Into<String>, response: &Response) {
        self.places.insert(name.into(), response.rect);
    }

    pub(crate) fn button(&mut self, ui: &mut Ui, text: &str) -> bool {
        let response = ui.button(text);
        self.note(text, &response);
        response.clicked()
    }

    pub(crate) fn toolbar(&mut self, ui: &mut Ui) {
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            self.file_buttons(ui);
            ui.separator();
            self.history_buttons(ui);
            ui.separator();
            if self.button(ui, strings::FIT) {
                self.viewport.fit = true;
            }
            // A sketch is seen straight on.
            if self.editor.is_none() {
                ui.menu_button(strings::VIEW, |ui| {
                    for view in StandardView::ALL {
                        if ui.button(view.name()).clicked() {
                            self.viewport.camera.set_view(view);
                            ui.close();
                        }
                    }
                });
                ui.checkbox(&mut self.viewport.camera.perspective, strings::PERSPECTIVE);
            }
            ui.separator();
            self.name_field(ui);
            self.help_buttons(ui);
        });
        ui.add_space(4.0);
    }

    pub(crate) fn history_buttons(&mut self, ui: &mut Ui) {
        // Not in a part of its own that is enabled as a whole: such a part does not wrap to the next row.
        let undo = ui.add_enabled(self.can_undo(), egui::Button::new(strings::UNDO));
        self.note(strings::UNDO, &undo);
        if undo.clicked() {
            self.undo();
        }
        let redo = ui.add_enabled(self.can_redo(), egui::Button::new(strings::REDO));
        self.note(strings::REDO, &redo);
        if redo.clicked() {
            self.redo();
        }
    }

    /// The name of the document, and a mark when it is not saved.
    pub(crate) fn name_field(&mut self, ui: &mut Ui) {
        ui.label(strings::NAME);
        if self.names_hidden {
            ui.allocate_space(egui::vec2(160.0, ui.spacing().interact_size.y));
        } else {
            self.field(ui, &Target::Name, 160.0);
        }
        if self.unsaved {
            ui.label("*").on_hover_text(strings::UNSAVED);
        }
    }

    /// Returns whether one was clicked.
    pub(crate) fn help_buttons(&mut self, ui: &mut Ui) -> bool {
        let help = self.button(ui, strings::HELP);
        if help {
            self.dialog = Some(Dialog::Help);
        }
        let feedback = self.button(ui, strings::FEEDBACK);
        if feedback && !self.platform.open_feedback() {
            let (title, lines) = (strings::NO_FEEDBACK.into(), vec![strings::RELOAD.into()]);
            self.dialog = Some(Dialog::Notice { title, lines });
        }
        help || feedback
    }

    /// Returns whether one was clicked.
    pub(crate) fn file_buttons(&mut self, ui: &mut Ui) -> bool {
        let new = self.button(ui, strings::NEW);
        if new {
            self.request_open(Document::default());
        }
        let open = self.button(ui, strings::OPEN);
        if open {
            self.platform.choose_file();
        }
        let save = self.button(ui, strings::SAVE);
        if save {
            self.save();
        }
        let export = self.button(ui, strings::EXPORT_STL);
        if export {
            self.export_stl();
        }
        new || open || save || export
    }

    pub(crate) fn status(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            let Some(solid) = self.result.solid.clone() else {
                ui.colored_label(theme::error(ui.visuals()), strings::NO_RESULT);
                return;
            };
            ui.label(RichText::new(format!("Volume {} mm³", show_number(solid.volume))).strong());
            ui.separator();
            let [x, y, z] = solid.bounds.size().map(show_number);
            ui.label(format!("Size {x} × {y} × {z} mm"));
            ui.separator();
            ui.label(format!("{} triangles", solid.mesh.triangles.len()));
            ui.separator();
            ui.label(format!("rebuilt in {:.1} ms", self.millis));
            ui.separator();
            ui.label(format!("file version {}", self.doc.version()));
        });
    }

    /// Why there is no solid, over the empty view.
    pub(crate) fn problems(&mut self, ui: &mut Ui, view: Rect) {
        if self.result.problems.is_empty() {
            return;
        }
        ui.scope_builder(UiBuilder::new().max_rect(view.shrink(12.0)), |ui| {
            Frame::popup(ui.style()).show(ui, |ui| {
                for p in &self.result.problems {
                    ui.colored_label(theme::error(ui.visuals()), self.words(&p.message));
                }
            });
        });
    }

    pub(crate) fn feature_list(&mut self, ui: &mut Ui) {
        if self.small {
            for p in &self.result.problems {
                ui.colored_label(theme::error(ui.visuals()), self.words(&p.message));
            }
        }
        ui.add_space(4.0);
        ui.heading(strings::FEATURES);
        let failed = |id: &str| self.result.problems.iter().any(|p| p.feature.as_deref() == Some(id));
        let mut rows: Vec<(usize, String, String, bool)> = self
            .doc
            .features()
            .iter()
            .enumerate()
            .filter(|(i, _)| !self.in_pocket(*i))
            .map(|(i, f)| {
                let tool = self.doc.pocket(i).map(|pad| self.doc.features()[pad].id.as_str());
                let mut text = format!("{}  {}", self.name(&f.id), self.kind(i));
                if matches!(f.shape, Shape::Rim(_)) {
                    text.insert_str(0, "  · ");
                }
                let state = if failed(&f.id) || tool.is_some_and(failed) {
                    strings::FAILED
                } else if self.result.blocked.contains(&f.id) {
                    strings::BLOCKED
                } else {
                    ""
                };
                let root = if self.doc.root() == f.id { strings::RESULT } else { "" };
                for mark in [root, state].into_iter().filter(|m| !m.is_empty()) {
                    text += &format!("  [{mark}]");
                }
                (i, f.id.clone(), text, !state.is_empty())
            })
            .collect();
        // The rounds and bevels of a pocket stand under it, though they come before it in the file.
        rows.sort_by_key(|(i, ..)| match self.pocket_of(*i) {
            Some(pocket) if pocket != *i => (pocket, *i + 1),
            _ => (*i, 0),
        });
        for (index, id, text, bad) in rows {
            let mut text = RichText::new(text);
            if bad {
                text = text.color(theme::error(ui.visuals()));
            }
            let response = ui.selectable_label(index == self.selected, text);
            self.note(format!("feature:{id}"), &response);
            if response.clicked() {
                self.select(index);
            }
        }
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            let menu = ui.menu_button(strings::ADD, |ui| {
                for kind in FeatureType::BASIC {
                    let response = ui.button(strings::feature_type(kind));
                    self.note(format!("add:{}", kind.as_str()), &response);
                    if response.clicked() {
                        self.use_drafts();
                        if self.apply(self.doc.with_new(kind)) {
                            self.select(self.doc.features().len() - 1);
                        }
                        ui.close();
                    }
                }
            });
            self.note(strings::ADD, &menu.response);
            let menu = ui.menu_button(strings::NEW_SKETCH, |ui| {
                for plane in Plane::ALL {
                    let response = ui.button(strings::plane(plane));
                    self.note(format!("sketch:{}", plane.as_str()), &response);
                    if response.clicked() {
                        self.new_sketch(plane);
                        ui.close();
                    }
                }
            });
            self.note(strings::NEW_SKETCH, &menu.response);
            let can = self.doc.can_remove(self.selected);
            let delete = ui.add_enabled(can, egui::Button::new(strings::DELETE));
            self.note(strings::DELETE, &delete);
            if delete.on_disabled_hover_text(strings::NOT_DELETED).clicked() {
                self.delete_selected();
            }
        });
    }

    /// The field for `target`, showing its value from the document.
    pub(crate) fn field(&mut self, ui: &mut Ui, target: &Target, width: f32) {
        let number = |feature: usize, path: &[&str]| self.number(feature, path);
        let (name, current) = match target {
            Target::Name => ("name".into(), self.doc.name().to_owned()),
            Target::Number { feature, path } => {
                (path.join("."), number(*feature, path).map_or_else(String::new, field::number_text))
            }
            Target::Sketch { feature, id, field } => {
                let value = self.sketch_number(*feature, id, field);
                (format!("{id}.{field}"), value.map_or_else(String::new, field::number_text))
            }
            Target::Points { feature } => match &self.doc.features()[*feature].shape {
                Shape::Extrude { points, .. } => ("points".into(), field::points_text(points)),
                _ => return,
            },
        };
        let (action, response) = field::show(ui, &mut self.drafts, target, &current, width);
        self.note(format!("field:{name}"), &response);
        self.editing |= response.has_focus() && target.is_number();
        match action {
            Action::None => {}
            Action::Commit => self.use_draft(target),
            Action::Step(by) => {
                let from = match self.drafts.get(target) {
                    Some(draft) => field::parse_number(&draft.text),
                    None => field::parse_number(&current),
                };
                if let Some(from) = from {
                    // Hides rounding noise such as 0.30000000000000004.
                    let text = field::number_text(((from + by) * 1e9).round() / 1e9);
                    self.drafts.insert(target.clone(), field::Draft { text, problem: None });
                    self.use_draft(target);
                }
            }
        }
    }

    fn number(&self, feature: usize, path: &[&str]) -> Option<f64> {
        let axis = |v: &[f64; 3]| v.get(path.get(1)?.parse::<usize>().ok()?).copied();
        match (&self.doc.features()[feature].shape, path[0]) {
            (Shape::Box { size }, "x") => Some(size[0]),
            (Shape::Box { size }, "y") => Some(size[1]),
            (Shape::Box { size }, "z") => Some(size[2]),
            (Shape::Cylinder { r, .. } | Shape::Sphere { r, .. }, "r") => Some(*r),
            (Shape::Cylinder { h, .. } | Shape::Extrude { h, .. } | Shape::Pad { h, .. }, "h") => Some(*h),
            (Shape::Pad { h2, .. }, "h2") => Some(*h2),
            (Shape::Sketch(sketch), "offset") => Some(sketch.offset),
            (Shape::Cylinder { segments, .. } | Shape::Sphere { segments, .. }, "segments") => {
                Some(f64::from(*segments))
            }
            (Shape::Transform { translate, .. }, "translate") => axis(translate),
            (Shape::Transform { rotate, .. }, "rotate") => axis(rotate),
            (Shape::Rim(Rim { cut: Cut::Round { r, .. }, .. }), "r") => Some(*r),
            (Shape::Rim(Rim { cut: Cut::Round { segments, .. }, .. }), "segments") => {
                Some(f64::from(*segments))
            }
            (Shape::Rim(Rim { cut: Cut::Bevel { d, .. }, .. }), "d") => Some(*d),
            (Shape::Rim(Rim { cut: Cut::Bevel { d2, .. }, .. }), "d2") => Some(*d2),
            _ => None,
        }
    }

    fn number_row(&mut self, ui: &mut Ui, label: &str, path: &'static [&'static str], unit: &str) {
        self.target_row(ui, label, &Target::Number { feature: self.selected, path }, unit);
    }

    pub(crate) fn target_row(&mut self, ui: &mut Ui, label: &str, target: &Target, unit: &str) {
        ui.horizontal(|ui| {
            row_label(ui, label);
            self.field(ui, target, NUMBER_WIDTH);
            ui.label(unit);
        });
        field::show_problem(ui, &self.drafts, target, self.names_hidden);
    }

    /// Is this step shown as part of the pocket after it?
    fn in_pocket(&self, index: usize) -> bool {
        self.pocket_of(index).and_then(|pocket| self.doc.pocket(pocket)) == Some(index)
    }

    /// The pocket that a pad, or a round or bevel on it, belongs to.
    fn pocket_of(&self, index: usize) -> Option<usize> {
        let features = self.doc.features();
        let mut at = index;
        while let Shape::Pad { .. } | Shape::Rim(_) = features.get(at)?.shape {
            at += 1;
        }
        self.doc.pocket(at).filter(|pad| *pad <= index).map(|_| at)
    }

    /// The step that stands for this one in the list.
    pub(crate) fn shown_as(&self, index: usize) -> usize {
        if self.in_pocket(index) { self.pocket_of(index).unwrap_or(index) } else { index }
    }

    fn kind(&self, index: usize) -> &'static str {
        if self.doc.pocket(index).is_some() {
            return strings::POCKET;
        }
        strings::feature_type(self.doc.features()[index].shape.feature_type())
    }

    /// The two heights of a pad, named by where they go.
    fn pad_rows(&mut self, ui: &mut Ui, pad: usize) {
        let Shape::Pad { sketch, .. } = &self.doc.features()[pad].shape else { return };
        let Some(sketch) = self.doc.position(sketch).and_then(|i| self.doc.sketch(i)) else { return };
        let [up, down] = strings::directions(sketch.plane);
        self.target_row(ui, up, &Target::Number { feature: pad, path: &["h"] }, "mm");
        self.target_row(ui, down, &Target::Number { feature: pad, path: &["h2"] }, "mm");
    }

    pub(crate) fn properties(&mut self, ui: &mut Ui) {
        let selected = self.selected;
        let feature = self.doc.features()[selected].clone();
        ui.add_space(4.0);
        ui.heading(format!("{}  {}", self.name(&feature.id), self.kind(self.selected)));
        self.step_problems(ui, &feature.id);
        ui.add_space(4.0);
        match &feature.shape {
            Shape::Box { .. } => {
                self.number_row(ui, "Size X", &["x"], "mm");
                self.number_row(ui, "Size Y", &["y"], "mm");
                self.number_row(ui, "Size Z", &["z"], "mm");
            }
            Shape::Cylinder { .. } => {
                self.number_row(ui, "Radius", &["r"], "mm");
                self.number_row(ui, "Height", &["h"], "mm");
                self.number_row(ui, "Segments", &["segments"], "");
            }
            Shape::Sphere { .. } => {
                self.number_row(ui, "Radius", &["r"], "mm");
                self.number_row(ui, "Segments", &["segments"], "");
            }
            Shape::Extrude { .. } => {
                self.number_row(ui, "Height", &["h"], "mm");
                ui.label(strings::POINTS);
                let target = Target::Points { feature: self.selected };
                self.field(ui, &target, f32::INFINITY);
                field::show_problem(ui, &self.drafts, &target, self.names_hidden);
            }
            Shape::Transform { input, .. } => {
                if let Some(id) = self.input_row(ui, strings::INPUT, input, &[]) {
                    self.apply(self.doc.with_field(self.selected, "input", id.into()));
                }
                ui.label(strings::MOVE);
                self.number_row(ui, "X", &["translate", "0"], "mm");
                self.number_row(ui, "Y", &["translate", "1"], "mm");
                self.number_row(ui, "Z", &["translate", "2"], "mm");
                ui.label(strings::TURN);
                self.number_row(ui, "X", &["rotate", "0"], "°");
                self.number_row(ui, "Y", &["rotate", "1"], "°");
                self.number_row(ui, "Z", &["rotate", "2"], "°");
            }
            Shape::Boolean { inputs, .. } if self.doc.pocket(self.selected).is_some() => {
                self.pocket(ui, inputs);
            }
            Shape::Boolean { op, inputs } => self.boolean(ui, *op, inputs),
            Shape::Sketch(sketch) => {
                self.finished_sketch(ui, sketch);
                return;
            }
            Shape::Pad { sketch, .. } => {
                if let Some(id) = self.input_row(ui, strings::SKETCH, sketch, &[]) {
                    self.apply(self.doc.with_field(self.selected, "sketch", id.into()));
                }
                self.pad_rows(ui, self.selected);
                self.edit_sketch_button(ui, sketch);
            }
            Shape::Rim(rim) => self.rim_rows(ui, rim),
        }
        if self.selected != selected {
            // A button has led to another step.
            return;
        }
        match &feature.shape {
            Shape::Rim(_) => {}
            shape if shape.is_prism() => self.edge_buttons(ui, self.selected),
            shape => match self.doc.pocket(self.selected) {
                Some(pad) => self.edge_buttons(ui, pad),
                None => {
                    ui.add_space(8.0);
                    ui.strong(strings::EDGES);
                    ui.weak(strings::no_edges(shape.feature_type()));
                }
            },
        }
        ui.add_space(8.0);
        if self.doc.root() == feature.id {
            ui.weak(strings::IS_ROOT);
        } else if self.button(ui, strings::SET_ROOT) {
            self.use_drafts();
            self.apply(self.doc.with_root(&feature.id));
        }
    }

    /// What is wrong with this step, or that another one keeps it from being built.
    fn step_problems(&mut self, ui: &mut Ui, id: &str) {
        let pad = self.doc.pocket(self.selected).map(|pad| self.doc.features()[pad].id.clone());
        let colour = theme::error(ui.visuals());
        let mut own = false;
        for p in &self.result.problems {
            if p.feature.as_deref().is_some_and(|f| f == id || Some(f) == pad.as_deref()) {
                ui.colored_label(colour, self.words(&p.message));
                own = true;
            }
        }
        if !own && self.result.blocked.iter().any(|b| b == id) {
            ui.colored_label(colour, strings::IS_BLOCKED);
        }
    }

    /// The way back to the sketch a pad is made from.
    pub(crate) fn edit_sketch_button(&mut self, ui: &mut Ui, sketch: &str) {
        if self.button(ui, strings::EDIT_SKETCH)
            && let Some(index) = self.doc.position(sketch)
        {
            self.edit_sketch(index);
        }
    }

    fn pocket(&mut self, ui: &mut Ui, inputs: &[String]) {
        let Some(pad) = self.doc.pocket(self.selected) else { return };
        let Shape::Pad { sketch, .. } = self.doc.features()[pad].shape.clone() else { return };
        if let Some(id) = self.input_row(ui, strings::BASE, &inputs[0], &inputs[1..]) {
            self.apply(self.doc.with_field(self.selected, "inputs", json!([id, inputs[1]])));
        }
        self.pad_rows(ui, pad);
        if self.button(ui, strings::THROUGH) {
            self.cut_through(pad, &inputs[0]);
        }
        self.edit_sketch_button(ui, &sketch);
    }

    fn boolean(&mut self, ui: &mut Ui, op: BooleanOp, inputs: &[String]) {
        let mut changed: Option<Vec<String>> = None;
        for (i, input) in inputs.iter().enumerate() {
            let label = match (op, i) {
                (BooleanOp::Subtract, 0) => strings::BASE,
                (BooleanOp::Subtract, _) => strings::CUT,
                _ => strings::INPUT,
            };
            ui.push_id(i, |ui| {
                ui.horizontal(|ui| {
                    if let Some(id) = self.input_row(ui, label, input, inputs) {
                        changed.get_or_insert_with(|| inputs.to_vec())[i] = id;
                    }
                    let remove = ui.add_enabled(inputs.len() > 1, egui::Button::new("×").small());
                    if remove.on_hover_text(strings::REMOVE).clicked() {
                        changed.get_or_insert_with(|| inputs.to_vec()).remove(i);
                    }
                });
            });
        }
        let free = self.free_inputs(inputs);
        if !free.is_empty() {
            ui.menu_button(strings::ADD_INPUT, |ui| {
                for id in free {
                    if ui.button(self.name(&id)).clicked() {
                        changed.get_or_insert_with(|| inputs.to_vec()).push(id);
                        ui.close();
                    }
                }
            });
        }
        if let Some(inputs) = changed {
            self.apply(self.doc.with_field(self.selected, "inputs", json!(inputs)));
        }
    }

    /// Features the selected one may use and does not use yet: only earlier ones, sketches for a pad and solids for
    /// the others.
    fn free_inputs(&self, used: &[String]) -> Vec<String> {
        let solid = !matches!(self.doc.features()[self.selected].shape, Shape::Pad { .. });
        let earlier = self.doc.features()[..self.selected].iter().enumerate();
        let fits = |i: usize, f: &pc_doc::Feature| {
            f.shape.is_solid() == solid
                && self.pocket_of(i).is_none_or(|pocket| pocket == i)
                && !used.contains(&f.id)
        };
        earlier.filter(|(i, f)| fits(*i, f)).map(|(_, f)| f.id.clone()).collect()
    }

    /// Returns the new input when another one is picked.
    fn input_row(&mut self, ui: &mut Ui, label: &str, input: &str, used: &[String]) -> Option<String> {
        let mut picked = None;
        ui.horizontal(|ui| {
            row_label(ui, label);
            let combo = ComboBox::from_id_salt(label).selected_text(self.name(input)).width(NUMBER_WIDTH);
            combo.show_ui(ui, |ui| {
                for id in self.free_inputs(used) {
                    if ui.selectable_label(id == input, self.name(&id)).clicked() {
                        picked = Some(id);
                    }
                }
            });
        });
        picked
    }

    pub(crate) fn dialogs(&mut self, ui: &Ui) {
        let Some(dialog) = self.dialog.take() else {
            return;
        };
        let response = Modal::new(Id::unique("dialog")).show(ui.ctx(), |ui| {
            ui.set_max_width(440.0);
            match &dialog {
                Dialog::Notice { title, lines } => {
                    ui.heading(self.words(title));
                    for line in lines {
                        ui.colored_label(theme::error(ui.visuals()), self.words(line));
                    }
                }
                Dialog::Discard(_) => {
                    ui.heading(strings::DISCARD_TITLE);
                }
                Dialog::Help => {
                    Grid::new("help").num_columns(2).show(ui, |ui| {
                        for (what, how) in strings::HELP_ROWS {
                            ui.strong(what);
                            ui.label(how);
                            ui.end_row();
                        }
                    });
                    ui.separator();
                    ui.label(strings::ABOUT);
                    ui.hyperlink_to(strings::LICENCES, LICENCES_PAGE);
                }
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let discard = matches!(dialog, Dialog::Discard(_)) && self.button(ui, strings::DISCARD);
                let keep = if matches!(dialog, Dialog::Discard(_)) { strings::KEEP } else { strings::CLOSE };
                (discard, self.button(ui, keep))
            })
            .inner
        });
        let (discard, close) = response.inner;
        match dialog {
            Dialog::Discard(doc) if discard => self.open(*doc),
            _ if close || response.should_close() => {}
            dialog => self.dialog = Some(dialog),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_short() {
        for (x, text) in [
            (8000.0, "8000"),
            (0.0, "0"),
            (936.433_545_677, "936.434"),
            (0.1, "0.1"),
            (1e-5, "1.0000e-5"),
            (2.5e12, "2.5000e12"),
        ] {
            assert_eq!(show_number(x), text);
        }
    }
}
