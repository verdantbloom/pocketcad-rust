use pc_doc::{BooleanOp, Document, ErrorCode, FeatureType, Shape};
use proptest::prelude::*;
use serde_json::{Value, json};

fn document(features: Value, root: &str) -> String {
    json!({ "format": "pocketcad", "version": 1, "name": "t", "features": features, "root": root })
        .to_string()
}

/// All messages of a document that must be refused, one per line.
fn refused(text: &str) -> String {
    let problems = Document::parse(text).expect_err("must be refused");
    assert!(!problems.is_empty());
    assert!(problems.iter().all(|p| p.code == ErrorCode::Invalid));
    problems.iter().map(|p| p.message.as_str()).collect::<Vec<_>>().join("\n")
}

#[test]
fn every_problem_is_reported_with_its_feature() {
    let text = document(
        json!([
            { "id": "a", "type": "box", "x": 0, "y": "2", "z": -1 },
            { "id": "b c", "type": "sphere", "r": 1, "segments": 2 },
            { "id": "u", "type": "union", "inputs": ["a", "a", "u", "later", "none", 5] },
            { "id": "later", "type": "transform", "input": "a", "translate": [0, 0], "rotate": [0, null, 0] },
            { "type": "box", "x": 1, "y": 1, "z": 1 },
            7
        ]),
        "gone",
    );
    let said = refused(&text);
    for part in [
        r#"Feature "a": "x" must be greater than 0, not 0"#,
        r#"Feature "a": "y" must be a number, not "2""#,
        r#"Feature "a": "z" must be greater than 0, not -1"#,
        r#"Feature "b c": "id" must be"#,
        r#"Feature "b c": "segments" must be a whole number from 3 to 1024, not 2"#,
        r#"Feature "u": input "a" is listed more than once"#,
        r#"Feature "u": input "u" is the feature itself"#,
        r#"Feature "u": input "later" comes later"#,
        r#"Feature "u": input "none" does not exist"#,
        r#"Feature "u": "inputs" must name a feature, not 5"#,
        r#"Feature "later": "translate" must be a list of 3 numbers"#,
        r#"Feature "later": "rotate" y must be a number, not null"#,
        r#"Feature number 5: "id" must be"#,
        "Feature number 6 must be an object",
        r#""root" names "gone""#,
    ] {
        assert!(said.contains(part), "missing: {part}\nsaid:\n{said}");
    }
}

#[test]
fn files_that_are_not_documents_are_refused() {
    for (text, part) in [
        ("", "not valid JSON"),
        ("{", "not valid JSON"),
        ("[]", "must hold a JSON object"),
        ("{}", r#""format" is missing"#),
        (r#"{"format":"pocketcad"}"#, r#"Unsupported "version" missing"#),
        (r#"{"format":"pocketcad","version":"1"}"#, r#"Unsupported "version" "1""#),
        (r#"{"format":"pocketcad","version":3}"#, r#"Unsupported "version" 3"#),
        (r#"{"format":"pocketcad","version":2}"#, r#""features" must be a list"#),
        (r#"{"format":"pocketcad","version":1}"#, r#""features" must be a list"#),
        (r#"{"format":"pocketcad","version":1,"features":[]}"#, r#""root" is missing"#),
        (r#"{"format":"pocketcad","version":1,"features":[],"root":1e999}"#, "not valid JSON"),
    ] {
        let said = refused(text);
        assert!(said.contains(part), "{text}: {said}");
    }
    // Deep nesting must not overflow the stack.
    refused(&"[".repeat(100_000));
}

#[test]
fn a_byte_order_mark_and_whole_floats_are_accepted() {
    let text = document(json!([{ "id": "c", "type": "cylinder", "r": 1, "h": 1, "segments": 8.0 }]), "c");
    let doc = Document::parse(&format!("\u{feff}{text}")).expect("valid");
    assert_eq!(doc.features()[0].shape, Shape::Cylinder { r: 1.0, h: 1.0, segments: 8 });
}

#[test]
fn unknown_fields_and_field_order_survive_edits() {
    let text = r#"{"zeta":{"b":1,"a":[1e-7]},"version":1,"root":"m","format":"pocketcad","features":[
        {"note":"keep","z":3,"type":"box","id":"a","y":2,"x":1},
        {"id":"m","translate":[1,2,3],"input":"a","type":"transform","rotate":[0,0,0],"by":null}]}"#;
    let doc = Document::parse(text).expect("valid");
    let edited = doc.with_number(0, &["x"], 0.1).expect("valid").with_number(1, &["translate", "1"], 5.0);
    let expected: String =
        text.replace(r#""x":1"#, r#""x":0.1"#).replace("[1,2,3]", "[1,5,3]").split_whitespace().collect();
    let got: String = edited.expect("valid").to_text().split_whitespace().collect();
    assert_eq!(got, expected);
}

#[test]
fn a_bad_edit_is_refused_and_named() {
    let doc = Document::default();
    let problems = doc.with_number(0, &["x"], 0.0).expect_err("zero size");
    assert_eq!(problems.len(), 1);
    assert_eq!(problems[0].feature.as_deref(), Some("box1"));
    assert!(doc.with_number(0, &["x"], f64::INFINITY).is_err());
}

#[test]
fn steps_can_be_added_and_removed() {
    let mut doc = Document::default();
    for kind in FeatureType::BASIC {
        doc = doc.with_new(kind).expect("valid");
        let last = doc.features().last().expect("a feature");
        assert_eq!(last.shape.feature_type(), kind);
        assert_eq!(doc.root(), last.id);
    }
    // The two newest loose ends are what a boolean starts from.
    let two = Document::default().with_new(FeatureType::Cylinder).expect("valid");
    let cut = two.with_new(FeatureType::Subtract).expect("valid");
    assert_eq!(
        cut.features()[2].shape,
        Shape::Boolean { op: BooleanOp::Subtract, inputs: vec!["box1".into(), "cylinder1".into()] }
    );
    for _ in 0..20 {
        doc = doc.without(doc.features().len() - 1).expect("valid");
    }
    assert_eq!(doc, Document::default());
}

proptest! {
    #[test]
    fn numbers_read_back_to_the_same_double(bits in any::<u64>()) {
        let x = f64::from_bits(bits).abs();
        prop_assume!(x.is_finite() && x > 0.0);
        let doc = Document::default().with_number(0, &["x"], x).expect("valid");
        let again = Document::parse(&doc.to_text()).expect("valid");
        let Shape::Box { size } = again.features()[0].shape else { panic!("a box") };
        prop_assert_eq!(size[0].to_bits(), x.to_bits());
        prop_assert_eq!(again.to_text(), doc.to_text());
    }

    #[test]
    fn nonsense_never_panics(text in r#"[\[\]{}",:a-z0-9 .-]{0,60}"#) {
        let _ = Document::parse(&text);
    }
}
