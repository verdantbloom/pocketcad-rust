use std::collections::HashSet;

use serde_json::{Map, Value, json};

use crate::feature::{RIMS, SKETCH};
use crate::validate::validate;
use crate::{BooleanOp, Cut, Diagnostic, Edges, Feature, FeatureType, Place, Shape};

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

    /// The prism under the feature at `index`, and the rounds and bevels on it up to that feature, in order. None
    /// when the feature is no prism.
    pub fn chain(&self, index: usize) -> Option<(usize, Vec<usize>)> {
        let mut rims = vec![];
        let mut at = index;
        while let Shape::Rim(rim) = &self.features.get(at)?.shape {
            rims.insert(0, at);
            at = self.position(&rim.input)?;
        }
        self.features[at].shape.is_prism().then_some((at, rims))
    }

    /// The pad that the subtract at `index` cuts with, when they are what this app shows as one pocket: the pad and
    /// the rounds and bevels on it stand right before the subtract, and nothing else uses any of them.
    pub fn pocket(&self, index: usize) -> Option<usize> {
        let Shape::Boolean { op: BooleanOp::Subtract, inputs } = &self.features.get(index)?.shape else {
            return None;
        };
        let tip = index.checked_sub(1)?;
        let (pad, rims) = self.chain(tip)?;
        let is_pad = matches!(self.features[pad].shape, Shape::Pad { .. });
        let cuts = matches!(&inputs[..], [_, cut] if *cut == self.features[tip].id);
        let alone = |i: usize| self.users(i).len() == 1 && self.root != self.features[i].id;
        (is_pad && cuts && pad + rims.len() == tip && (pad..index).all(alone)).then_some(pad)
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

    /// Puts a round or bevel on the prism at `index`, right after it. Everything built on the prism is now built on
    /// the new feature, so a boolean with it stays last.
    pub fn with_rim(&self, index: usize, at: Place, cut: Cut, edges: &Edges) -> Edited {
        let input = &self.features[index].id;
        let (kind, mut fields) = match cut {
            Cut::Round { r, segments } => {
                (FeatureType::Round, json!({ "r": number_to_json(r), "segments": segments }))
            }
            Cut::Bevel { d, d2 } if d == d2 => (FeatureType::Bevel, json!({ "d": number_to_json(d) })),
            Cut::Bevel { d, d2 } => {
                (FeatureType::Bevel, json!({ "d": number_to_json(d), "d2": number_to_json(d2) }))
            }
        };
        let id = self.free_id(kind.as_str());
        let mut new = json!({ "id": id, "type": kind.as_str(), "input": input, "at": at.as_str() });
        let object = new.as_object_mut().expect("written as an object");
        object.append(fields.as_object_mut().expect("written as an object"));
        write_edges(object, edges);
        self.edited(|d| {
            let features = d["features"].as_array_mut().expect("features is a list");
            for f in features.iter_mut() {
                rename_input(f, input, &id);
            }
            features.insert(index + 1, new);
            if self.root == *input {
                d.insert("root".into(), id.into());
            }
        })
    }

    /// Lets the round or bevel at `index` take other edges.
    pub fn with_edges(&self, index: usize, edges: &Edges) -> Edited {
        self.edited_features(|f| {
            write_edges(f[index].as_object_mut().expect("a feature is an object"), edges)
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
    /// For a pocket that means all its features. A round or bevel can go from under others.
    pub fn can_remove(&self, index: usize) -> bool {
        if let Shape::Rim(rim) = &self.features[index].shape {
            // A boolean of the prism with and without it would be left with the same input twice.
            let both = [&self.features[index].id, &rim.input];
            return !self.features.iter().any(|f| both.iter().all(|id| f.shape.inputs().contains(id)));
        }
        let first = self.pocket(index).unwrap_or(index);
        let left = |(i, f): (usize, &Feature)| !(first..=index).contains(&i) && f.shape.is_solid();
        self.users(index).is_empty() && self.features.iter().enumerate().any(left)
    }

    /// Removes the feature at `index`, and the pad of a pocket with it. When it was the result, what it was built
    /// on takes its place, or else the nearest solid. What is built on a round or bevel is then built on its input.
    /// Changes nothing when it cannot go.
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
            let features = d["features"].as_array_mut().expect("features is a list");
            if let Shape::Rim(rim) = &gone.shape {
                for f in features.iter_mut() {
                    rename_input(f, &gone.id, &rim.input);
                }
            }
            features.drain(first..=index);
            if let (true, Some(next)) = (gone.id == self.root, next) {
                d.insert("root".into(), self.features[next].id.clone().into());
            }
        })
    }
}

/// Lets a feature that is built on `from` be built on `to` instead. Unknown fields stay as they are.
fn rename_input(feature: &mut Value, from: &str, to: &str) {
    let fields = match feature["type"].as_str().and_then(FeatureType::from_name) {
        Some(FeatureType::Transform | FeatureType::Round | FeatureType::Bevel) => "input",
        Some(FeatureType::Union | FeatureType::Subtract | FeatureType::Intersect) => "inputs",
        _ => return,
    };
    match &mut feature[fields] {
        Value::Array(list) => list.iter_mut().filter(|v| **v == *from).for_each(|v| *v = to.into()),
        input if *input == *from => *input = to.into(),
        _ => {}
    }
}

fn write_edges(feature: &mut Map<String, Value>, edges: &Edges) {
    let (field, other) = match edges {
        Edges::Sides(_) => ("sides", "loops"),
        _ => ("loops", "sides"),
    };
    feature.shift_remove(other);
    if edges.names().is_empty() {
        feature.shift_remove(field);
    } else {
        feature.insert(field.into(), edges.names().into());
    }
}

fn is_second(version: Option<&Value>) -> bool {
    version.and_then(Value::as_f64) == Some(2.0)
}

/// Makes the version the lowest that can hold the document, and `requires` exactly what it needs. Fields that mean
/// something only in version 2 keep a version 2 document there.
fn settle_version(json: &mut Value) {
    let Some(document) = json.as_object_mut() else {
        return;
    };
    let features = document.get("features").and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
    let kinds = features.iter().filter_map(|f| FeatureType::from_name(f["type"].as_str()?));
    let needed: HashSet<&str> = kinds.filter_map(FeatureType::capability).collect();
    let labels = features.iter().any(|f| f.get("label").is_some());
    let second = is_second(document.get("version"));
    if needed.is_empty() {
        if second && !labels && !document.contains_key("ext") && !document.contains_key("params") {
            document.shift_remove("requires");
            document.insert("version".into(), 1.into());
        } else if second && document.get("requires").and_then(Value::as_array).is_some_and(|l| !l.is_empty())
        {
            document.insert("requires".into(), json!([]));
        }
        return;
    }
    // In version 1 this name meant nothing.
    let listed = if second { document.get("requires").and_then(Value::as_array).cloned() } else { None };
    let mut names: Vec<Value> = Vec::new();
    for name in listed.into_iter().flatten().chain([SKETCH.into(), RIMS.into()]) {
        if name.as_str().is_some_and(|n| needed.contains(n)) && !names.contains(&name) {
            names.push(name);
        }
    }
    document.insert("version".into(), 2.into());
    document.insert("requires".into(), names.into());
}

/// Whole numbers are written without ".0", the way people write them.
pub fn number_to_json(number: f64) -> Value {
    if number.fract() == 0.0 && number.abs() < 9e15 && !(number == 0.0 && number.is_sign_negative()) {
        (number as i64).into()
    } else {
        number.into()
    }
}
