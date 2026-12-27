use pc_doc::{Document, ErrorCode};
use pc_eval::{Evaluation, Evaluator};
use pc_kernel::ManifoldKernel;
use proptest::prelude::*;
use serde_json::{Value, json};

fn evaluate(features: &Value, root: &str) -> Evaluation {
    let text = json!({ "format": "pocketcad", "version": 1, "features": features, "root": root }).to_string();
    let doc = Document::parse(&text).unwrap_or_else(|e| panic!("{e:?}\n{text}"));
    Evaluator::new(ManifoldKernel).evaluate(&doc)
}

/// Volume of the root; an empty result counts as 0 and any other problem fails the test.
fn volume(features: &Value, root: &str) -> f64 {
    let result = evaluate(features, root);
    match (&result.solid, &result.problems[..]) {
        (Some(solid), []) => {
            assert_eq!(solid.mesh.check_closed(), Ok(()));
            solid.volume
        }
        (None, [p]) if p.code == ErrorCode::EmptyResult => 0.0,
        (_, problems) => panic!("{problems:?}\n{features}"),
    }
}

#[test]
fn problems_block_what_depends_on_them() {
    let features = json!([
        { "id": "big", "type": "sphere", "r": 1e200, "segments": 8 },
        { "id": "ok", "type": "box", "x": 1, "y": 1, "z": 1 },
        { "id": "u", "type": "union", "inputs": ["big", "ok"] }
    ]);
    let result = evaluate(&features, "u");
    assert!(result.solid.is_none());
    assert!(!result.problems.is_empty());
    assert!(result.problems.iter().all(|p| p.code == ErrorCode::Kernel), "{:?}", result.problems);
    // A feature the root does not need cannot spoil the result.
    assert_eq!(evaluate(&features, "ok").problems, []);
}

#[test]
fn an_empty_step_is_legal_when_the_result_is_not_empty() {
    let features = json!([
        { "id": "a", "type": "box", "x": 1, "y": 1, "z": 1 },
        { "id": "far", "type": "transform", "input": "a", "translate": [5, 0, 0], "rotate": [0, 0, 0] },
        { "id": "none", "type": "intersect", "inputs": ["a", "far"] },
        { "id": "u", "type": "union", "inputs": ["none", "a"] },
        { "id": "s", "type": "subtract", "inputs": ["u", "none"] }
    ]);
    assert_eq!(volume(&features, "s"), 1.0);
    assert_eq!(volume(&features, "none"), 0.0);
}

#[test]
fn an_edit_gives_the_same_solid_as_a_fresh_start() {
    let mut evaluator = Evaluator::new(ManifoldKernel);
    let mut doc = Document::default();
    for kind in ["cylinder", "transform", "subtract", "sphere", "union"] {
        doc = doc.with_new(pc_doc::FeatureType::from_name(kind).expect("a type")).expect("valid");
        for size in [10.0, 25.0, 25.0] {
            doc = doc.with_number(0, &["x"], size).expect("valid");
            let warm = evaluator.evaluate(&doc).solid.expect("solid");
            let cold = Evaluator::new(ManifoldKernel).evaluate(&doc).solid.expect("solid");
            // The kernel may split flat faces into other triangles; the shape must be the same.
            assert!((warm.volume - cold.volume).abs() <= 1e-12 * cold.volume);
            assert_eq!(warm.bounds, cold.bounds);
        }
    }
}

fn primitive() -> impl Strategy<Value = Value> {
    // Steps of 0.5 make flush and touching faces common, which is where kernels fail.
    let size = || (1_u32..40).prop_map(|n| f64::from(n) / 2.0);
    prop_oneof![
        (size(), size(), size()).prop_map(|(x, y, z)| json!({ "type": "box", "x": x, "y": y, "z": z })),
        (size(), size(), 3_u32..40)
            .prop_map(|(r, h, n)| json!({ "type": "cylinder", "r": r, "h": h, "segments": n })),
        (size(), 3_u32..24).prop_map(|(r, n)| json!({ "type": "sphere", "r": r, "segments": n })),
        (size(), size()).prop_map(|(a, h)| json!({
            "type": "extrude", "points": [[0, 0], [a, 0], [a, a], [a / 2.0, a / 2.0], [0, a]], "h": h
        })),
    ]
}

fn placed() -> impl Strategy<Value = (Value, [f64; 3], [f64; 3])> {
    let place = prop::array::uniform3((-20_i32..=20).prop_map(|n| f64::from(n) / 2.0));
    let quarter = (0_i32..4).prop_map(|n| f64::from(n) * 90.0);
    let turn = prop::array::uniform3(prop_oneof![3 => quarter, 1 => -180.0..180.0]);
    (primitive(), place, turn)
}

fn scene(parts: &[(Value, [f64; 3], [f64; 3])]) -> Vec<Value> {
    let mut features = Vec::new();
    for (i, (shape, translate, rotate)) in parts.iter().enumerate() {
        let mut shape = shape.clone();
        shape["id"] = format!("p{i}").into();
        features.push(shape);
        features.push(json!({
            "id": format!("t{i}"), "type": "transform", "input": format!("p{i}"),
            "translate": translate, "rotate": rotate
        }));
    }
    features
}

fn second(features: &Value, root: &str) -> Document {
    let text = json!({
        "format": "pocketcad", "version": 2, "requires": ["rims"], "features": features, "root": root
    });
    Document::parse(&text.to_string()).unwrap_or_else(|e| panic!("{e:?}"))
}

#[test]
fn the_step_at_fault_is_named() {
    let rim = |id: &str, input: &str, at: &str, d: f64| json!({ "id": id, "type": "bevel", "input": input, "at": at, "d": d });
    let block = json!({ "id": "box", "type": "box", "x": 20, "y": 20, "z": 10 });
    let mut evaluator = Evaluator::new(ManifoldKernel);
    let mut faults = |a: Value, b: Value| {
        let result = evaluator.evaluate(&second(&json!([block, a, b]), "b"));
        let problems = result.problems.into_iter().map(|p| (p.code, p.feature.expect("a feature")));
        (problems.collect::<Vec<_>>(), result.blocked)
    };
    let (rim_fault, lost) = (ErrorCode::Rim, ErrorCode::BrokenRef);
    // Each fits alone, but not both.
    let (a, b) = (rim("a", "box", "top", 6.0), rim("b", "a", "bottom", 6.0));
    assert_eq!(faults(a, b.clone()), (vec![(rim_fault, "b".into())], vec![]));
    assert_eq!(faults(rim("a", "box", "top", 10.0), b), (vec![(rim_fault, "a".into())], vec!["b".into()]));
    // Lost names come before sizes.
    let mut wrong = rim("b", "a", "bottom", 1.0);
    wrong["sides"] = json!(["z"]);
    assert_eq!(faults(rim("a", "box", "top", 99.0), wrong), (vec![(lost, "b".into())], vec![]));
}

#[test]
fn an_edit_of_a_rim_is_seen() {
    let mut evaluator = Evaluator::new(ManifoldKernel);
    let mut volume = |sides: Value, d: f64| {
        let features = json!([
            { "id": "box", "type": "box", "x": 30, "y": 20, "z": 10 },
            { "id": "b", "type": "bevel", "input": "box", "at": "top", "d": d, "sides": sides }
        ]);
        evaluator.evaluate(&second(&features, "b")).solid.expect("a solid").volume
    };
    for (sides, d, taken) in
        [(json!(["x+"]), 1.0, 10.0), (json!(["y+"]), 1.0, 15.0), (json!(["y+"]), 2.0, 60.0)]
    {
        let got = volume(sides, d);
        assert!((got - (6000.0 - taken)).abs() < 1e-9, "{got}");
    }
}

proptest! {
    #![proptest_config(ProptestConfig { failure_persistence: None, ..Default::default() })]

    #[test]
    fn booleans_add_up(a in placed(), b in placed()) {
        let mut features = scene(&[a, b]);
        for (id, op, inputs) in [
            ("u", "union", ["t0", "t1"]),
            ("i", "intersect", ["t0", "t1"]),
            ("ab", "subtract", ["t0", "t1"]),
            ("ba", "subtract", ["t1", "t0"]),
        ] {
            features.push(json!({ "id": id, "type": op, "inputs": inputs }));
        }
        let all = json!(features);
        let v = |id| volume(&all, id);
        let (a, b, both) = (v("t0"), v("t1"), v("i"));
        let near = |x: f64, y: f64| (x - y).abs() <= 1e-6 * (a + b);
        prop_assert!(near(v("p0"), a) && near(v("p1"), b), "moving changed a volume");
        prop_assert!(near(v("u"), a + b - both), "union {} from {a} + {b} - {both}", v("u"));
        prop_assert!(near(v("ab"), a - both), "a - b is {}, a {a}, both {both}", v("ab"));
        prop_assert!(near(v("ba"), b - both), "b - a is {}, b {b}, both {both}", v("ba"));
    }

    #[test]
    fn chains_of_booleans_stay_closed(parts in prop::collection::vec(placed(), 3..6)) {
        let mut features = scene(&parts);
        let ids = |r: std::ops::Range<usize>| r.map(|i| format!("t{i}")).collect::<Vec<_>>();
        features.push(json!({ "id": "u", "type": "union", "inputs": ids(0..parts.len() - 1) }));
        let last = format!("t{}", parts.len() - 1);
        features.push(json!({ "id": "s", "type": "subtract", "inputs": ["u", last] }));
        features.push(json!({ "id": "i", "type": "intersect", "inputs": ["u", last] }));
        let all = json!(features);
        let (u, s, i) = (volume(&all, "u"), volume(&all, "s"), volume(&all, "i"));
        prop_assert!((u - s - i).abs() <= 1e-6 * u, "{u} is not {s} + {i}");
    }

    /// Any valid document gives a solid or a message, whatever its scale.
    #[test]
    fn extreme_sizes_never_panic(e in prop::array::uniform4(-300_i32..300), far in -300_i32..300) {
        let size = |i: usize| 10_f64.powi(e[i]);
        let all = json!([
            { "id": "a", "type": "box", "x": size(0), "y": size(1), "z": size(2) },
            { "id": "s", "type": "sphere", "r": size(3), "segments": 7 },
            { "id": "t", "type": "transform", "input": "s", "translate": [10_f64.powi(far), 0, 0], "rotate": [10, 20, 30] },
            { "id": "u", "type": "subtract", "inputs": ["a", "t"] }
        ]);
        let result = evaluate(&all, "u");
        prop_assert!(result.solid.is_some() || !result.problems.is_empty());
    }
}
