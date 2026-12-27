use std::collections::HashSet;

use serde_json::{Map, Value, json};

use crate::validate::validate;
use crate::{Diagnostic, Feature, FeatureType};

/// A valid version 1 document. It keeps the JSON it was read from, so unknown fields and the order of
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

    fn from_json(json: Value) -> Edited {
        let (features, root) = validate(&json)?;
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

    fn edited(&self, change: impl FnOnce(&mut Map<String, Value>)) -> Edited {
        let mut json = self.json.clone();
        change(json.as_object_mut().expect("a document is an object"));
        Self::from_json(json)
    }

    fn edited_features(&self, change: impl FnOnce(&mut Vec<Value>)) -> Edited {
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
            if let Some(slot) = f[index].pointer_mut(&pointer) {
                *slot = number_to_json(number);
            }
        })
    }

    /// Adds a feature with starting values and makes it the root, so that the new step is what is shown.
    pub fn with_new(&self, kind: FeatureType) -> Edited {
        let name = kind.as_str();
        let id = (1..)
            .map(|n| format!("{name}{n}"))
            .find(|id| self.position(id).is_none())
            .expect("some number is free");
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
        let free: Vec<&str> =
            self.features.iter().filter(|f| !used.contains(&f.id)).map(|f| f.id.as_str()).collect();
        // The last feature cannot be used by an earlier one, so there is always at least one.
        free[free.len().saturating_sub(2)..].to_vec()
    }

    /// Removes the last feature. Nothing can depend on it, because inputs only name earlier features. The
    /// only feature left cannot be removed: a document without a root is not valid.
    pub fn without_last(&self) -> Edited {
        let [rest @ .., last] = &self.features[..] else {
            return Ok(self.clone());
        };
        let Some(before) = rest.last() else {
            return Ok(self.clone());
        };
        self.edited(|d| {
            d["features"].as_array_mut().expect("features is a list").pop();
            if last.id == self.root {
                d.insert("root".into(), before.id.clone().into());
            }
        })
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
