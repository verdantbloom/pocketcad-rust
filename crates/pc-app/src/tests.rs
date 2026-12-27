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
            r.click("Delete");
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

// ------------------------------------------------------------------------------------------- sketches

impl Robot {
    fn click_at(&mut self, pos: Pos2) {
        self.frame(vec![Event::PointerMoved(pos)]);
        self.press(pos, true);
        self.press(pos, false);
        self.time += 1.0;
        self.frame(vec![]);
    }

    /// Clicks a place in the open sketch, in millimetres.
    fn put(&mut self, x: f64, y: f64) {
        let pos = self.app.viewport.to_screen([x, y]);
        self.click_at(pos);
    }

    fn drag(&mut self, from: Pos2, to: Pos2) {
        self.frame(vec![Event::PointerMoved(from)]);
        self.press(from, true);
        for i in 1..=5 {
            self.frame(vec![Event::PointerMoved(from + (to - from) * (i as f32 / 5.0))]);
        }
        self.press(to, false);
        self.time += 1.0;
        self.frame(vec![]);
    }

    fn drag_mm(&mut self, from: [f64; 2], to: [f64; 2]) {
        let place = |p| self.app.viewport.to_screen(p);
        let (from, to) = (place(from), place(to));
        self.drag(from, to);
    }

    fn new_sketch(&mut self, plane: &str) {
        self.click("New sketch");
        self.click(&format!("sketch:{plane}"));
    }

    fn tool(&mut self, name: &str) {
        self.click(&format!("tool:{name}"));
    }

    fn constrain(&mut self, kind: &str, entities: &[&str]) {
        self.tool("Select");
        self.key(Key::Escape, Modifiers::NONE);
        for e in entities {
            self.click(&format!("entity:{e}"));
        }
        self.click(&format!("constrain:{kind}"));
    }

    /// Adds a size, which gets the focus, and types its value.
    fn size(&mut self, kind: &str, entities: &[&str], value: &str) {
        self.constrain(kind, entities);
        self.frame(vec![]);
        self.frame(vec![Event::Text(value.into())]);
        self.key(Key::Enter, Modifiers::NONE);
        assert_eq!(self.field_problem(), "");
    }

    fn editor(&self) -> &crate::sketcher::Editor {
        self.app.editor.as_ref().expect("an open sketch")
    }

    fn sketch(&self) -> &pc_sketch::Sketch {
        self.app.doc.sketch(self.editor().feature).expect("a sketch")
    }

    fn point(&self, id: &str) -> [f64; 2] {
        self.sketch().at(self.sketch().find(id).unwrap_or_else(|| panic!("no {id}")))
    }

    fn kinds(&self) -> Vec<&str> {
        let kinds = self.sketch().constraints.iter();
        kinds.map(|k| k.kind.map_or("unknown", |k| k.as_str())).collect()
    }

    /// A plate of 60 by 40 from the origin with a hole, fully constrained.
    fn plate(&mut self, plane: &str) {
        self.new_sketch(plane);
        self.tool("Rectangle");
        self.put(0.0, 0.0);
        self.put(30.0, 20.0);
        assert_eq!(self.editor().analysis.dof, 2);
        self.size("distance", &["l1"], "60");
        self.click("Fit");
        self.size("distance", &["l2"], "40");
        assert_eq!(self.editor().analysis.dof, 0);
        self.click("Fit");
        self.tool("Circle");
        self.put(20.0, 10.0);
        self.put(26.0, 10.0);
        assert_eq!(self.editor().analysis.dof, 3);
        self.size("diameter", &["c1"], "10");
        self.size("distance_x", &["origin", "p4"], "20");
        self.size("distance_y", &["origin", "p4"], "15");
        assert_eq!(self.editor().analysis.dof, 0);
        assert!(self.editor().open.is_none());
    }
}

fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-6 * b.abs().max(1.0), "{a} is not {b}");
}

#[test]
fn a_constrained_plate_is_padded_changed_and_pocketed() {
    for (width, height) in [(1280.0, 800.0), (390.0, 1700.0)] {
        let mut r = Robot::with_size(width, height);
        r.plate("XY");
        r.click("Finish sketch");
        assert!(r.app.editor.is_none());
        r.click("Pad");
        let plate = |w: f64| (w * 40.0 - prism_32(5.0, 1.0)) * 10.0;
        near(r.volume(), plate(60.0));

        // Another width, by way of the pad.
        r.click("Edit sketch");
        r.click("constraint:k6");
        r.enter("field:k6.value", "80");
        near(r.volume(), plate(80.0));
        near(r.point("p2")[0], 80.0);
        r.click("Finish sketch");
        r.enter("field:h", "20");
        near(r.volume(), 2.0 * plate(80.0));

        // A pocket from the top, as one step.
        r.new_sketch("XY");
        r.enter("field:offset", "20");
        r.tool("Rectangle");
        r.put(-10.0, -10.0);
        r.put(20.0, 5.0);
        r.click("Finish sketch");
        r.click("Pocket");
        near(r.volume(), 2.0 * plate(80.0) - 20.0 * 5.0 * 5.0);
        assert!(r.app.places.contains_key("feature:subtract1") && !r.app.places.contains_key("feature:pad2"));
        r.enter("field:h2", "8");
        near(r.volume(), 2.0 * plate(80.0) - 20.0 * 5.0 * 8.0);
        r.click("Cut through all");
        near(r.volume(), 2.0 * plate(80.0) - 20.0 * 5.0 * 20.0);

        // All the way back and forth.
        let done = r.app.doc.to_text();
        let mut steps = 0;
        while r.app.can_undo() {
            r.key(Key::Z, Modifiers::COMMAND);
            steps += 1;
            assert!(steps < 100);
        }
        assert_eq!(r.app.doc, pc_doc::Document::default());
        assert!(!r.app.unsaved);
        for _ in 0..steps {
            r.click("Redo");
        }
        assert_eq!(r.app.doc.to_text(), done);
        assert!(!r.app.can_redo());

        // Saved and opened it is the same.
        r.click("Save");
        let saved = String::from_utf8(r.log.borrow().downloads[0].1.clone()).expect("text");
        r.open(&saved);
        assert_eq!(r.app.doc.to_text(), done);
        near(r.volume(), 2.0 * plate(80.0) - 20.0 * 5.0 * 20.0);

        // The pocket goes as one, too.
        r.click("feature:subtract1");
        r.click("Delete");
        near(r.volume(), 2.0 * plate(80.0));
        assert!(r.app.doc.position("pad2").is_none());
    }
}

#[test]
fn pads_stand_on_their_planes() {
    for (plane, size) in [("XY", [60.0, 40.0, 10.0]), ("XZ", [60.0, 10.0, 40.0]), ("YZ", [10.0, 60.0, 40.0])]
    {
        let mut r = Robot::new();
        r.plate(plane);
        r.enter("field:offset", "7");
        // The arrow keys step from the number that is there.
        r.click("field:offset");
        r.key(Key::ArrowUp, Modifiers::NONE);
        assert_eq!(r.sketch().offset, 8.0);
        r.key(Key::ArrowDown, Modifiers::NONE);
        r.key(Key::Enter, Modifiers::NONE);
        r.click("Finish sketch");
        r.click("Pad");
        let bounds = r.app.result.solid.as_ref().expect("a solid").bounds;
        bounds.size().into_iter().zip(size).for_each(|(got, want)| near(got, want));
        let low = match plane {
            "XY" => bounds.min[2],
            "XZ" => -bounds.max[1],
            _ => bounds.min[0],
        };
        near(low, 7.0);
    }
}

#[test]
fn a_chain_of_lines_and_an_arc_make_an_outline() {
    let mut r = Robot::new();
    r.new_sketch("XY");
    r.tool("Line");
    r.put(0.0, 0.0);
    r.put(30.0, 0.0);
    r.put(30.0, 20.0);
    assert_eq!(r.kinds(), ["fix", "horizontal", "vertical"]);
    r.put(5.0, 25.0);
    assert!(r.editor().open.as_ref().is_some_and(|o| o.contains("open at point")));
    // Back at the start the chain is closed and over.
    r.put(0.0, 0.0);
    assert!(r.editor().open.is_none() && r.editor().placed() == 0);
    assert_eq!(r.sketch().entities.len(), 1 + 3 + 4);

    // An arc drawn clockwise by the pointer has its ends the other way round in the file.
    r.new_sketch_after_finishing("XY");
    r.tool("Arc");
    r.put(0.0, 0.0);
    r.put(20.0, 0.0);
    for angle in [-30.0_f64, -80.0, -130.0, -180.0, -230.0] {
        let (s, c) = angle.to_radians().sin_cos();
        let pos = r.app.viewport.to_screen([20.0 * c, 20.0 * s]);
        r.frame(vec![Event::PointerMoved(pos)]);
    }
    r.put(0.0, 20.0);
    let pc_sketch::EntityKind::Arc { center, start, end, .. } =
        r.sketch().entities.last().expect("an arc").kind
    else {
        panic!("an arc")
    };
    let (from, sweep) = r.sketch().sweep(center, start, end);
    near(from.to_degrees(), 90.0);
    near(sweep.to_degrees(), 270.0);
}

impl Robot {
    fn new_sketch_after_finishing(&mut self, plane: &str) {
        self.click("Finish sketch");
        self.new_sketch(plane);
    }
}

#[test]
fn dragging_moves_what_is_free() {
    let mut r = Robot::new();
    r.new_sketch("XZ");
    r.tool("Rectangle");
    r.put(0.0, 0.0);
    r.put(20.0, 10.0);
    r.tool("Circle");
    r.put(40.0, 30.0);
    r.put(45.0, 30.0);
    r.tool("Select");
    // A corner: the sides stay square to each other.
    r.drag_mm([20.0, 10.0], [35.0, 18.0]);
    let [x, y] = r.point("p2");
    assert!((x - 35.0).abs() < 0.1 && (y - 18.0).abs() < 0.1, "{x} {y}");
    near(r.point("p1")[0], x);
    // A side, a radius, and the origin, which is fixed.
    r.drag_mm([x, 9.0], [x - 10.0, 9.0]);
    assert!((r.point("p2")[0] - (x - 10.0)).abs() < 0.1);
    r.drag_mm([45.0, 30.0], [48.0, 30.0]);
    let circle = r.sketch().find("c1").expect("a circle");
    assert!((r.sketch().round(circle).expect("round").1 - 8.0).abs() < 0.1);
    r.drag_mm([0.0, 0.0], [5.0, 5.0]);
    near(r.point("origin")[0], 0.0);
    // Empty space moves the view instead.
    let camera = r.app.viewport.camera.clone();
    r.drag_mm([-20.0, -20.0], [-30.0, -20.0]);
    assert_ne!(r.app.viewport.camera.target, camera.target);
    // Each drag is one step back, and the sketch stays open. The origin did not move, so that was no step.
    for _ in 0..3 {
        r.key(Key::Z, Modifiers::COMMAND);
    }
    near(r.point("p2")[0], 20.0);
    assert_eq!(r.editor().tool, crate::sketcher::Tool::Select);
}

#[test]
fn conflicts_and_repeats_are_explained() {
    let mut r = Robot::new();
    r.plate("XY");
    // What was typed is what is stored.
    assert_eq!((r.point("origin"), r.point("p2"), r.point("p4")), ([0.0; 2], [60.0, 40.0], [20.0, 15.0]));
    let before = r.app.doc.clone();
    // The far side is 60 long already: saying so again is needless, saying 50 is wrong.
    r.constrain("distance", &["l3"]);
    assert!(!r.editor().analysis.redundant.is_empty());
    assert!(r.shown.contains("Any one of them can go"));
    r.key(Key::Escape, Modifiers::NONE);
    r.key(Key::Escape, Modifiers::NONE);
    let id = r.sketch().constraints.last().expect("a constraint").id.clone();
    r.enter(&format!("field:{id}.value"), "50");
    assert!(r.field_problem().contains("cannot all be true at once"), "{}", r.field_problem());
    assert!(r.field_problem().contains("Distance of"));
    r.key(Key::Escape, Modifiers::NONE);
    r.click(&format!("remove:{id}"));
    assert_eq!(r.app.doc, before);

    // A size that contradicts is offered as a measured one: the diagonal is longer than the sides allow.
    r.constrain("angle", &["l1", "l3"]);
    assert_eq!(r.sketch().constraints.len(), before.sketch(1).expect("a sketch").constraints.len() + 1);
    r.click("Undo");
    r.constrain("vertical", &["l1"]);
    let message = r.editor().message.as_ref().expect("a message").text.clone();
    assert!(message.contains("the new one"), "{message}");
    assert_eq!(r.app.doc, before);
    r.click("Close");
    assert!(r.editor().message.is_none());
}

#[test]
fn every_constraint_can_be_added_from_a_selection() {
    // Free parts, so that each constraint has something to hold: two lines, two circles, an arc, points.
    let sketch = r#"{ "format": "pocketcad", "version": 2, "requires": ["sketch"], "name": "t", "root": "b", "features": [
        { "id": "b", "type": "box", "x": 1, "y": 2, "z": 3 },
        { "id": "s", "type": "sketch", "plane": "XY", "entities": [
          { "id": "a", "type": "point", "x": 0, "y": 0 }, { "id": "b", "type": "point", "x": 40, "y": 6 },
          { "id": "c", "type": "point", "x": 5, "y": 30 }, { "id": "d", "type": "point", "x": 45, "y": 45 },
          { "id": "e", "type": "point", "x": 70, "y": 10 }, { "id": "f", "type": "point", "x": 75, "y": 45 },
          { "id": "ab", "type": "line", "a": "a", "b": "b" }, { "id": "cd", "type": "line", "a": "c", "b": "d" },
          { "id": "ce", "type": "circle", "center": "e", "r": 9, "segments": 32 },
          { "id": "cf", "type": "circle", "center": "f", "r": 7, "segments": 32 }] }] }"#;
    for (kind, chosen) in [
        ("coincident", &["b", "d"][..]),
        ("point_on", &["ab", "c"]),
        ("point_on", &["ce", "c"]),
        ("horizontal", &["ab"]),
        ("vertical", &["a", "c"]),
        ("parallel", &["ab", "cd"]),
        ("perpendicular", &["ab", "cd"]),
        ("equal", &["ab", "cd"]),
        ("equal", &["ce", "cf"]),
        ("tangent", &["ce", "cd"]),
        ("tangent", &["ce", "cf"]),
        ("symmetric", &["a", "c", "e"]),
        ("symmetric", &["ab", "c", "e"]),
        ("midpoint", &["ab", "e"]),
        ("fix", &["c"]),
        ("distance", &["ab"]),
        ("distance", &["cd", "a"]),
        ("distance_x", &["a", "d"]),
        ("distance_y", &["cd"]),
        ("radius", &["cf"]),
        ("diameter", &["ce"]),
        ("angle", &["ab", "cd"]),
    ] {
        let mut r = Robot::new();
        r.open(sketch);
        r.click("feature:s");
        r.click("Edit sketch");
        let free = r.editor().analysis.dof;
        r.constrain(kind, chosen);
        assert_eq!(r.kinds(), [kind], "{chosen:?}: {:?}", r.editor().message.as_ref().map(|m| &m.text));
        assert!(r.editor().analysis.dof < free, "{kind}");
        assert!(r.editor().analysis.worst <= pc_sketch::SOLVED);
        r.key(Key::Escape, Modifiers::NONE);
        r.click("remove:k1");
        assert_eq!(r.editor().analysis.dof, free);
    }
    assert_eq!(pc_sketch::ConstraintType::ALL.len(), 17);
}

#[test]
fn construction_points_and_deleting() {
    let mut r = Robot::new();
    r.new_sketch("XY");
    r.tool("Rectangle");
    r.put(-20.0, -10.0);
    r.put(20.0, 10.0);
    r.tool("Select");
    r.click("entity:l2");
    r.click("Construction");
    assert!(r.sketch().entities[r.sketch().find("l2").expect("a line")].construction);
    assert!(r.editor().open.is_some());
    r.click("Construction");
    assert!(r.editor().open.is_none());
    r.key(Key::Delete, Modifiers::NONE);
    assert!(r.sketch().find("l2").is_none() && r.editor().selection.is_empty());
    // A drawing tool makes construction curves when asked to, and a point can sit on a line.
    r.click("Construction");
    r.tool("Point");
    r.put(-10.0, -10.0);
    assert_eq!(r.kinds().last(), Some(&"point_on"));
    r.tool("Circle");
    r.put(0.0, 0.0);
    r.put(5.0, 0.0);
    assert!(r.sketch().entities.last().expect("a circle").construction);
    // An open outline is explained when it is padded, and stays editable.
    r.click("Finish sketch");
    r.click("Pad");
    assert!(
        matches!(&r.app.dialog, Some(Dialog::Notice { title, .. }) if title.contains("cannot be padded"))
    );
    r.click("Close");
    r.click("Edit sketch");
}

#[test]
fn unknown_constraints_lock_the_sketch_until_deleted() {
    let mut r = Robot::with_size(1280.0, 1400.0);
    r.plate("XY");
    let mut file: serde_json::Value = serde_json::from_str(&r.app.doc.to_text()).expect("JSON");
    let strange = serde_json::json!({ "id": "odd", "type": "from_the_future", "refs": ["l1"], "extra": 1 });
    file["features"][1]["constraints"].as_array_mut().expect("a list").push(strange);
    r.open(&file.to_string());
    r.click("Discard");
    r.click("feature:sketch1");
    r.click("Edit sketch");
    assert!(r.shown.contains("so it can be looked at but not"));
    let before = r.app.doc.clone();
    r.enter("field:k6.value", "70");
    r.key(Key::Escape, Modifiers::NONE);
    r.drag_mm([60.0, 40.0], [70.0, 50.0]);
    r.tool("Point");
    r.put(-10.0, -10.0);
    assert_eq!(r.app.doc, before);
    r.app.drafts.clear();
    r.frame(vec![]);
    r.click("remove:odd");
    r.enter("field:k6.value", "70");
    near(r.point("p2")[0], 70.0);
}

#[test]
fn two_fingers_move_the_view_and_a_tap_draws() {
    let mut r = Robot::new();
    r.new_sketch("XY");
    r.tool("Circle");
    let touch = |r: &mut Robot, id: u64, phase, pos| {
        let device_id = egui::TouchDeviceId(1);
        let mut events = vec![Event::Touch { device_id, id: egui::TouchId(id), phase, pos, force: None }];
        // As the browser side does, the first finger is the pointer as well.
        if id == 0 {
            let button = |pressed| Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            events.push(Event::PointerMoved(pos));
            match phase {
                Start => events.push(button(true)),
                End => events.extend([button(false), Event::PointerGone]),
                _ => {}
            }
        }
        r.frame(events);
    };
    use egui::TouchPhase::{End, Move, Start};
    // Pinching with a drawing tool draws nothing.
    let middle = r.at("viewport");
    touch(&mut r, 0, Start, middle - vec2(40.0, 0.0));
    touch(&mut r, 1, Start, middle + vec2(40.0, 0.0));
    let height = r.app.viewport.camera.height;
    for i in 1..6 {
        touch(&mut r, 0, Move, middle - vec2(40.0 + 10.0 * i as f32, 0.0));
        touch(&mut r, 1, Move, middle + vec2(40.0 + 10.0 * i as f32, 0.0));
    }
    touch(&mut r, 1, End, middle + vec2(90.0, 0.0));
    touch(&mut r, 0, End, middle - vec2(90.0, 0.0));
    r.frame(vec![]);
    assert!(r.app.viewport.camera.height < height);
    assert_eq!((r.editor().placed(), r.sketch().entities.len()), (0, 1));

    // One finger from the centre outward draws a circle.
    let from = r.app.viewport.to_screen([10.0, 10.0]);
    let to = r.app.viewport.to_screen([20.0, 10.0]);
    r.time += 1.0;
    touch(&mut r, 0, Start, from);
    for i in 1..=4 {
        touch(&mut r, 0, Move, from + (to - from) * (i as f32 / 4.0));
    }
    touch(&mut r, 0, End, to);
    r.frame(vec![]);
    let c = r.sketch().find("c1").expect("a circle");
    near(r.sketch().round(c).expect("round").1, 10.0);
}

#[test]
fn no_name_is_shown_or_reported_while_names_are_hidden() {
    let text = r#"{ "format": "pocketcad", "version": 2, "requires": ["sketch"], "name": "Secret0", "root": "Secret8", "features": [
        { "id": "Secret7", "type": "sketch", "plane": "XY", "entities": [
          { "id": "Secret1", "type": "point", "x": 0, "y": 0 }, { "id": "Secret2", "type": "point", "x": 40, "y": 0 },
          { "id": "Secret3", "type": "point", "x": 40, "y": 30 },
          { "id": "Secret4", "type": "line", "a": "Secret1", "b": "Secret2" },
          { "id": "Secret5", "type": "line", "a": "Secret2", "b": "Secret3" }],
          "constraints": [{ "id": "Secret6", "type": "horizontal", "refs": ["Secret4"] },
            { "id": "Secret9", "type": "distance", "refs": ["Secret1", "Secret2"], "value": 40 },
            { "id": "SecretA", "type": "distance", "refs": ["Secret2", "Secret1"], "value": 40 }] },
        { "id": "Secret8", "type": "pad", "sketch": "Secret7", "h": 5 },
        { "id": "SecretB", "type": "transform", "input": "Secret8", "translate": [1, 2, 3], "rotate": [0, 0, 0] },
        { "id": "SecretC", "type": "union", "inputs": ["Secret8", "SecretB"] }] }"#;
    let mut r = Robot::new();
    r.open(text);
    let check = |r: &mut Robot, wanted: &str| {
        r.app.names_hidden = false;
        r.frame(vec![]);
        assert!(r.shown.contains("Secret") && r.shown.contains(wanted), "{wanted}");
        r.app.names_hidden = true;
        r.frame(vec![]);
        assert!(!r.shown.contains("Secret"), "a name is in the picture");
        assert!(!r.app.feedback_state().contains("Secret"), "{}", r.app.feedback_state());
        r.app.names_hidden = false;
        r.frame(vec![]);
    };
    // The pad has an open outline, which the error names.
    check(&mut r, "cannot be padded");
    for feature in ["Secret7", "SecretB", "SecretC"] {
        r.click(&format!("feature:{feature}"));
        check(&mut r, "Secret8");
    }
    r.click("feature:Secret7");
    r.click("Pad");
    check(&mut r, "It cannot be used");
    r.click("Close");
    r.click("Edit sketch");
    check(&mut r, "Any one of them can go");
    r.click("entity:Secret4");
    check(&mut r, "mm long");
    // A refused size, in its field and over the view.
    r.key(Key::Escape, Modifiers::NONE);
    r.enter("field:Secret9.value", "50");
    check(&mut r, "cannot all be true");
    r.key(Key::Escape, Modifiers::NONE);
    r.constrain("vertical", &["Secret4"]);
    check(&mut r, "the new one");
}

// ------------------------------------------------------------------------------------- on a small screen

impl Robot {
    fn rect(&self, name: &str) -> Rect {
        self.at(name);
        self.app.places[name]
    }

    /// Changes the size of the screen, as turning the phone or its keyboard does.
    fn resize(&mut self, width: f32, height: f32) {
        self.size = vec2(width, height);
        for _ in 0..8 {
            self.frame(vec![]);
        }
    }

    fn details(&self) -> bool {
        self.app.places.contains_key("details")
    }
}

const PHONES: [(f32, f32); 4] = [(360.0, 740.0), (390.0, 844.0), (844.0, 390.0), (740.0, 360.0)];

#[test]
fn a_phone_shows_mostly_the_drawing_and_everything_is_in_reach() {
    for (width, height) in PHONES {
        let mut r = Robot::with_size(width, height);
        r.new_sketch("XY");
        r.resize(width, height);
        let screen = Rect::from_min_size(Pos2::ZERO, r.size);
        let view = r.rect("viewport");
        assert!(!r.details());
        assert!(view.height() > 0.7 * height && view.width() == width, "{view} of {width} by {height}");
        for name in ["Undo", "Redo", "Fit", "Menu", "Finish sketch", "Details"] {
            let rect = r.rect(name);
            assert!(screen.contains_rect(rect), "{name} at {rect} is outside {width} by {height}");
        }
        let fingers = |r: &Robot| {
            for (name, rect) in &r.app.places {
                if !["entity:", "mark:", "hint"].iter().any(|p| name.starts_with(p)) {
                    assert!(rect.width() >= 40.0 && rect.height() >= 40.0, "{name} is only {}", rect.size());
                }
            }
        };
        fingers(&r);
        assert!(!view.intersects(r.rect("hint")), "the hint is over the drawing");

        // The tools are in one row, and the tools of all sketches are the same.
        let row = r.rect("tool:Select").center().y;
        for name in [
            "tool:Line",
            "tool:Rectangle",
            "tool:Circle",
            "tool:Arc",
            "tool:Point",
            "Construction",
            "Auto H/V",
        ] {
            assert_eq!(r.rect(name).center().y, row, "{name}");
        }

        // The panel opens and folds, and the drawing stays where it was.
        let origin = r.at("entity:origin");
        r.click("Details");
        r.resize(width, height);
        assert!(r.details() && !r.rect("details").intersects(r.rect("viewport")));
        assert!((r.at("entity:origin") - origin).length() < 0.01);
        fingers(&r);
        r.click("Details");
        r.resize(width, height);
        assert!(!r.details());
        assert_eq!(r.rect("viewport"), view);
        assert!((r.at("entity:origin") - origin).length() < 0.01);

        // The rest is in the menu, and a click into the name does not close it.
        r.click("Menu");
        r.type_into("field:name", "Bracket");
        r.click("Save");
        assert_eq!(r.log.borrow().downloads[0].0, "UntitledBracket.pcad");
        r.click("Menu");
        r.click("Feedback");
        assert_eq!(r.log.borrow().feedback, 1);
        r.click("Finish sketch");
        assert!(r.app.editor.is_none());
        r.resize(1280.0, 800.0);
        assert!(r.rect("Undo").height() < 30.0, "wide windows keep their small buttons");
    }
}

#[test]
fn a_number_stays_in_sight_over_the_keyboard() {
    for (width, height) in PHONES {
        let mut r = Robot::with_size(width, height);
        r.new_sketch("XY");
        r.tool("Rectangle");
        r.put(-10.0, -10.0);
        r.put(20.0, 15.0);
        r.tool("Select");
        r.click("entity:l1");
        r.click("constrain:horizontal");
        r.click("Undo");
        r.key(Key::Escape, Modifiers::NONE);
        // The size of the last line is the last in the list.
        r.click("entity:l3");
        let mut row = r.rect("constrain:distance");
        if row.max.x > width {
            // It is further on in the row.
            let from = r.at("constrain:horizontal");
            r.drag(from, from - vec2(150.0, 0.0));
            r.resize(width, height);
            row = r.rect("constrain:distance");
        }
        assert!(row.min.x > 0.0 && row.max.x <= width, "{row}");
        r.click("constrain:distance");
        let id = r.sketch().constraints.last().expect("a size").id.clone();
        let field = format!("field:{id}.value");
        let check = |r: &Robot| {
            let (panel, rect) = (r.rect("details"), r.rect(&field));
            assert!(panel.contains_rect(rect), "{rect} is outside {panel}");
            assert!(rect.max.y < r.size.y);
        };
        r.resize(width, height);
        check(&r);
        r.resize(width, height / 2.0);
        assert!(r.rect("viewport").height() > 30.0, "{}", r.rect("viewport"));
        check(&r);
        // A refused number stays with its reason.
        r.frame(vec![Event::Text("x".into())]);
        r.key(Key::Enter, Modifiers::NONE);
        assert!(r.details() && r.field_problem().contains("not a number"));
        r.enter(&field, "42");
        near(r.sketch().constraints.last().expect("a size").value.expect("a value"), 42.0);
        r.resize(width, height);
        // Touching the panel was a wish to keep it.
        assert!(r.details());
        r.click("Details");
        r.key(Key::Escape, Modifiers::NONE);

        // Tapping a size in the drawing is enough to change it, and the panel goes again by itself.
        r.click("Fit");
        let view = r.rect("viewport");
        assert!(!r.details());
        r.click(&format!("mark:{id}"));
        r.resize(width, height / 2.0);
        check(&r);
        r.frame(vec![Event::Text("30".into())]);
        r.key(Key::Enter, Modifiers::NONE);
        r.resize(width, height);
        near(r.sketch().constraints.last().expect("a size").value.expect("a value"), 30.0);
        assert!(!r.details());
        assert_eq!(r.rect("viewport"), view);
    }
}

#[test]
fn messages_do_not_cover_the_drawing() {
    for (width, height) in [(360.0, 740.0), (844.0, 390.0), (1280.0, 800.0)] {
        let mut r = Robot::with_size(width, height);
        r.new_sketch("XY");
        r.tool("Rectangle");
        r.put(-10.0, -10.0);
        r.put(20.0, 15.0);
        r.app.change_sketch(|s| {
            s.constrain(pc_sketch::ConstraintType::Vertical, &["l1"], None);
        });
        r.resize(width, height);
        assert!(r.shown.contains("Nothing was changed"));
        assert!(!r.rect("viewport").intersects(r.rect("Close")));
        assert!(r.rect("viewport").height() > 0.4 * height, "{}", r.rect("viewport"));
        r.click("Close");
        assert!(r.editor().message.is_none());
    }
}

#[test]
fn level_lines_are_kept_so_only_when_asked() {
    for (width, height) in [(390.0, 844.0), (1280.0, 800.0)] {
        let mut r = Robot::with_size(width, height);
        r.new_sketch("XY");
        assert!(r.app.auto_level);
        if r.rect("Auto H/V").max.x > width {
            let from = r.at("tool:Rectangle");
            for _ in 0..2 {
                r.drag(from, from - vec2(150.0, 0.0));
            }
            r.resize(width, height);
        }
        assert!(r.rect("Auto H/V").max.x <= width);
        r.click("Auto H/V");
        r.app.editor.as_mut().expect("a sketch").use_tool(crate::sketcher::Tool::Line);
        r.put(5.0, 5.0);
        r.put(20.0, 5.0);
        r.put(20.0, 15.0);
        assert_eq!(r.kinds(), ["fix"]);
        r.app.editor.as_mut().expect("a sketch").use_tool(crate::sketcher::Tool::Rectangle);
        r.put(-20.0, -20.0);
        r.put(-10.0, -10.0);
        assert_eq!(r.kinds(), ["fix"]);
        assert!(r.sketch().find("l6").is_some());
        // The choice lasts for the next sketch, until it is changed.
        r.new_sketch_after_finishing("XY");
        assert!(!r.app.auto_level);
        r.app.auto_level = true;
        r.app.editor.as_mut().expect("a sketch").use_tool(crate::sketcher::Tool::Rectangle);
        r.put(-20.0, -20.0);
        r.put(-10.0, -10.0);
        assert_eq!(r.kinds(), ["fix", "horizontal", "vertical", "horizontal", "vertical"]);
    }
}

#[test]
fn a_phone_hides_names_too() {
    let mut r = Robot::with_size(390.0, 844.0);
    r.open(
        r#"{ "format": "pocketcad", "version": 2, "requires": ["sketch"], "name": "Secret0", "root": "b", "features": [
        { "id": "b", "type": "box", "x": 1, "y": 2, "z": 3 },
        { "id": "Secret1", "type": "sketch", "plane": "XY", "entities": [
          { "id": "Secret2", "type": "point", "x": 0, "y": 0 }, { "id": "Secret3", "type": "point", "x": 40, "y": 0 },
          { "id": "Secret4", "type": "line", "a": "Secret2", "b": "Secret3" }],
          "constraints": [{ "id": "Secret5", "type": "horizontal", "refs": ["Secret4"] }] }] }"#,
    );
    r.click("feature:Secret1");
    r.click("Edit sketch");
    r.click("Details");
    r.click("entity:Secret4");
    r.app.change_sketch(|s| {
        s.constrain(pc_sketch::ConstraintType::Vertical, &["Secret4"], None);
    });
    r.click("Menu");
    assert!(r.shown.contains("Secret0") && r.shown.contains("Secret4"));
    r.app.names_hidden = true;
    r.frame(vec![]);
    assert!(!r.shown.contains("Secret"), "a name is in the picture");
}

// ----------------------------------------------------------------------------- rounded and bevelled edges

/// What rounding takes from a rectangle of a by b at one end, or adds around it when `out` is -1: the difference to
/// the rectangle, summed over the straight pieces of the rim.
fn rim_volume(a: f64, b: f64, out: f64, rim: &[[f64; 2]]) -> f64 {
    let area = |x: f64| (a * b - (a - 2.0 * out * x) * (b - 2.0 * out * x)) * out;
    let piece = |p: [f64; 2], q: [f64; 2]| {
        // The area is quadratic in between, for which Simpson's rule is exact.
        (area(p[0]) + 4.0 * area((p[0] + q[0]) / 2.0) + area(q[0])) / 6.0 * (p[1] - q[1])
    };
    rim.windows(2).map(|w| piece(w[0], w[1])).sum()
}

fn round_rim(r: f64) -> Vec<[f64; 2]> {
    let at = |k: u32| (90.0 * f64::from(k) / 8.0).to_radians();
    (0..=8).map(|k| [r * (1.0 - at(k).cos()), r * (1.0 - at(k).sin())]).collect()
}

impl Robot {
    fn features(&self) -> Vec<&str> {
        self.app.doc.features().iter().map(|f| f.id.as_str()).collect()
    }

    /// The number field that has the focus gets a value.
    fn write(&mut self, text: &str) {
        self.frame(vec![]);
        self.frame(vec![Event::Text(text.into())]);
        self.key(Key::Enter, Modifiers::NONE);
    }
}

#[test]
fn a_box_is_rounded_changed_and_put_back() {
    let mut r = Robot::new();
    r.click("round:top");
    near(r.volume(), 8000.0 - rim_volume(20.0, 20.0, 1.0, &round_rim(2.0)));
    r.write("3");
    let done = 8000.0 - rim_volume(20.0, 20.0, 1.0, &round_rim(3.0));
    near(r.volume(), done);

    // Too large: the step says so, stays editable, and the number can be put right.
    r.enter("field:r", "10");
    assert!(r.app.result.solid.is_none());
    assert!(r.shown.contains("too large"), "the reason is not shown");
    r.click("Undo");
    near(r.volume(), done);
    r.click("Redo");
    assert!(r.app.result.solid.is_none());
    r.enter("field:r", "3");
    near(r.volume(), done);

    // By a click on the other end in the view, from the list, and single sides.
    r.click("edge:bottom:y-");
    near(r.volume(), done);
    let at = |r: &Robot| {
        serde_json::from_str::<serde_json::Value>(&r.app.doc.to_text()).expect("JSON")["features"][1].clone()
    };
    assert_eq!(at(&r)["at"], "bottom");
    r.click("at:top");
    assert_eq!(at(&r)["at"], "top");
    r.click("single sides");
    r.click("side:x+");
    r.click("edge:top:y-");
    assert_eq!(at(&r)["sides"], serde_json::json!(["y+", "x-"]));
    r.click("side:y+");
    r.click("side:x-");
    assert!(matches!(&r.app.dialog, Some(Dialog::Notice { lines, .. }) if lines[0].contains("At least one")));
    r.click("Close");
    r.click("single sides");
    assert_eq!(at(&r).get("sides"), None);
    near(r.volume(), done);

    // The other end from the box itself, and the taken one is closed.
    r.click("feature:box1");
    r.click("round:top");
    assert_eq!(r.app.doc.features().len(), 2);
    r.click("bevel:bottom");
    r.write("1");
    near(r.volume(), done - rim_volume(20.0, 20.0, 1.0, &[[0.0, 1.0], [1.0, 0.0]]));
    r.enter("field:d2", "4");
    near(r.volume(), done - rim_volume(20.0, 20.0, 1.0, &[[0.0, 4.0], [1.0, 0.0]]));
    assert_eq!(r.features(), ["box1", "round1", "bevel1"]);
    // Deleting the first leaves the second.
    r.click("feature:round1");
    r.click("Delete");
    near(r.volume(), 8000.0 - rim_volume(20.0, 20.0, 1.0, &[[0.0, 4.0], [1.0, 0.0]]));
}

#[test]
fn a_pocket_is_rounded_as_the_user_sees_it() {
    for (width, height) in [(1280.0, 1000.0), (390.0, 2200.0)] {
        let mut r = Robot::with_size(width, height);
        r.new_sketch("XY");
        r.enter("field:offset", "20");
        r.tool("Rectangle");
        r.put(-5.0, -5.0);
        r.put(5.0, 5.0);
        r.click("Finish sketch");
        r.click("Pocket");
        near(r.volume(), 8000.0 - 500.0);
        assert!(!r.app.places.contains_key("round:foot") && !r.app.places.contains_key("round:top"));
        r.click("bevel:mouth");
        r.write("1");
        // The bevel cuts more away.
        let opening = 8000.0 - 500.0 - rim_volume(10.0, 10.0, -1.0, &[[0.0, 1.0], [1.0, 0.0]]);
        near(r.volume(), opening);
        r.click("feature:subtract1");
        r.click("round:bottom");
        r.write("2");
        near(r.volume(), opening + rim_volume(10.0, 10.0, 1.0, &round_rim(2.0)));
        assert_eq!(r.features(), ["box1", "sketch1", "pad1", "bevel1", "round1", "subtract1"]);
        assert!(!r.app.places.contains_key("feature:pad1"));
        assert!(r.at("feature:subtract1").y < r.at("feature:bevel1").y);

        // More than the pocket is deep: said at the round, not at the pocket.
        r.enter("field:r", "4.5");
        assert_eq!(r.app.result.problems[0].feature.as_deref(), Some("round1"));
        r.click("feature:subtract1");
        assert!(r.shown.contains("waits for one before it"));
        r.click("feature:round1");
        r.click("Delete");
        near(r.volume(), opening);
        // The pocket is selected again, still one step, and goes with its bevel.
        assert_eq!(r.app.doc.features()[r.app.selected].id, "subtract1");
        r.click("Delete");
        assert_eq!(r.features(), ["box1", "sketch1"]);
        r.click("Undo");
        near(r.volume(), opening);
    }
}

#[test]
fn the_foot_of_a_boss_is_filled() {
    let mut r = Robot::with_size(1280.0, 1000.0);
    r.new_sketch("XY");
    r.enter("field:offset", "20");
    r.tool("Rectangle");
    r.put(-5.0, -5.0);
    r.put(5.0, 5.0);
    r.click("Finish sketch");
    r.click("Pad onto result");
    near(r.volume(), 9000.0);
    // The end on the box is no edge.
    assert!(!r.app.places.contains_key("round:bottom") && !r.app.places.contains_key("round:mouth"));
    r.click("round:foot");
    r.write("2");
    near(r.volume(), 9000.0 + rim_volume(10.0, 10.0, -1.0, &round_rim(2.0)));
    // Edges that a boolean made are refused in words.
    r.click("feature:union1");
    assert!(r.shown.contains("cannot be rounded here"));
}

#[test]
fn an_opening_off_the_face_is_refused_in_words() {
    let mut r = Robot::with_size(1280.0, 1000.0);
    r.new_sketch("XY");
    r.enter("field:offset", "10");
    r.tool("Rectangle");
    r.put(-5.0, -5.0);
    r.put(5.0, 5.0);
    r.click("Finish sketch");
    r.click("Pocket");
    near(r.volume(), 8000.0 - 1000.0);
    assert!(r.shown.contains("The opening cannot be rounded here"));
    assert!(r.app.places.contains_key("round:bottom") && !r.app.places.contains_key("round:mouth"));
}

#[test]
fn loops_are_chosen_one_by_one() {
    let mut r = Robot::with_size(1280.0, 1000.0);
    r.plate("XY");
    r.click("Finish sketch");
    r.click("Pad");
    let plain = r.volume();
    r.click("bevel:top");
    r.write("1");
    let outer = rim_volume(60.0, 40.0, 1.0, &[[0.0, 1.0], [1.0, 0.0]]);
    let both = plain - r.volume();
    assert!(both > outer);
    r.click("loop:1");
    near(plain - r.volume(), outer);
    // The hole has none, so it can have its own.
    r.click("feature:pad1");
    r.click("bevel:top");
    r.write("1");
    near(plain - r.volume(), both);
    r.click("feature:pad1");
    assert!(r.shown.contains("done already"));
    // Clicking an edge in the view adds or takes its loop.
    r.click("feature:bevel1");
    r.click("edge:top:c1");
    assert!(r.app.result.problems[0].message.contains("already"), "{:?}", r.app.result.problems);
    r.click("edge:top:c1");
    near(plain - r.volume(), both);
    // A line that is gone from the sketch is a fault of the bevel that names it, and can be put right.
    let lost = r.app.doc.with_field(3, "loops", serde_json::json!(["gone"]));
    r.app.apply(lost);
    r.frame(vec![]);
    r.frame(vec![]);
    assert!(r.app.result.problems.iter().any(|p| p.message.contains("no longer an edge")));
}

#[test]
fn a_corner_of_a_sketch_is_rounded_and_bevelled() {
    let mut r = Robot::with_size(1280.0, 1000.0);
    r.new_sketch("XY");
    r.tool("Rectangle");
    r.put(0.0, 0.0);
    r.put(30.0, 20.0);
    r.tool("Select");
    r.click("entity:l1");
    r.click("entity:l2");
    r.click("corner:round");
    r.write("6");
    assert_eq!(r.field_problem(), "");
    assert_eq!(r.editor().analysis.dof, 2);
    assert!(r.editor().open.is_none());
    // Larger than its lines: refused, and nothing moves.
    let before = r.app.doc.clone();
    let radius = r.sketch().constraints.last().expect("a radius").id.clone();
    r.enter(&format!("field:{radius}.value"), "50");
    let problem = r.field_problem();
    assert!(problem.contains("too large") || problem.contains("cannot all be true"), "{problem}");
    assert_eq!(r.app.doc, before);
    r.key(Key::Escape, Modifiers::NONE);
    r.key(Key::Escape, Modifiers::NONE);

    // By the corner point, a bevel.
    r.key(Key::Escape, Modifiers::NONE);
    r.click("entity:p2");
    r.click("corner:bevel");
    r.write("3");
    r.click("Finish sketch");
    r.click("Pad");
    let step = 90.0_f64.to_radians() / 8.0;
    let corner = 36.0 - 8.0 * 0.5 * 36.0 * step.sin();
    // The bevel is 3 along one line; the other length is what it started with.
    let sketch = r.app.doc.sketch(1).expect("a sketch");
    let other = sketch.constraints.last().expect("a size").value.expect("a value");
    // The solver may move what is free, which the size of the rectangle is.
    let far = sketch.at(sketch.find("p2").expect("the corner"));
    near(r.volume(), (far[0] * far[1] - corner - 1.5 * other) * 10.0);
    // The round corner is one outline with the rest, so the top rounds as a whole.
    r.click("round:top");
    r.write("1");
    assert!(r.app.result.problems.is_empty());

    // Not a corner: said in words.
    r.click("feature:sketch1");
    r.click("Edit sketch");
    r.click("entity:l1");
    r.click("entity:l3");
    r.click("corner:round");
    assert!(r.editor().message.as_ref().is_some_and(|m| m.text.contains("no corner of two lines")));
}

#[test]
fn rims_hide_names_and_fit_fingers() {
    let text = r#"{ "format": "pocketcad", "version": 2, "requires": ["sketch", "rims"], "name": "Secret0", "root": "SecretC", "features": [
        { "id": "Secret7", "type": "sketch", "plane": "XY", "entities": [
          { "id": "Secret1", "type": "point", "x": 0, "y": 0 }, { "id": "Secret2", "type": "point", "x": 40, "y": 0 },
          { "id": "Secret3", "type": "point", "x": 40, "y": 30 },
          { "id": "Secret4", "type": "line", "a": "Secret1", "b": "Secret2" },
          { "id": "Secret5", "type": "line", "a": "Secret2", "b": "Secret3" },
          { "id": "Secret6", "type": "line", "a": "Secret3", "b": "Secret1" }], "constraints": [] },
        { "id": "Secret8", "type": "pad", "sketch": "Secret7", "h": 5 },
        { "id": "SecretC", "type": "round", "input": "Secret8", "at": "top", "r": 20, "segments": 4, "sides": ["Secret4"] }] }"#;
    for (width, height) in [(1280.0, 800.0), (390.0, 2200.0), (390.0, 844.0), (360.0, 740.0)] {
        let mut r = Robot::with_size(width, height);
        r.open(text);
        let problems = &r.app.result.problems;
        assert!(problems.len() == 1 && problems[0].message.contains("too large"), "{problems:?}");
        // On a phone the list goes on below.
        assert!(r.shown.contains(if width > 700.0 || height > 1000.0 { "Secret4" } else { "Secret" }));
        r.app.names_hidden = true;
        r.frame(vec![]);
        assert!(!r.shown.contains("Secret"), "a name is in the picture");
        assert!(!r.app.feedback_state().contains("Secret"), "{}", r.app.feedback_state());
        r.app.names_hidden = false;
        r.frame(vec![]);
        for step in ["SecretC", "Secret8"] {
            if width < 700.0 {
                r.click(&format!("feature:{step}"));
                let view = r.rect("viewport");
                for (name, rect) in &r.app.places {
                    if [
                        "round:", "bevel:", "at:", "loop:", "side:", "single", "feature:", "field:r",
                        "field:s",
                    ]
                    .iter()
                    .any(|p| name.starts_with(p))
                    {
                        assert!(rect.width() >= 40.0 && rect.height() >= 40.0, "{name}: {}", rect.size());
                        assert!(
                            !rect.intersects(view) || rect.min.y > view.max.y - 1.0,
                            "{name} is over the drawing"
                        );
                    }
                }
            }
        }
    }
}
#[test]
fn dragging_scrolls_the_small_panel_even_on_its_bar() {
    for x in [240.0, 376.0] {
        let mut r = Robot::with_size(390.0, 844.0);
        let before = r.at("bevel:top").y;
        let at = |d: f32| Pos2::new(x, 740.0 - d);
        r.frame(vec![Event::PointerMoved(at(0.0))]);
        r.press(at(0.0), true);
        for step in 1..=16 {
            r.frame(vec![Event::PointerMoved(at(100.0_f32.min(12.5 * step as f32)))]);
        }
        r.press(at(100.0), false);
        r.frame(vec![]);
        let moved = before - r.at("bevel:top").y;
        assert!((moved - 100.0).abs() < 15.0, "from {x}: {moved}");
    }
}
