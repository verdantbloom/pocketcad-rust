use std::collections::BTreeMap;
use std::sync::Arc;

use egui::{CentralPanel, Key, Modifiers, Panel, Rect, ScrollArea, Ui};
use pc_doc::{Diagnostic, Document};
use pc_eval::{Evaluation, Evaluator};
use pc_kernel::ManifoldKernel;
use serde_json::{Value, json};
use web_time::Instant;

use crate::display::DisplayMesh;
use crate::field::{self, Drafts, Target};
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

/// The whole app. The document is replaced, never changed in place, so it is always valid.
pub struct App<P> {
    pub(crate) platform: P,
    inbox: Inbox,
    pub(crate) doc: Document,
    pub(crate) unsaved: bool,
    /// Position of the feature shown in the properties.
    pub(crate) selected: usize,
    evaluator: Evaluator<ManifoldKernel>,
    pub(crate) result: Evaluation,
    /// How long the last evaluation took.
    pub(crate) millis: f64,
    pub(crate) drafts: Drafts,
    pub(crate) viewport: Viewport,
    pub(crate) dialog: Option<Dialog>,
    /// Leaves the document name out, for the picture in a feedback report.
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
            selected: 0,
            evaluator: Evaluator::new(ManifoldKernel),
            result: Evaluation::default(),
            millis: 0.0,
            drafts: Drafts::new(),
            viewport: Viewport::default(),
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

        Panel::top("tools").show(ui, |ui| self.toolbar(ui));
        Panel::bottom("status").show(ui, |ui| self.status(ui));
        if ui.available_width() < NARROW {
            let height = ui.available_height();
            Panel::bottom("sheet").exact_size(height * 0.45).show(ui, |ui| {
                ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    self.feature_list(ui);
                    ui.separator();
                    self.properties(ui);
                });
            });
        } else {
            Panel::left("features").resizable(true).default_size(240.0).show(ui, |ui| {
                ScrollArea::vertical().auto_shrink(false).show(ui, |ui| self.feature_list(ui));
            });
            Panel::right("properties").resizable(true).default_size(260.0).show(ui, |ui| {
                ScrollArea::vertical().auto_shrink(false).show(ui, |ui| self.properties(ui));
            });
        }
        CentralPanel::no_frame().show(ui, |ui| {
            let rect = self.viewport.show(ui);
            self.places.insert("viewport".into(), rect);
            self.problems(ui, rect);
        });
        self.dialogs(ui);
    }

    fn shortcuts(&mut self, ui: &Ui) {
        let pressed = |key| ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, key));
        if pressed(Key::S) {
            self.save();
        }
        if pressed(Key::O) {
            self.platform.choose_file();
        }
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
        self.doc = doc;
        self.unsaved = false;
        self.drafts.clear();
        self.viewport.fit = true;
        self.evaluate();
    }

    /// Takes the result of an edit. A refused edit changes nothing and is explained.
    pub(crate) fn apply(&mut self, edited: Result<Document, Vec<Diagnostic>>) {
        match edited {
            Ok(doc) => self.set(doc),
            Err(problems) => {
                let title = strings::REFUSED.into();
                self.dialog = Some(Dialog::Notice { title, lines: messages(problems) });
            }
        }
    }

    fn set(&mut self, doc: Document) {
        if doc == self.doc {
            return;
        }
        let same_shape = doc.features() == self.doc.features() && doc.root() == self.doc.root();
        self.doc = doc;
        self.unsaved = true;
        if same_shape {
            self.platform.keep_copy(&self.doc.to_text(), true);
        } else {
            self.evaluate();
        }
    }

    fn evaluate(&mut self) {
        self.platform.keep_copy(&self.doc.to_text(), self.unsaved);
        let start = Instant::now();
        self.result = self.evaluator.evaluate(&self.doc);
        self.millis = start.elapsed().as_secs_f64() * 1e3;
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
    }

    pub(crate) fn delete_last(&mut self) {
        self.apply(self.doc.without_last());
        let count = self.doc.features().len();
        self.drafts.retain(|target, _| match target {
            Target::Name => true,
            Target::Number { feature, .. } | Target::Points { feature } => *feature < count,
        });
        self.selected = self.selected.min(count - 1);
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
        })
        .to_string()
    }
}

fn messages(problems: Vec<Diagnostic>) -> Vec<String> {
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
