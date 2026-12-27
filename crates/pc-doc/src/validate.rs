use std::collections::HashSet;

use pc_geom::{Vec2, Vec3, polygon};
use serde_json::{Map, Value};

use crate::sketch::read_sketch;
use crate::{BooleanOp, Diagnostic, ErrorCode, Feature, FeatureType, Shape};

pub const MIN_SEGMENTS: u32 = 3;
pub const MAX_SEGMENTS: u32 = 1024;

pub(crate) type Object = Map<String, Value>;

/// Short text for a bad value, safe to put in a message.
pub(crate) fn show(value: Option<&Value>) -> String {
    let Some(value) = value else {
        return "missing".into();
    };
    let text = value.to_string();
    if text.chars().count() > 40 { text.chars().take(37).chain("...".chars()).collect() } else { text }
}

#[derive(Clone, Copy, PartialEq)]
enum Version {
    One,
    /// With or without "sketch" in `requires`.
    Two {
        sketch: bool,
    },
}

/// Reads the fields of one feature and collects every problem on the way.
struct Fields<'a> {
    id: Option<&'a str>,
    object: &'a Object,
    /// Ids of the features before this one.
    earlier: &'a HashSet<&'a str>,
    /// Those of them that are sketches.
    sketches: &'a HashSet<&'a str>,
    version: Version,
    all: &'a HashSet<&'a str>,
    problems: Vec<String>,
}

impl Fields<'_> {
    fn problem(&mut self, message: String) {
        self.problems.push(message);
    }

    fn number(&mut self, name: &str, value: Option<&Value>) -> Option<f64> {
        // The JSON reader has already refused numbers beyond the range of a double.
        let number = value.and_then(Value::as_f64).filter(|n| n.is_finite());
        if number.is_none() {
            self.problem(match value {
                None => format!("{name} is missing"),
                Some(_) => format!("{name} must be a number, not {}", show(value)),
            });
        }
        number
    }

    fn size(&mut self, field: &str) -> Option<f64> {
        let n = self.number(&format!("\"{field}\""), self.object.get(field))?;
        if n > 0.0 {
            return Some(n);
        }
        self.problem(format!("\"{field}\" must be greater than 0, not {n}"));
        None
    }

    /// A height of a pad: 0 or more.
    fn height(&mut self, field: &str, value: Option<&Value>) -> Option<f64> {
        let n = self.number(&format!("\"{field}\""), value)?;
        if n >= 0.0 {
            return Some(n);
        }
        self.problem(format!("\"{field}\" must not be negative, it is {n}"));
        None
    }

    fn segments(&mut self) -> Option<u32> {
        let n = self.number("\"segments\"", self.object.get("segments"))?;
        if n.fract() == 0.0 && (f64::from(MIN_SEGMENTS)..=f64::from(MAX_SEGMENTS)).contains(&n) {
            return Some(n as u32);
        }
        self.problem(format!(
            "\"segments\" must be a whole number from {MIN_SEGMENTS} to {MAX_SEGMENTS}, not {n}"
        ));
        None
    }

    fn vec3(&mut self, field: &str) -> Option<Vec3> {
        let Some([x, y, z]) = self.object.get(field).and_then(Value::as_array).map(Vec::as_slice) else {
            self.problem(format!("\"{field}\" must be a list of 3 numbers"));
            return None;
        };
        let x = self.number(&format!("\"{field}\" x"), Some(x));
        let y = self.number(&format!("\"{field}\" y"), Some(y));
        let z = self.number(&format!("\"{field}\" z"), Some(z));
        Some([x?, y?, z?])
    }

    fn points(&mut self) -> Option<Vec<Vec2>> {
        let Some(list) = self.object.get("points").and_then(Value::as_array) else {
            self.problem("\"points\" must be a list of [x, y] pairs".into());
            return None;
        };
        let mut points = Vec::with_capacity(list.len());
        for (i, p) in list.iter().enumerate() {
            let Some([x, y]) = p.as_array().map(Vec::as_slice) else {
                self.problem(format!("point {} must be a pair [x, y]", i + 1));
                return None;
            };
            let name = format!("point {}", i + 1);
            points.push([self.number(&name, Some(x))?, self.number(&name, Some(y))?]);
        }
        match polygon::check_simple(&points) {
            Ok(()) => Some(points),
            Err(e) => {
                self.problem(e);
                None
            }
        }
    }

    /// The id of an earlier feature: a sketch when `sketch` is set, otherwise a solid.
    fn input(&mut self, field: &str, value: Option<&Value>, sketch: bool) -> Option<String> {
        let Some(Value::String(input)) = value else {
            self.problem(match value {
                None => format!("\"{field}\" is missing"),
                Some(_) => format!("\"{field}\" must name a feature, not {}", show(value)),
            });
            return None;
        };
        if self.earlier.contains(input.as_str()) {
            if self.sketches.contains(input.as_str()) == sketch {
                return Some(input.clone());
            }
            let (is, needed) = if sketch { ("not a sketch", "sketch") } else { ("a sketch", "solid") };
            self.problem(format!("input {} is {is}; a {needed} is needed", show(value)));
            return None;
        }
        let input_text = show(value);
        self.problem(if self.id == Some(input) {
            format!("input {input_text} is the feature itself")
        } else if self.all.contains(input.as_str()) {
            format!("input {input_text} comes later in the list; inputs must come earlier")
        } else {
            format!("input {input_text} does not exist")
        });
        None
    }

    fn inputs(&mut self) -> Option<Vec<String>> {
        let Some(list) = self.object.get("inputs").and_then(Value::as_array) else {
            self.problem("\"inputs\" must be a list of feature ids".into());
            return None;
        };
        if list.is_empty() {
            self.problem("\"inputs\" is empty; at least one feature is needed".into());
            return None;
        }
        let mut inputs = Vec::with_capacity(list.len());
        for (i, value) in list.iter().enumerate() {
            if list[..i].contains(value) {
                self.problem(format!("input {} is listed more than once", show(Some(value))));
            } else {
                inputs.extend(self.input("inputs", Some(value), false));
            }
        }
        (inputs.len() == list.len()).then_some(inputs)
    }

    fn shape(&mut self) -> Option<Shape> {
        let name = self.object.get("type");
        let known = name.and_then(Value::as_str).and_then(FeatureType::from_name);
        let new = matches!(known, Some(FeatureType::Sketch | FeatureType::Pad));
        if new && self.version == (Version::Two { sketch: false }) {
            self.problem(format!("{} needs \"sketch\" in \"requires\" of the document", show(name)));
        }
        let Some(kind) = known.filter(|_| !new || self.version != Version::One) else {
            self.problem(match name {
                None => "\"type\" is missing".into(),
                Some(_) => format!("unknown feature type {}", show(name)),
            });
            return None;
        };
        // Every field is read before any `?`, so that all problems are reported at once.
        Some(match kind {
            FeatureType::Box => {
                let (x, y, z) = (self.size("x"), self.size("y"), self.size("z"));
                Shape::Box { size: [x?, y?, z?] }
            }
            FeatureType::Cylinder => {
                let (r, h, segments) = (self.size("r"), self.size("h"), self.segments());
                Shape::Cylinder { r: r?, h: h?, segments: segments? }
            }
            FeatureType::Sphere => {
                let (r, segments) = (self.size("r"), self.segments());
                Shape::Sphere { r: r?, segments: segments? }
            }
            FeatureType::Extrude => {
                let (points, h) = (self.points(), self.size("h"));
                Shape::Extrude { points: points?, h: h? }
            }
            FeatureType::Transform => {
                let input = self.input("input", self.object.get("input"), false);
                let (translate, rotate) = (self.vec3("translate"), self.vec3("rotate"));
                Shape::Transform { input: input?, translate: translate?, rotate: rotate? }
            }
            FeatureType::Sketch => {
                let (sketch, problems) = read_sketch(self.object);
                self.problems.extend(problems);
                Shape::Sketch(sketch?)
            }
            FeatureType::Pad => {
                let sketch = self.input("sketch", self.object.get("sketch"), true);
                let h = self.height("h", self.object.get("h"));
                let h2 = self.object.get("h2").map_or(Some(0.0), |v| self.height("h2", Some(v)));
                if h == Some(0.0) && h2 == Some(0.0) {
                    self.problem("\"h\" and \"h2\" are both 0, so the pad has no height".into());
                    return None;
                }
                Shape::Pad { sketch: sketch?, h: h?, h2: h2? }
            }
            FeatureType::Union => Shape::Boolean { op: BooleanOp::Union, inputs: self.inputs()? },
            FeatureType::Subtract => Shape::Boolean { op: BooleanOp::Subtract, inputs: self.inputs()? },
            FeatureType::Intersect => Shape::Boolean { op: BooleanOp::Intersect, inputs: self.inputs()? },
        })
    }
}

pub(crate) fn is_id(id: &str) -> bool {
    (1..=64).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
}

/// The one capability of version 2 this app has.
pub(crate) const SKETCH: &str = "sketch";

/// The names in `requires`. A missing capability is reported before anything else in the file is judged.
fn required(document: &Object) -> Result<Vec<&str>, Diagnostic> {
    let Some(value) = document.get("requires") else {
        return Ok(vec![]);
    };
    let names: Option<Vec<&str>> = value.as_array().and_then(|list| list.iter().map(Value::as_str).collect());
    let names = names.ok_or_else(|| Diagnostic::document("\"requires\" must be a list of names."))?;
    let missing: Vec<String> =
        names.iter().filter(|n| **n != SKETCH).map(|n| show(Some(&Value::from(*n)))).collect();
    if missing.is_empty() {
        return Ok(names);
    }
    let message = format!("This file needs {}, which this app does not have.", missing.join(", "));
    Err(Diagnostic { code: ErrorCode::Unsupported, feature: None, message })
}

/// The features and the root id of a document, or every problem found.
pub(crate) fn validate(value: &Value) -> Result<(Vec<Feature>, String), Vec<Diagnostic>> {
    let stop = |message: String| Err(vec![Diagnostic::document(message)]);
    let Some(document) = value.as_object() else {
        return stop("This is not a pocketcad document: the file must hold a JSON object.".into());
    };
    let format = document.get("format");
    if format.and_then(Value::as_str) != Some("pocketcad") {
        return stop(format!(
            "This is not a pocketcad document: \"format\" is {}, expected \"pocketcad\".",
            show(format)
        ));
    }
    let version = match document.get("version").and_then(Value::as_f64) {
        Some(1.0) => Version::One,
        Some(2.0) => match required(document) {
            Ok(names) => Version::Two { sketch: names.contains(&SKETCH) },
            Err(problem) => return Err(vec![problem]),
        },
        _ => {
            return stop(format!(
                "Unsupported \"version\" {}: this app reads versions 1 and 2.",
                show(document.get("version"))
            ));
        }
    };
    let Some(list) = document.get("features").and_then(Value::as_array) else {
        return stop("\"features\" must be a list.".into());
    };

    let mut out = Vec::new();
    if document.get("name").is_some_and(|n| !n.is_string()) {
        out.push(Diagnostic::document("\"name\" must be text."));
    }
    let all: HashSet<&str> = list.iter().filter_map(|f| f.get("id")?.as_str()).collect();
    let (mut earlier, mut sketches) = (HashSet::new(), HashSet::new());
    let mut features = Vec::with_capacity(list.len());
    for (index, value) in list.iter().enumerate() {
        let Some(object) = value.as_object() else {
            out.push(Diagnostic::document(format!("Feature number {} must be an object.", index + 1)));
            continue;
        };
        let id = object.get("id").and_then(Value::as_str);
        let mut fields = Fields {
            id,
            object,
            earlier: &earlier,
            sketches: &sketches,
            version,
            all: &all,
            problems: Vec::new(),
        };
        if !id.is_some_and(is_id) {
            let shown = show(object.get("id"));
            fields.problem(format!(
                "\"id\" must be 1 to 64 letters, digits, \"_\", \".\" or \"-\", not {shown}"
            ));
        } else if id.is_some_and(|id| earlier.contains(id)) {
            fields.problem("this id is used by more than one feature".into());
        }
        let shape = fields.shape();
        for problem in fields.problems {
            out.push(match id {
                Some(id) => Diagnostic::feature(ErrorCode::Invalid, id, format_args!("{problem}.")),
                None => Diagnostic::document(format!("Feature number {}: {problem}.", index + 1)),
            });
        }
        if let (Some(id), Some(shape)) = (id, shape) {
            features.push(Feature { id: id.into(), shape });
        }
        earlier.extend(id);
        if object.get("type").and_then(Value::as_str) == Some(SKETCH) {
            sketches.extend(id);
        }
    }

    let root = document.get("root");
    match root.and_then(Value::as_str) {
        Some(id) if sketches.contains(id) => {
            out.push(Diagnostic::document(format!(
                "\"root\" names {}, which is a sketch; it must name a solid.",
                show(root)
            )));
        }
        Some(id) if earlier.contains(id) => {
            if out.is_empty() {
                return Ok((features, id.into()));
            }
        }
        _ if root.is_none() => {
            out.push(Diagnostic::document("\"root\" is missing: it must name the feature to show."));
        }
        _ => out.push(Diagnostic::document(format!(
            "\"root\" names {}, which is not a feature in this document.",
            show(root)
        ))),
    }
    Err(out)
}
