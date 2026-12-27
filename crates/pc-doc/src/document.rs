use std::collections::HashSet;

use serde_json::{Map, Value, json};

use crate::validate::{SKETCH, validate};
use crate::{BooleanOp, Diagnostic, Feature, FeatureType, Shape};

/// A valid document. It keeps the JSON it was read from, so unknown fields and the order of
/// fields survive a save. Every edit gives a new, checked document or says why it cannot.
#[derive(Clone, Debug, PartialEq)]
pub struct Document {
    json: Value,
    features: Vec<Feature>,
    root: String,
}

type Edited = Result<Document, Vec<Diagnostic>>;

impl Default for Document {
    fn default() -> Self {
        Self::from_json(json!({
            "format": "pocketcad",
            "version": 1,
            "name": "Untitled",
            "features": [{ "id": "box1", "type": "box", "x": 20, "y": 20, "z": 20 }],
            "root": "box1",
        }))
        .expect("the starting document is valid")
    }
}

impl Document {
    pub fn parse(text: &str) -> Edited {
        match serde_json::from_str(text.trim_start_matches('\u{feff}')) {
            Ok(json) => Self::from_json(json),
            Err(e) => Err(vec![Diagnostic::document(format!("The file is not valid JSON: {e}."))]),
        }
    }

    fn from_json(mut json: Value) -> Edited {
        let (features, root) = validate(&json)?;
        settle_version(&mut json);
        Ok(Self { json, features, root })
    }

    pub fn to_text(&self) -> String {
        format!("{:#}\n", self.json)
    }

    pub fn name(&self) -> &str {
        self.json.get("name").and_then(Value::as_str).unwrap_or_default()
    }

    pub fn features(&self) -> &[Feature] {
        &self.features
    }

    pub fn root(&self) -> &str {
        &self.root
    }

    pub fn position(&self, id: &str) -> Option<usize> {
        self.features.iter().position(|f| f.id == id)
    }

    /// The version it is written as: the lowest that can hold it.
    pub fn version(&self) -> u32 {
        if is_second(self.json.get("version")) { 2 } else { 1 }
    }

    /// Ids of the features built directly on the one at `index`.
    pub fn users(&self, index: usize) -> Vec<&str> {
        let id = &self.features[index].id;
        self.features.iter().filter(|f| f.shape.inputs().contains(id)).map(|f| f.id.as_str()).collect()
    }

    /// The pad that the subtract at `index` cuts with, when the two are what this app shows as one pocket: the pad
    /// stands right before the subtract, and nothing else uses it.
    pub fn pocket(&self, index: usize) -> Option<usize> {
        let Shape::Boolean { op: BooleanOp::Subtract, inputs } = &self.features.get(index)?.shape else {
            return None;
        };
        let pad = index.checked_sub(1)?;
        let tool = &self.features[pad];
        let is_pad = matches!(tool.shape, Shape::Pad { .. });
        let cuts = matches!(&inputs[..], [_, cut] if *cut == tool.id);
        (is_pad && cuts && self.users(pad).len() == 1 && self.root != tool.id).then_some(pad)
    }

    pub(crate) fn free_id(&self, name: &str) -> String {
        let mut ids = (1..).map(|n| format!("{name}{n}"));
        ids.find(|id| self.position(id).is_none()).expect("some number is free")
    }

    pub(crate) fn edited(&self, change: impl FnOnce(&mut Map<String, Value>)) -> Edited {
        let mut json = self.json.clone();
        change(json.as_object_mut().expect("a document is an object"));
        settle_version(&mut json);
        Self::from_json(json)
    }

    pub(crate) fn edited_features(&self, change: impl FnOnce(&mut Vec<Value>)) -> Edited {
        self.edited(|d| change(d["features"].as_array_mut().expect("features is a list")))
    }

    pub fn with_name(&self, name: &str) -> Edited {
        self.edited(|d| {
            d.insert("name".into(), name.into());
        })
    }

    pub fn with_root(&self, id: &str) -> Edited {
        self.edited(|d| {
            d.insert("root".into(), id.into());
        })
    }

    /// Replaces one field of the feature at `index`.
    pub fn with_field(&self, index: usize, field: &str, value: Value) -> Edited {
        self.edited_features(|f| f[index][field] = value)
    }

    /// Replaces one number. `field` is its path in the feature, such as `["translate", "0"]`.
    pub fn with_number(&self, index: usize, field: &[&str], number: f64) -> Edited {
        self.edited_features(|f| {
            let pointer: String = field.iter().flat_map(|key| ["/", key]).collect();
            match f[index].pointer_mut(&pointer) {
                Some(slot) => *slot = number_to_json(number),
                // A field that was left out because it has its default.
                None => f[index][field[0]] = number_to_json(number),
            }
        })
    }

    /// Adds a feature of version 1 with starting values and makes it the root, so that the new step is what is shown.
    pub fn with_new(&self, kind: FeatureType) -> Edited {
        let name = kind.as_str();
        let id = self.free_id(name);
        let mut feature = match kind {
            FeatureType::Box => json!({ "x": 20, "y": 20, "z": 20 }),
            FeatureType::Cylinder => json!({ "r": 5, "h": 30, "segments": 32 }),
            FeatureType::Sphere => json!({ "r": 10, "segments": 32 }),
            FeatureType::Extrude => json!({
                "points": [[0, 0], [30, 0], [30, 10], [10, 10], [10, 20], [0, 20]],
                "h": 10,
            }),
            FeatureType::Transform => {
                json!({ "input": self.root, "translate": [0, 0, 0], "rotate": [0, 0, 0] })
            }
            _ => json!({ "inputs": self.last_two_unused() }),
        };
        let mut object = Map::from_iter([("id".into(), id.clone().into()), ("type".into(), name.into())]);
        object.append(feature.as_object_mut().expect("written as an object"));
        self.edited(|d| {
            d["features"].as_array_mut().expect("features is a list").push(object.into());
            d.insert("root".into(), id.into());
        })
    }

    fn last_two_unused(&self) -> Vec<&str> {
        let used: HashSet<&String> = self.features.iter().flat_map(|f| f.shape.inputs()).collect();
        let free: Vec<&str> = self
            .features
            .iter()
            .filter(|f| f.shape.is_solid() && !used.contains(&f.id))
            .map(|f| f.id.as_str())
            .collect();
        // The last solid cannot be used by an earlier one, so there is always at least one.
        free[free.len().saturating_sub(2)..].to_vec()
    }

    /// Whether the feature at `index` can go: nothing is built on it, and another solid is left to be the result.
    /// For a pocket that means both of its features.
    pub fn can_remove(&self, index: usize) -> bool {
        let first = self.pocket(index).unwrap_or(index);
        let left = |(i, f): (usize, &Feature)| !(first..=index).contains(&i) && f.shape.is_solid();
        self.users(index).is_empty() && self.features.iter().enumerate().any(left)
    }

    /// Removes the feature at `index`, and the pad of a pocket with it. When it was the result, what it was built
    /// on takes its place, or else the nearest solid. Changes nothing when it cannot go.
    pub fn without(&self, index: usize) -> Edited {
        if !self.can_remove(index) {
            return Ok(self.clone());
        }
        let first = self.pocket(index).unwrap_or(index);
        let gone = &self.features[index];
        let solid = |i: &usize| self.features[*i].shape.is_solid();
        let input = gone.shape.inputs().iter().filter_map(|id| self.position(id)).find(solid);
        let next = input.or_else(|| (0..first).rev().chain(index + 1..self.features.len()).find(solid));
        self.edited(|d| {
            d["features"].as_array_mut().expect("features is a list").drain(first..=index);
            if let (true, Some(next)) = (gone.id == self.root, next) {
                d.insert("root".into(), self.features[next].id.clone().into());
            }
        })
    }

    /// Removes the last feature. Nothing can depend on it, because inputs only name earlier features. The only
    /// solid cannot be removed: a document without a root is not valid.
    pub fn without_last(&self) -> Edited {
        self.without(self.features.len() - 1)
    }
}

fn is_second(version: Option<&Value>) -> bool {
    version.and_then(Value::as_f64) == Some(2.0)
}

/// Makes the version the lowest that can hold the document, and `requires` what it needs. Fields that mean
/// something only in version 2 keep a version 2 document there.
fn settle_version(json: &mut Value) {
    let Some(document) = json.as_object_mut() else {
        return;
    };
    let features = document.get("features").and_then(Value::as_array);
    let has = |test: &dyn Fn(&Value) -> bool| features.is_some_and(|list| list.iter().any(test));
    let sketches = has(&|f| matches!(f["type"].as_str(), Some("sketch" | "pad")));
    let labels = has(&|f| f.get("label").is_some());
    if !is_second(document.get("version")) {
        if sketches {
            document.insert("version".into(), 2.into());
            // In version 1 this name meant nothing.
            document.insert("requires".into(), json!([SKETCH]));
        }
        return;
    }
    let listed = document.get("requires").and_then(Value::as_array).cloned().unwrap_or_default();
    if sketches {
        if !listed.iter().any(|name| name == SKETCH) {
            let names: Vec<Value> = listed.into_iter().chain([SKETCH.into()]).collect();
            document.insert("requires".into(), names.into());
        }
    } else if labels || document.contains_key("ext") || document.contains_key("params") {
        // Without sketches nothing this app can read needs a capability.
        if !listed.is_empty() {
            document.insert("requires".into(), json!([]));
        }
    } else {
        document.shift_remove("requires");
        document.insert("version".into(), 1.into());
    }
}

/// Whole numbers are written without ".0", the way people write them.
pub fn number_to_json(number: f64) -> Value {
    if number.fract() == 0.0 && number.abs() < 9e15 && !(number == 0.0 && number.is_sign_negative()) {
        (number as i64).into()
    } else {
        number.into()
    }
}
