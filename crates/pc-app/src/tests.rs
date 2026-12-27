//! Drives the interface natively: real frames and real input events, but no graphics card.

use std::cell::RefCell;
use std::rc::Rc;

use egui::{Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, vec2};

use crate::app::Dialog;
use crate::{App, Inbox, IncomingFile, Platform};

#[derive(Default)]
struct Log {
    downloads: Vec<(String, Vec<u8>)>,
    copy: String,
    /// How often the feedback form was opened.
    feedback: usize,
    no_feedback: bool,
}

struct FakePlatform(Rc<RefCell<Log>>);

impl Platform for FakePlatform {
    fn choose_file(&self) {}
    fn download(&self, file_name: &str, _mime: &str, content: &[u8]) {
        self.0.borrow_mut().downloads.push((file_name.into(), content.into()));
    }
    fn open_feedback(&self) -> bool {
        let mut log = self.0.borrow_mut();
        log.feedback += 1;
        !log.no_feedback
    }
    fn keep_copy(&self, text: &str, _unsaved: bool) {
        self.0.borrow_mut().copy = text.into();
    }
}

struct Robot {
    ctx: egui::Context,
    app: App<FakePlatform>,
    inbox: Inbox,
    log: Rc<RefCell<Log>>,
    size: egui::Vec2,
    time: f64,
    /// Everything drawn in the last frame, as text.
    shown: String,
}

impl Robot {
    fn new() -> Self {
        Self::with_size(1280.0, 800.0)
    }

    fn with_size(width: f32, height: f32) -> Self {
        let ctx = egui::Context::default();
        let (inbox, log) = (Inbox::default(), Rc::default());
        let app = App::new(&ctx, FakePlatform(Rc::clone(&log)), inbox.clone());
        let mut robot =
            Self { ctx, app, inbox, log, size: vec2(width, height), time: 0.0, shown: String::new() };
        robot.frame(vec![]);
        robot.frame(vec![]);
        robot
    }

    fn frame(&mut self, events: Vec<Event>) {
        self.time += 0.1;
        let modifiers = events
            .iter()
            .find_map(|e| if let Event::Key { modifiers, .. } = e { Some(*modifiers) } else { None })
            .unwrap_or_default();
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            time: Some(self.time),
            events: [vec![Event::ModifiersChanged(modifiers)], events].concat(),
            ..Default::default()
        };
        let app = &mut self.app;
        let mut output = self.ctx.run_ui(input, |ui| app.ui(ui));
        // Nothing is painted here; egui insists on being told.
        output.textures_delta.clear();
        self.shown = format!("{:?}", output.shapes);
    }

    fn at(&self, name: &str) -> Pos2 {
        let known = || self.app.places.keys().cloned().collect::<Vec<_>>().join(", ");
        self.app.places.get(name).unwrap_or_else(|| panic!("no {name} in {}", known())).center()
    }

    fn press(&mut self, pos: Pos2, pressed: bool) {
        let button = PointerButton::Primary;
        self.frame(vec![Event::PointerButton { pos, button, pressed, modifiers: Modifiers::NONE }]);
    }

    fn click(&mut self, name: &str) {
        let pos = self.at(name);
        self.frame(vec![Event::PointerMoved(pos)]);
        self.press(pos, true);
        self.press(pos, false);
        // Long enough apart that two clicks are not a double click.
        self.time += 1.0;
        self.frame(vec![]);
    }

    fn key(&mut self, key: Key, modifiers: Modifiers) {
        for pressed in [true, false] {
            self.frame(vec![Event::Key { key, physical_key: None, pressed, repeat: false, modifiers }]);
        }
        self.frame(vec![]);
    }

    /// Clicks a field, which selects its text, and types over it.
    fn type_into(&mut self, name: &str, text: &str) {
        self.click(name);
        self.frame(vec![Event::Text(text.into())]);
    }

    fn enter(&mut self, name: &str, text: &str) {
        self.type_into(name, text);
        self.key(Key::Enter, Modifiers::NONE);
    }

    fn open(&mut self, text: &str) {
        let content = Ok(text.as_bytes().to_vec());
        self.inbox.borrow_mut().push(IncomingFile { name: "f.pcad".into(), content });
        self.frame(vec![]);
        self.frame(vec![]);
    }

    fn add(&mut self, kind: &str) {
        self.click("Add step");
        self.click(&format!("add:{kind}"));
    }

    fn volume(&self) -> f64 {
        self.app.result.solid.as_ref().expect("a solid").volume
    }

    fn field_problem(&self) -> String {
        self.app.drafts.values().filter_map(|d| d.problem.clone()).collect()
    }
}

fn prism_32(r: f64, h: f64) -> f64 {
    16.0 * r * r * 11.25_f64.to_radians().sin() * h
}

#[test]
fn a_box_with_a_hole_from_nothing_to_stl() {
    let mut r = Robot::new();
    assert!((r.volume() - 8000.0).abs() < 1e-9);
    r.add("cylinder");
    r.click("feature:box1");
    r.enter("field:x", "30");
    r.add("subtract");
    assert!((r.volume() - (12000.0 - prism_32(5.0, 20.0))).abs() < 1e-6);
    assert!(r.app.unsaved);

    r.click("feature:cylinder1");
    r.enter("field:r", "4");
    assert!((r.volume() - (12000.0 - prism_32(4.0, 20.0))).abs() < 1e-6);

    r.click("Export STL");
    r.key(Key::S, Modifiers::COMMAND);
    assert!(!r.app.unsaved);
    let log = r.log.borrow();
    let names: Vec<&str> = log.downloads.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["Untitled.stl", "Untitled.pcad"]);
    let triangles = r.app.result.solid.as_ref().expect("a solid").mesh.triangles.len();
    assert_eq!(log.downloads[0].1.len(), 84 + 50 * triangles);
    let saved = String::from_utf8(log.downloads[1].1.clone()).expect("text");
    assert_eq!(pc_doc::Document::parse(&saved).expect("valid"), r.app.doc);
}

#[test]
fn bad_numbers_are_explained_and_change_nothing() {
    let mut r = Robot::new();
    for (text, reason) in
        [("0", "must be greater than 0"), ("abc", "\"abc\" is not a number"), ("1e999", "is not a number")]
    {
        r.enter("field:x", text);
        assert!(r.field_problem().contains(reason), "{text}: {}", r.field_problem());
        assert!((r.volume() - 8000.0).abs() < 1e-9);
    }
    assert!(!r.app.unsaved);
    r.enter("field:x", "10");
    assert_eq!(r.field_problem(), "");
    assert!((r.volume() - 4000.0).abs() < 1e-9);
    // Escape gives the old number back.
    r.type_into("field:x", "99");
    r.key(Key::Escape, Modifiers::NONE);
    assert!(r.app.drafts.is_empty());
    assert!((r.volume() - 4000.0).abs() < 1e-9);
}

#[test]
fn typed_text_is_used_by_whatever_comes_next() {
    let mut r = Robot::new();
    r.add("sphere");
    r.click("feature:box1");
    r.type_into("field:x", "10");
    r.click("feature:sphere1");
    let text = r.app.doc.to_text();
    assert!(text.contains("\"x\": 10"), "{text}");

    r.type_into("field:r", "3");
    r.click("Save");
    assert!(r.log.borrow().downloads[0].1.windows(6).any(|w| w == b"\"r\": 3"));
}

#[test]
fn arrow_keys_step_numbers() {
    let mut r = Robot::new();
    r.click("field:z");
    r.key(Key::ArrowUp, Modifiers::NONE);
    assert!((r.volume() - 8400.0).abs() < 1e-9);
    r.key(Key::ArrowDown, Modifiers::SHIFT);
    assert!((r.volume() - 4400.0).abs() < 1e-9);
}

#[test]
fn refused_files_leave_the_document_open() {
    let mut r = Robot::new();
    r.enter("field:x", "10");
    let before = r.app.doc.clone();
    r.open(r#"{"format":"pocketcad","version":1,"root":"a","features":[{"id":"a","type":"box","x":-1,"y":1,"z":1}]}"#);
    let Some(Dialog::Notice { title, lines }) = &r.app.dialog else { panic!("a notice") };
    assert!(title.contains("f.pcad"));
    assert_eq!(lines.join(""), "Feature \"a\": \"x\" must be greater than 0, not -1.");
    r.click("Close");
    assert!(r.app.dialog.is_none());
    assert_eq!(r.app.doc, before);
}

#[test]
fn opening_asks_before_losing_changes() {
    let mut r = Robot::new();
    r.enter("field:x", "10");
    r.click("New");
    r.click("Keep editing");
    assert!((r.volume() - 4000.0).abs() < 1e-9);
    r.click("New");
    r.click("Discard");
    assert!((r.volume() - 8000.0).abs() < 1e-9);
    assert!(!r.app.unsaved);
    assert_eq!(r.log.borrow().copy, r.app.doc.to_text());
}

#[test]
fn every_kind_of_step_can_be_added_and_shown() {
    for (width, height) in [(1280.0, 800.0), (390.0, 1400.0)] {
        for kind in pc_doc::FeatureType::BASIC {
            let mut r = Robot::with_size(width, height);
            r.add("cylinder");
            r.add(kind.as_str());
            assert!(r.volume() > 0.0, "{kind:?}");
            assert_eq!(r.app.selected, 2);
            r.click("Delete last");
            assert_eq!(r.app.doc.features().len(), 2);
        }
    }
}

#[test]
fn the_mouse_turns_moves_zooms_and_fits() {
    let mut r = Robot::new();
    let fitted = r.app.viewport.camera.clone();
    let middle = r.at("viewport");
    let drag = |r: &mut Robot, button, by: egui::Vec2| {
        for (pressed, pos) in [(true, middle), (false, middle + by)] {
            r.frame(vec![Event::PointerMoved(pos)]);
            r.frame(vec![Event::PointerButton { pos, button, pressed, modifiers: Modifiers::NONE }]);
        }
    };
    drag(&mut r, PointerButton::Primary, vec2(50.0, 20.0));
    let turned = r.app.viewport.camera.clone();
    assert!((turned.yaw - (fitted.yaw - 20.0)).abs() < 1e-6, "{turned:?}");
    assert!((turned.pitch - (fitted.pitch + 8.0)).abs() < 1e-6);
    assert!((0..3).all(|k| (turned.target[k] - fitted.target[k]).abs() < 1e-9));

    drag(&mut r, PointerButton::Secondary, vec2(50.0, 0.0));
    let moved = r.app.viewport.camera.clone();
    assert_eq!((moved.yaw, moved.height), (turned.yaw, turned.height));
    assert_ne!(moved.target, turned.target);

    r.frame(vec![Event::PointerMoved(middle)]);
    r.frame(vec![Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0.0, 100.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: Modifiers::NONE,
    }]);
    for _ in 0..10 {
        r.frame(vec![]);
    }
    assert!(r.app.viewport.camera.height < moved.height);

    r.key(Key::Num0, Modifiers::NONE);
    r.key(Key::F, Modifiers::NONE);
    assert_eq!(r.app.viewport.camera, fitted);
}

#[test]
fn an_empty_result_is_explained() {
    let mut r = Robot::new();
    r.add("transform");
    r.enter("field:translate.0", "100");
    r.add("intersect");
    // Intersect starts from the only loose end, the moved box, and is that box.
    assert!((r.volume() - 8000.0).abs() < 1e-9);
    let far = r.app.doc.with_field(2, "inputs", serde_json::json!(["box1", "transform1"]));
    r.app.apply(far);
    r.frame(vec![]);
    assert!(r.app.result.solid.is_none());
    assert!(r.app.result.problems[0].message.contains("the result is empty"));
    r.click("Export STL");
    assert!(matches!(r.app.dialog, Some(Dialog::Notice { .. })));
    assert!(r.log.borrow().downloads.is_empty());
}

#[test]
fn feedback_opens_the_form_and_can_hide_the_name() {
    let mut r = Robot::new();
    let text = r#"{ "format": "pocketcad", "version": 1, "name": "Secret plans", "root": "b",
        "features": [{ "id": "b", "type": "box", "x": 1, "y": 2, "z": 3 }] }"#;
    r.open(text);
    assert!(r.shown.contains("Secret plans"));
    r.app.names_hidden = true;
    r.frame(vec![]);
    assert!(!r.shown.contains("Secret plans"));
    r.app.names_hidden = false;
    r.frame(vec![]);
    assert!(r.shown.contains("Secret plans"));
    assert!(!r.app.feedback_state().contains("Secret"), "{}", r.app.feedback_state());

    r.click("Feedback");
    assert_eq!(r.log.borrow().feedback, 1);
    assert!(r.app.dialog.is_none());
    r.log.borrow_mut().no_feedback = true;
    r.click("Feedback");
    assert!(matches!(&r.app.dialog, Some(Dialog::Notice { title, .. }) if title.contains("did not load")));
}

#[test]
fn reported_errors_have_no_names_and_no_pieces_of_the_file() {
    for (message, reported) in [
        ("The result is empty.", "The result is empty."),
        ("Feature \"secret\": the result is empty.", "Feature \"…\": the result is empty."),
        ("\"a \"secret\" name\": not shown", "\"…\": not shown"),
        ("\"x\" must be a list, not \"secret words that are cut...", "\"…\""),
        ("\"x\" must be a list, not \"secret words that are cut…", "\"…\""),
    ] {
        assert_eq!(crate::app::without_quotes(message), reported);
    }
}
