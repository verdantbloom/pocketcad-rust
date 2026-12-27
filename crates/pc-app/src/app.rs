use std::collections::BTreeMap;
use std::sync::Arc;

use egui::scroll_area::{DragScroll, ScrollSource};
use egui::{CentralPanel, Key, Modifiers, Panel, Rect, ScrollArea, Ui};
use pc_doc::{Diagnostic, Document, Refused, Shape};
use pc_eval::{Evaluation, Evaluator};
use pc_kernel::ManifoldKernel;
use serde_json::{Value, json};
use web_time::Instant;

use crate::display::DisplayMesh;
use crate::field::{self, Drafts, Target};
use crate::rim_panel::Spots;
use crate::sketch_phone::{Details, LOW};
use crate::sketcher::Editor;
use crate::viewport::Viewport;
use crate::{Inbox, IncomingFile, Platform, strings, theme};

/// Below this width the panels go under the view instead of beside it.
const NARROW: f32 = 760.0;

pub(crate) enum Dialog {
    Notice {
        title: String,
        lines: Vec<String>,
    },
    /// Asks before this document replaces one with unsaved changes.
    Discard(Box<Document>),
    Help,
}

/// A document to go back to, and the step that was selected in it.
struct Moment {
    doc: Document,
    selected: usize,
}

/// Older changes than this many are forgotten.
const HISTORY: usize = 300;

/// The whole app. The document is replaced, never changed in place, so it is always valid.
pub struct App<P> {
    pub(crate) platform: P,
    inbox: Inbox,
    pub(crate) doc: Document,
    /// Whether it differs from what was opened or saved last.
    pub(crate) unsaved: bool,
    saved: Document,
    undo: Vec<Moment>,
    redo: Vec<Moment>,
    /// Position of the feature shown in the properties.
    pub(crate) selected: usize,
    evaluator: Evaluator<ManifoldKernel>,
    pub(crate) result: Evaluation,
    /// Looks at solids other than the result, without making the result slower.
    pub(crate) probe: Evaluator<ManifoldKernel>,
    pub(crate) spots: Option<Spots>,
    /// Whether the window is as small as on a phone.
    pub(crate) small: bool,
    /// How long the last evaluation took.
    pub(crate) millis: f64,
    pub(crate) drafts: Drafts,
    pub(crate) viewport: Viewport,
    /// Present while a sketch is edited.
    pub(crate) editor: Option<Editor>,
    /// Keeps new lines that are drawn level or upright so.
    pub(crate) auto_level: bool,
    pub(crate) details: Details,
    /// Whether a number has had the focus in this frame.
    pub(crate) editing: bool,
    pub(crate) dialog: Option<Dialog>,
    /// Leaves all names out, of the document and of everything in it, for the picture in a feedback report.
    pub names_hidden: bool,
    /// Where things were drawn in the last frame, for tests.
    pub(crate) places: BTreeMap<String, Rect>,
}

impl<P: Platform> App<P> {
    pub fn new(ctx: &egui::Context, platform: P, inbox: Inbox) -> Self {
        theme::install(ctx);
        let mut app = Self {
            platform,
            inbox,
            doc: Document::default(),
            unsaved: false,
            saved: Document::default(),
            undo: Vec::new(),
            redo: Vec::new(),
            selected: 0,
            evaluator: Evaluator::new(ManifoldKernel),
            result: Evaluation::default(),
            probe: Evaluator::new(ManifoldKernel),
            spots: None,
            small: false,
            millis: 0.0,
            drafts: Drafts::new(),
            viewport: Viewport::default(),
            editor: None,
            auto_level: true,
            details: Details::default(),
            editing: false,
            dialog: None,
            names_hidden: false,
            places: BTreeMap::new(),
        };
        app.open(Document::default());
        app
    }

    pub fn ui(&mut self, ui: &mut Ui) {
        self.places.clear();
        for file in self.inbox.take() {
            self.receive(file);
        }
        self.shortcuts(ui);

        let small = ui.available_width() < NARROW || ui.available_height() < LOW;
        self.small = small;
        let phone = small && self.editor.is_some();
        theme::set_touch(ui, phone);
        if phone {
            self.phone_panels(ui);
        } else {
            self.panels(ui);
        }
        CentralPanel::no_frame().show(ui, |ui| {
            let response = self.viewport.show(ui);
            let rect = response.rect;
            self.places.insert("viewport".into(), rect);
            if self.editor.is_some() {
                self.canvas(ui, &response);
            } else {
                self.pick_edges(ui, &response);
                // On a small screen they are in the panel.
                if !self.small {
                    self.problems(ui, rect);
                }
            }
        });
        self.dialogs(ui);
    }

    fn panels(&mut self, ui: &mut Ui) {
        self.editing = false;
        Panel::top("tools").show(ui, |ui| self.toolbar(ui));
        if self.editor.is_some() {
            Panel::top("sketch tools").show(ui, |ui| self.sketch_tools(ui));
        }
        Panel::bottom("status").show(ui, |ui| self.status(ui));
        if ui.available_width() < NARROW {
            let height = ui.available_height();
            Panel::bottom("sheet").exact_size(height * 0.45).show(ui, |ui| {
                // A finger at the edge moves the panel too, not the bar, which would go the other way.
                let source =
                    ScrollSource { scroll_bar: false, drag: DragScroll::Always, ..Default::default() };
                ScrollArea::vertical().scroll_source(source).auto_shrink(false).show(ui, |ui| {
                    theme::touch_here(ui);
                    self.left_side(ui);
                    ui.separator();
                    self.right_side(ui);
                });
            });
        } else {
            Panel::left("features").resizable(true).default_size(240.0).show(ui, |ui| {
                ScrollArea::vertical().auto_shrink(false).show(ui, |ui| self.left_side(ui));
            });
            Panel::right("properties").resizable(true).default_size(260.0).show(ui, |ui| {
                ScrollArea::vertical().auto_shrink(false).show(ui, |ui| self.right_side(ui));
            });
        }
        if self.editor.is_some() {
            Panel::top("sketch hint").show(ui, |ui| self.sketch_hint(ui));
            self.sketch_message(ui);
        }
    }

    fn left_side(&mut self, ui: &mut Ui) {
        if self.editor.is_some() { self.constraint_buttons(ui) } else { self.feature_list(ui) }
    }

    fn right_side(&mut self, ui: &mut Ui) {
        if self.editor.is_some() { self.sketch_properties(ui) } else { self.properties(ui) }
    }

    fn shortcuts(&mut self, ui: &Ui) {
        let pressed = |key| ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, key));
        if pressed(Key::S) {
            self.save();
        }
        if pressed(Key::O) {
            self.platform.choose_file();
        }
        // While text is being typed these keys belong to its field.
        let typing = self.drafts.keys().any(|t| ui.memory(|m| m.has_focus(t.id())));
        if !typing && self.dialog.is_none() {
            let redo = Modifiers::COMMAND | Modifiers::SHIFT;
            if ui.input_mut(|i| i.consume_key(redo, Key::Z) || i.consume_key(Modifiers::COMMAND, Key::Y)) {
                self.redo();
            } else if ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Z)) {
                self.undo();
            }
        }
    }

    /// A name to show, or something in its place.
    pub(crate) fn name(&self, name: &str) -> String {
        if self.names_hidden { "…".into() } else { name.into() }
    }

    /// A message to show, which quotes the names in it.
    pub(crate) fn words(&self, message: &str) -> String {
        if self.names_hidden { without_quotes(message) } else { message.into() }
    }

    pub(crate) fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub(crate) fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub(crate) fn undo(&mut self) {
        if let Some(moment) = self.undo.pop() {
            let now = self.travel(moment);
            self.redo.push(now);
        }
    }

    pub(crate) fn redo(&mut self) {
        if let Some(moment) = self.redo.pop() {
            let now = self.travel(moment);
            self.undo.push(now);
        }
    }

    /// Goes to another moment and returns the present one.
    fn travel(&mut self, to: Moment) -> Moment {
        self.drafts.clear();
        let now = Moment { doc: std::mem::replace(&mut self.doc, to.doc), selected: self.selected };
        self.selected = to.selected.min(self.doc.features().len() - 1);
        self.changed(&now.doc);
        now
    }

    /// Takes a file that was picked or dropped. When it is refused, the open document stays.
    fn receive(&mut self, file: IncomingFile) {
        let parsed = file
            .content
            .and_then(|bytes| String::from_utf8(bytes).map_err(|_| "The file is not UTF-8 text.".into()))
            .map_err(|e| vec![e])
            .and_then(|text| Document::parse(&text).map_err(messages));
        match parsed {
            Ok(doc) => self.request_open(doc),
            Err(lines) => {
                self.dialog = Some(Dialog::Notice { title: strings::not_opened(&file.name), lines });
            }
        }
    }

    /// Opens a document, after asking when that would lose changes.
    pub(crate) fn request_open(&mut self, doc: Document) {
        self.use_drafts();
        if self.unsaved {
            self.dialog = Some(Dialog::Discard(Box::new(doc)));
        } else {
            self.open(doc);
        }
    }

    pub(crate) fn open(&mut self, doc: Document) {
        self.selected = doc.position(doc.root()).unwrap_or(0);
        self.saved = doc.clone();
        self.doc = doc;
        self.spots = None;
        self.unsaved = false;
        self.undo.clear();
        self.redo.clear();
        self.drafts.clear();
        self.editor = None;
        self.viewport.leave_plane();
        self.viewport.fit = true;
        self.evaluate();
    }

    /// Takes the result of an edit. A refused edit changes nothing and is explained.
    /// Returns whether it was taken.
    pub(crate) fn apply(&mut self, edited: Result<Document, Vec<Diagnostic>>) -> bool {
        match edited {
            Ok(doc) => {
                self.set(doc);
                true
            }
            Err(problems) => {
                let title = strings::REFUSED.into();
                self.dialog = Some(Dialog::Notice { title, lines: messages(problems) });
                false
            }
        }
    }

    pub(crate) fn set(&mut self, doc: Document) {
        if doc == self.doc {
            // No step to undo, but a drag or a message may have to end.
            self.refresh_editor();
            return;
        }
        let before = std::mem::replace(&mut self.doc, doc);
        self.changed(&before);
        self.redo.clear();
        self.undo.push(Moment { doc: before, selected: self.selected });
        if self.undo.len() > HISTORY {
            self.undo.remove(0);
        }
    }

    /// Follows a change of the document.
    fn changed(&mut self, before: &Document) {
        self.spots = None;
        self.unsaved = self.doc != self.saved;
        if self.doc.features() == before.features() && self.doc.root() == before.root() {
            self.platform.keep_copy(&self.doc.to_text(), self.unsaved);
        } else {
            self.evaluate();
        }
        self.refresh_editor();
        self.show_outline();
    }

    fn evaluate(&mut self) {
        self.platform.keep_copy(&self.doc.to_text(), self.unsaved);
        let start = Instant::now();
        self.result = self.evaluator.evaluate(&self.doc);
        self.millis = start.elapsed().as_secs_f64() * 1e3;
        self.show_outline();
        self.viewport.mesh = self.result.solid.as_ref().map(|s| Arc::new(DisplayMesh::new(s)));
    }

    /// Puts typed text into the document, or keeps it in its field with the reason why not.
    pub(crate) fn use_draft(&mut self, target: &Target) {
        let Some(draft) = self.drafts.get_mut(target) else {
            return;
        };
        let join = |problems| messages(problems).join("\n");
        let text = draft.text.trim();
        let edited = match target {
            Target::Name => self.doc.with_name(text).map_err(join),
            Target::Number { feature, path } => field::parse_number(text)
                .ok_or_else(|| strings::not_a_number(text))
                .and_then(|n| self.doc.with_number(*feature, path, n).map_err(join)),
            Target::Points { feature } => field::parse_points(text).and_then(|points| {
                let list: Vec<Value> = points.iter().map(|p| json!(p.map(pc_doc::number_to_json))).collect();
                self.doc.with_field(*feature, "points", list.into()).map_err(join)
            }),
            Target::Sketch { feature, id, field } => {
                field::parse_number(text).ok_or_else(|| strings::not_a_number(text)).and_then(|n| {
                    let set = self.doc.with_sketch(*feature, |s| s.set(id, field, pc_doc::number_to_json(n)));
                    let set = set.map_err(|refused| {
                        let sketch = self.doc.sketch(*feature).expect("a sketch");
                        if let (Some(editor), Refused::Conflicting(ids)) = (&mut self.editor, &refused) {
                            editor.blamed.clone_from(ids);
                        }
                        strings::refused(sketch, &refused)
                    })?;
                    // A corner cannot be larger than its lines.
                    let before = self.doc.sketch(*feature).expect("a sketch");
                    let after = set.sketch(*feature).expect("still a sketch");
                    let over = before.find_constraint(id).and_then(|k| after.overrun(before, k));
                    match over {
                        Some(line) => Err(strings::overrun(&before.entities[line].id)),
                        None => Ok(set),
                    }
                })
            }
        };
        match edited {
            Ok(doc) => {
                self.drafts.remove(target);
                self.set(doc);
            }
            Err(problem) => draft.problem = Some(problem),
        }
    }

    /// Uses every draft that has not been refused already. Called before anything that would miss them.
    pub(crate) fn use_drafts(&mut self) {
        let waiting: Vec<Target> =
            self.drafts.iter().filter(|(_, d)| d.problem.is_none()).map(|(t, _)| t.clone()).collect();
        for target in waiting {
            self.use_draft(&target);
        }
    }

    pub(crate) fn select(&mut self, feature: usize) {
        self.use_drafts();
        self.selected = feature;
        self.show_outline();
    }

    pub(crate) fn delete_selected(&mut self) {
        // The positions of the other steps change.
        self.drafts.retain(|target, _| *target == Target::Name);
        let under = match &self.doc.features()[self.selected].shape {
            Shape::Rim(_) => {
                self.doc.chain(self.selected).map(|(prism, _)| self.doc.features()[prism].id.clone())
            }
            _ => None,
        };
        if self.apply(self.doc.without(self.selected)) {
            let next = under.and_then(|id| self.doc.position(&id)).map(|i| self.shown_as(i));
            self.selected = next.or_else(|| self.doc.position(self.doc.root())).unwrap_or(0);
            self.show_outline();
        }
    }

    /// The solid a feature gives, whether or not it is the result.
    pub(crate) fn bounds_of(&mut self, id: &str) -> Option<pc_geom::Aabb> {
        let doc = self.doc.with_root(id).ok()?;
        Some(self.evaluator.evaluate(&doc).solid?.bounds)
    }

    fn file_name(&self, extension: &str) -> String {
        // Characters that some file systems refuse become underscores.
        let clean = |c: char| if c.is_control() || r#"\/:*?"<>|"#.contains(c) { '_' } else { c };
        let name: String = self.doc.name().trim().chars().map(clean).collect();
        format!("{}.{extension}", if name.is_empty() { strings::UNTITLED } else { &name })
    }

    pub(crate) fn save(&mut self) {
        self.use_drafts();
        let text = self.doc.to_text();
        self.platform.download(&self.file_name("pcad"), "application/json", text.as_bytes());
        self.saved = self.doc.clone();
        self.unsaved = false;
        self.platform.keep_copy(&text, false);
    }

    pub(crate) fn export_stl(&mut self) {
        self.use_drafts();
        let stl = match &self.result.solid {
            Some(solid) => pc_io::stl::write(&solid.mesh),
            None => Err(strings::NO_SOLID.into()),
        };
        match stl {
            Ok(bytes) => self.platform.download(&self.file_name("stl"), "model/stl", &bytes),
            Err(e) => {
                self.dialog = Some(Dialog::Notice { title: strings::NO_STL.into(), lines: vec![e] });
            }
        }
    }

    /// What a feedback report says about the app, as JSON. Reports are public: no names, and nothing out of the
    /// document but counts.
    pub fn feedback_state(&self) -> String {
        let solid = self.result.solid.as_ref();
        json!({
            "renderer": "egui, WebGL2",
            "features": self.doc.features().len(),
            "triangles": solid.map_or(0, |s| s.mesh.triangles.len()),
            "errors": messages(self.result.problems.clone()).iter().map(|m| without_quotes(m)).collect::<Vec<_>>(),
        })
        .to_string()
    }

    /// The state as JSON, for tests that drive the app from outside.
    pub fn snapshot(&self) -> String {
        let camera = &self.viewport.camera;
        let places: BTreeMap<&str, [f32; 4]> = self
            .places
            .iter()
            .map(|(name, r)| (name.as_str(), [r.min.x, r.min.y, r.width(), r.height()]))
            .collect();
        let solid = self.result.solid.as_ref();
        json!({
            "document": self.doc.to_text(),
            "unsaved": self.unsaved,
            "volume": solid.map(|s| s.volume),
            "triangles": solid.map(|s| s.mesh.triangles.len()),
            "milliseconds": self.millis,
            "problems": messages(self.result.problems.clone()),
            "field_problems": self.drafts.values().filter_map(|d| d.problem.as_ref()).collect::<Vec<_>>(),
            "dialog": match &self.dialog {
                None => Value::Null,
                Some(Dialog::Notice { title, lines }) => json!({ "title": title, "lines": lines }),
                Some(Dialog::Discard(_)) => json!({ "title": strings::DISCARD_TITLE }),
                Some(Dialog::Help) => json!({ "title": strings::HELP }),
            },
            "camera": {
                "target": camera.target, "yaw": camera.yaw, "pitch": camera.pitch, "height": camera.height,
            },
            "places": places,
            "undo": self.undo.len(),
            "redo": self.redo.len(),
            "details": self.places.contains_key("details"),
            "auto_level": self.auto_level,
            "selected": self.doc.features()[self.selected].id,
            "sketch": self.editor.as_ref().map(|e| e.snapshot(&self.viewport)),
        })
        .to_string()
    }
}

pub(crate) fn messages(problems: Vec<Diagnostic>) -> Vec<String> {
    problems.into_iter().map(|p| p.message).collect()
}

/// Messages quote names and pieces of the file, long ones cut short with dots. Leaves out everything from the first
/// quote to the last, since a name may have quotes in it.
pub(crate) fn without_quotes(message: &str) -> String {
    let end = ["\"", "...", "…"].iter().filter_map(|&mark| Some(message.rfind(mark)? + mark.len())).max();
    match (message.find('"'), end) {
        (Some(start), Some(end)) if start < end => format!("{}\"…\"{}", &message[..start], &message[end..]),
        _ => message.into(),
    }
}
