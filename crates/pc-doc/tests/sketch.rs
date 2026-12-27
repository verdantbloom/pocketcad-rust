//! Editing sketches through the document.

use pc_doc::{BooleanOp, CornerRefused, Cut, Document, Edges, ErrorCode, FeatureType, Place, Refused};
use pc_sketch::{ConstraintType as T, CornerCut, CornerFault, Drag, EntityKind, Plane, analyse};
use serde_json::{Value, json};

/// A rectangle p1..p4 with l1..l4 from the origin outward, 40 by 20, fully constrained.
fn rectangle() -> (Document, usize) {
    let doc = Document::default().with_new_sketch(Plane::XY, 0.0).expect("valid");
    let i = doc.features().len() - 1;
    let doc = doc.with_sketch(i, |s| {
        let p = [[0.0, 0.0], [38.0, 1.0], [41.0, 19.0], [-1.0, 21.0]].map(|at| s.point(at));
        for k in 0..4 {
            s.line(&p[k], &p[(k + 1) % 4], false);
        }
        s.constrain(T::Coincident, &["origin", "p1"], None);
        for (kind, line) in
            [(T::Horizontal, "l1"), (T::Vertical, "l2"), (T::Horizontal, "l3"), (T::Vertical, "l4")]
        {
            s.constrain(kind, &[line], None);
        }
        s.constrain(T::Distance, &["p1", "p2"], Some(40.0));
        s.constrain(T::Distance, &["p2", "p3"], Some(20.0));
    });
    (doc.expect("solvable"), i)
}

fn json(doc: &Document) -> Value {
    serde_json::from_str(&doc.to_text()).expect("JSON")
}

fn at(doc: &Document, sketch: usize, point: &str) -> [f64; 2] {
    let sketch = doc.sketch(sketch).expect("a sketch");
    sketch.at(sketch.find(point).expect("the point"))
}

#[test]
fn edits_are_solved_and_written() {
    let (doc, i) = rectangle();
    let near = |p: [f64; 2], q: [f64; 2]| (p[0] - q[0]).abs() < 1e-9 && (p[1] - q[1]).abs() < 1e-9;
    assert!(near(at(&doc, i, "p3"), [40.0, 20.0]), "{:?}", at(&doc, i, "p3"));
    let found = analyse(doc.sketch(i).expect("a sketch"));
    assert_eq!((found.dof, found.redundant.len()), (0, 0));
    assert!(found.settled.iter().all(|&s| s));

    // k7 is the width: the constraint of the origin is k1.
    let wide = doc.with_sketch(i, |s| s.set("k7", "value", json!(60))).expect("solvable");
    assert!(near(at(&wide, i, "p3"), [60.0, 20.0]));
    assert_eq!(Document::parse(&wide.to_text()).expect("valid"), wide);
}

#[test]
fn a_conflict_is_named_and_changes_nothing() {
    let (doc, i) = rectangle();
    let result = doc.with_sketch(i, |s| {
        s.constrain(T::Distance, &["p3", "p4"], Some(50.0));
    });
    let Err(Refused::Conflicting(names)) = result else { panic!("{result:?}") };
    assert!(names.contains(&"k7".into()) && names.contains(&"k9".into()), "{names:?}");
    let doubled = doc.with_sketch(i, |s| {
        s.constrain(T::Distance, &["p3", "p4"], Some(40.0));
    });
    let doubled = doubled.expect("solvable");
    let redundant = analyse(doubled.sketch(i).expect("a sketch")).redundant;
    assert!(redundant.len() >= 2, "{redundant:?}");
}

#[test]
fn deleting_takes_what_depended_on_it() {
    let (doc, i) = rectangle();
    let ids = |doc: &Document, list: &str| -> Vec<String> {
        let list = json(doc)["features"][i][list].as_array().expect("a list").clone();
        list.iter().map(|e| e["id"].as_str().expect("an id").into()).collect()
    };
    // Other lines still use the ends of l2.
    let less = doc.with_sketch(i, |s| s.remove(&["l2".into()])).expect("solvable");
    assert_eq!(ids(&less, "entities"), ["origin", "p1", "p2", "p3", "p4", "l1", "l3", "l4"]);
    assert_eq!(ids(&less, "constraints"), ["k1", "k2", "k3", "k5", "k6", "k7", "k8"]);
    // Without l1 and l4 nothing uses p1, but p2 is still part of l2.
    let less = doc.with_sketch(i, |s| s.remove(&["p1".into()])).expect("solvable");
    assert_eq!(ids(&less, "entities"), ["origin", "p2", "p3", "p4", "l2", "l3"]);
    assert_eq!(ids(&less, "constraints"), ["k1", "k4", "k5", "k8"]);
}

#[test]
fn dragging_respects_the_constraints() {
    let (doc, i) = rectangle();
    let doc = doc.with_sketch(i, |s| s.remove(&["k7".into()])).expect("solvable");
    let p3 = doc.sketch(i).expect("a sketch").find("p3").expect("a point");
    let moved = doc.with_pull(i, &[(p3, [70.0, 90.0])], &[]).expect("solvable");
    let [x, y] = at(&moved, i, "p3");
    assert!((x - 70.0).abs() < 0.01 && (y - 20.0).abs() < 1e-9, "{x} {y}");
}

#[test]
fn unknown_constraints_are_kept_and_lock_the_sketch() {
    let (doc, i) = rectangle();
    let mut text = json(&doc);
    let strange = json!({ "id": "z", "type": "from_the_future", "refs": 5, "more": [1] });
    text["features"][i]["constraints"].as_array_mut().expect("a list").push(strange.clone());
    let doc = Document::parse(&text.to_string()).expect("valid");
    assert_eq!(json(&doc)["features"][i]["constraints"][8], strange);
    let moved = doc.with_sketch(i, |s| s.set("p1", "x", json!(3)));
    assert_eq!(moved, Err(Refused::ReadOnly("z".into())));
    let less = doc.with_sketch(i, |s| s.remove(&["k7".into()]));
    assert_eq!(less, Err(Refused::ReadOnly("z".into())));
    // The rest of the document can still be edited.
    assert!(doc.with_number(0, &["x"], 5.0).is_ok());
    let free = doc.with_sketch(i, |s| s.remove(&["z".into()])).expect("solvable");
    assert!(free.with_sketch(i, |s| s.set("k7", "value", json!(60))).is_ok());
}

#[test]
fn the_lowest_version_is_written() {
    let doc = Document::default();
    assert_eq!((doc.version(), json(&doc).get("requires")), (1, None));
    let (with, i) = rectangle();
    assert_eq!((with.version(), &json(&with)["requires"]), (2, &json!(["sketch"])));
    assert_eq!(with.without(i).expect("valid"), doc);

    // A file with version 2 that needs nothing of it is written as version 1, but not when it has a label.
    let mut file = json(&doc);
    file["version"] = json!(2);
    file["requires"] = json!([]);
    assert_eq!(Document::parse(&file.to_string()).expect("valid").version(), 1);
    file["features"][0]["label"] = json!("Base");
    assert_eq!(Document::parse(&file.to_string()).expect("valid").version(), 2);
}

#[test]
fn a_missing_capability_comes_before_everything_else() {
    let text = r#"{"format":"pocketcad","version":2,"requires":["sketch","revolve"],"features":7}"#;
    let problems = Document::parse(text).expect_err("not supported");
    assert_eq!(problems.len(), 1);
    assert_eq!(problems[0].code, ErrorCode::Unsupported);
    assert!(problems[0].message.contains("\"revolve\"") && !problems[0].message.contains("\"sketch\""));
}

#[test]
fn a_pocket_is_added_and_removed_as_one() {
    let (doc, i) = rectangle();
    let root = doc.root().to_owned();
    let cut = doc.with_pad(i, [1.0, 5.0], Some((&root, BooleanOp::Subtract))).expect("valid");
    let last = cut.features().len() - 1;
    assert_eq!(cut.root(), cut.features()[last].id);
    assert_eq!(cut.pocket(last), Some(last - 1));
    assert!(!cut.can_remove(i) && !cut.can_remove(0));
    assert_eq!(cut.without(last).expect("valid"), doc);

    // As soon as something else uses the pad, the two are separate steps.
    let pad = cut.features()[last - 1].id.clone();
    let both = cut.with_new(FeatureType::Transform).expect("valid");
    let used = both.edited_input(last + 1, &pad);
    assert_eq!(used.pocket(last), None);
    let joined = doc.with_pad(i, [5.0, 0.0], Some((&root, BooleanOp::Union))).expect("valid");
    assert_eq!(joined.pocket(joined.features().len() - 1), None);
}

#[test]
fn circles_follow_a_drag() {
    let doc = Document::default().with_new_sketch(Plane::YZ, -3.0).expect("valid");
    let doc = doc.with_sketch(1, |s| {
        s.circle("origin", 5.0, 32, false);
    });
    let doc = doc.expect("solvable");
    let c = doc.sketch(1).expect("a sketch").find("c1").expect("a circle");
    let doc = doc.with_pull(1, &[], &[(c, 8.0)]).expect("solvable");
    let EntityKind::Circle { r, .. } = doc.sketch(1).expect("a sketch").entities[c].kind else { panic!() };
    assert_eq!(r, 8.0);
}

/// The input of a transform, set by way of the file, as the app has no edit for it here.
trait Rewire {
    fn edited_input(&self, feature: usize, input: &str) -> Document;
}

impl Rewire for Document {
    fn edited_input(&self, feature: usize, input: &str) -> Document {
        let mut file = json(self);
        file["features"][feature]["input"] = json!(input);
        Document::parse(&file.to_string()).expect("valid")
    }
}

/// A staircase of 50 lines with 100 constraints in one piece. The time is printed, not checked.
#[test]
fn a_large_sketch_follows_a_drag() {
    let doc = Document::default().with_new_sketch(Plane::XY, 0.0).expect("a sketch");
    let doc = doc
        .with_sketch(1, |s| {
            let mut last = "origin".to_owned();
            for i in 1..=50_u32 {
                let next = s.point([f64::from(i / 2) * 5.0, f64::from(i.div_ceil(2)) * 5.0]);
                let line = s.line(&last, &next, false);
                let kind = if i % 2 == 1 { T::Vertical } else { T::Horizontal };
                s.constrain(kind, &[&line], None);
                if i > 1 {
                    s.constrain(T::Distance, &[&last, &next], Some(5.0));
                }
                last = next;
            }
        })
        .expect("solved");
    let sketch = doc.sketch(1).expect("a sketch");
    assert_eq!((sketch.constraints.len(), analyse(sketch).dof), (100, 1));
    let end = sketch.entities.iter().rposition(|e| matches!(e.kind, EntityKind::Point { .. }));
    let end = end.expect("a point");
    let [x, y] = sketch.at(end);
    let mut drag = Drag::new(sketch).expect("solved");
    let start = std::time::Instant::now();
    for i in 1..=20 {
        assert!(drag.pull(&[(end, [x, y + f64::from(i)])], &[]));
    }
    println!("{:.2} ms for each step of a drag", start.elapsed().as_secs_f64() * 50.0);
    let [u, v] = drag.sketch().at(end);
    assert!((u - x).abs() < 1e-6 && (v - y - 20.0).abs() < 0.1, "{u} {v}");
}

const FILLET: CornerCut = CornerCut::Fillet { r: 5.0, segments: 8 };

#[test]
fn a_corner_is_rounded_and_its_size_changed() {
    let (doc, i) = rectangle();
    let (round, corner) = doc.with_corner(i, ["l1", "l2"], FILLET).expect("possible");
    let sketch = |doc: &Document| doc.sketch(i).expect("a sketch").clone();
    assert_eq!(analyse(&sketch(&round)).dof, 0);
    assert_eq!(at(&round, i, "p2"), at(&doc, i, "p2"));
    assert_eq!(corner.sizes.len(), 1);
    // The next edit solves without moving anything.
    let same = round.with_sketch(i, |_| {}).expect("solved");
    assert_eq!(same, round);

    let resize = |r: f64| round.with_sketch(i, |s| s.set(&corner.sizes[0], "value", json!(r)));
    let k = sketch(&round).find_constraint(&corner.sizes[0]).expect("the radius");
    let wide = resize(15.0).expect("solvable");
    assert_eq!(sketch(&wide).overrun(&sketch(&round), k), None);
    assert!(
        (sketch(&wide).measure(T::Radius, &[sketch(&wide).find(&corner.curve).expect("the arc")]))
            .is_some_and(|r| (r - 15.0).abs() < 1e-9)
    );
    // l2 is 20 long. The solver finds an answer for 25, with the line turned around.
    let over = resize(25.0).expect("solvable");
    let line = sketch(&over).overrun(&sketch(&round), k).expect("found out");
    assert_eq!(sketch(&over).entities[line].id, "l2");
}

#[test]
fn a_corner_that_cannot_be_cut_changes_nothing() {
    let (doc, i) = rectangle();
    let refused = |lines, cut| doc.with_corner(i, lines, cut).expect_err("refused");
    let fault = CornerRefused::Fault;
    assert_eq!(refused(["l1", "l3"], FILLET), fault(CornerFault::Corner));
    assert_eq!(refused(["l1", "none"], FILLET), fault(CornerFault::Corner));
    assert_eq!(refused(["l1", "l2"], CornerCut::Chamfer { d: 2.0, d2: 20.0 }), fault(CornerFault::Size));
}

const BEVEL: Cut = Cut::Bevel { d: 1.0, d2: 1.0 };

fn requires(doc: &Document) -> Value {
    let doc = json(doc);
    json!([doc["version"], doc.get("requires")])
}

#[test]
fn every_edit_lists_exactly_the_capabilities_needed() {
    let plain = Document::default();
    let bevelled = plain.with_rim(0, Place::Top, BEVEL, &Edges::All).expect("valid");
    assert_eq!(requires(&bevelled), json!([2, ["rims"]]));
    let drawn = bevelled.with_new_sketch(Plane::XY, 0.0).expect("valid");
    assert_eq!(requires(&drawn), json!([2, ["rims", "sketch"]]));
    let again = drawn.with_sketch(2, |s| {
        s.circle("origin", 5.0, 32, false);
    });
    let again = again.expect("solvable");
    assert_eq!(requires(&again), json!([2, ["rims", "sketch"]]));
    assert_eq!(requires(&again.with_name("other").expect("valid")), json!([2, ["rims", "sketch"]]));
    assert_eq!(requires(&again.without(1).expect("valid")), json!([2, ["sketch"]]));
    assert_eq!(requires(&again.without(2).expect("valid")), json!([2, ["rims"]]));
    assert_eq!(bevelled.without(1).expect("valid"), plain);

    // The order of a file is kept, and what it does not need goes.
    let mut file = json(&again);
    file["requires"] = json!(["sketch", "rims"]);
    assert_eq!(requires(&Document::parse(&file.to_string()).expect("valid")), json!([2, ["sketch", "rims"]]));
    let mut file = json(&bevelled);
    file["requires"] = json!(["sketch", "rims"]);
    assert_eq!(requires(&Document::parse(&file.to_string()).expect("valid")), json!([2, ["rims"]]));
}

#[test]
fn a_rim_goes_on_the_pad_of_a_pocket() {
    let (doc, i) = rectangle();
    let root = doc.root().to_owned();
    let cut = doc.with_pad(i, [1.0, 5.0], Some((&root, BooleanOp::Subtract))).expect("valid");
    let last = cut.features().len() - 1;
    let round = Cut::Round { r: 1.0, segments: 4 };
    let one = cut.with_rim(last - 1, Place::Mouth, round, &Edges::Loops(vec!["l1".into()])).expect("valid");
    let two = one.with_rim(last, Place::Bottom, BEVEL, &Edges::All).expect("valid");
    let end = last + 2;
    assert_eq!((two.root(), two.pocket(end)), (cut.root(), Some(last - 1)));
    assert_eq!(two.chain(end - 1), Some((last - 1, vec![last, last + 1])));
    assert_eq!(two.features()[end].shape.inputs()[1], two.features()[end - 1].id);
    // Without either of the two it is still the same pocket, and the pocket goes with all of them.
    assert_eq!(two.without(end - 1).expect("valid"), one);
    assert_eq!(two.without(end - 2).expect("valid").pocket(end - 1), Some(last - 1));
    assert_eq!(two.without(end).expect("valid"), doc);

    let sides = Edges::Sides(vec!["l2".into(), "l3".into()]);
    let other = one.with_edges(last, &sides).expect("valid");
    assert_eq!(json(&other)["features"][last]["sides"], json!(["l2", "l3"]));
    assert_eq!(json(&other)["features"][last].get("loops"), None);
    let wrong = one.with_rim(last, Place::Top, BEVEL, &Edges::All).expect_err("mouth and top");
    assert!(wrong[0].message.contains("does not go with"), "{wrong:?}");
}
