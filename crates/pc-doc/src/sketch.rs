//! Sketches in a document: reading them, and changing them with the solver.

use std::collections::{HashMap, HashSet};
use std::fmt;

use pc_geom::Vec2;
use pc_sketch::{
    Constraint, ConstraintType, CornerCut, CornerFault, Drag, Entity, EntityKind, Failure, Plane, Sketch,
    ValueRule, plan_corner, solve,
};
use serde_json::{Map, Value, json};

use crate::validate::{MAX_SEGMENTS, Object, is_id, show};
use crate::{BooleanOp, Diagnostic, Document, ErrorCode, Shape, number_to_json};

/// Collects the problems of one sketch.
#[derive(Default)]
struct Problems(Vec<String>);

impl Problems {
    /// Notes the problem of an item, and gives nothing.
    fn add<T>(&mut self, id: &str, what: impl fmt::Display) -> Option<T> {
        self.0.push(format!("\"{id}\": {what}"));
        None
    }

    fn number(&mut self, id: &str, object: &Object, field: &str) -> Option<f64> {
        let value = object.get(field);
        match value.and_then(Value::as_f64).filter(|n| n.is_finite()) {
            Some(n) => Some(n),
            None if value.is_none() => self.add(id, format_args!("\"{field}\" is missing")),
            None => self.add(id, format_args!("\"{field}\" must be a number, not {}", show(value))),
        }
    }

    fn segments(&mut self, id: &str, object: &Object, least: u32) -> Option<u32> {
        let n = self.number(id, object, "segments")?;
        if n.fract() == 0.0 && (f64::from(least)..=f64::from(MAX_SEGMENTS)).contains(&n) {
            return Some(n as u32);
        }
        let range = format!("must be a whole number from {least} to {MAX_SEGMENTS}, not {n}");
        self.add(id, format_args!("\"segments\" {range}"))
    }

    fn flag(&mut self, id: &str, object: &Object, field: &str, default: bool) -> bool {
        match object.get(field) {
            None => default,
            Some(Value::Bool(b)) => *b,
            other => {
                let given = show(other);
                self.add::<()>(id, format_args!("\"{field}\" must be true or false, not {given}"));
                default
            }
        }
    }

    /// The items of a list with their ids, which are checked against `seen`.
    fn items<'a>(
        &mut self,
        list: &'a [Value],
        what: &str,
        seen: &mut HashSet<&'a str>,
    ) -> Vec<(&'a str, &'a Object)> {
        let mut out = Vec::with_capacity(list.len());
        for (i, value) in list.iter().enumerate() {
            let id = value.get("id");
            match (value.as_object(), id.and_then(Value::as_str)) {
                (Some(object), Some(id)) if is_id(id) => {
                    if !seen.insert(id) {
                        self.add::<()>(id, "this id is used more than once in the sketch");
                    }
                    out.push((id, object));
                }
                _ => self.0.push(format!("{what} number {} needs a valid \"id\", not {}", i + 1, show(id))),
            }
        }
        out
    }
}

/// The entities of a sketch while they are read: their JSON, and where each id is.
struct Items<'a> {
    list: Vec<(&'a str, &'a Object)>,
    position: HashMap<&'a str, usize>,
}

impl Items<'_> {
    /// The point that a field of an entity names.
    fn point(&self, p: &mut Problems, id: &str, object: &Object, field: &str) -> Option<usize> {
        let name = object.get(field);
        let found = name.and_then(Value::as_str).and_then(|n| self.position.get(n)).copied();
        found
            .filter(|&i| self.list[i].1.get("type").and_then(Value::as_str) == Some("point"))
            .or_else(|| p.add(id, format_args!("\"{field}\" must name a point here, not {}", show(name))))
    }

    /// Every field is read before any `?`, so that all problems are reported at once.
    fn entity(&self, p: &mut Problems, id: &str, object: &Object) -> Option<EntityKind> {
        let name = object.get("type");
        match name.and_then(Value::as_str) {
            Some("point") => {
                let (x, y) = (p.number(id, object, "x"), p.number(id, object, "y"));
                Some(EntityKind::Point { at: [x?, y?] })
            }
            Some("line") => {
                let (a, b) = (self.point(p, id, object, "a"), self.point(p, id, object, "b"));
                Some(EntityKind::Line { a: a?, b: b? })
            }
            Some("circle") => {
                let center = self.point(p, id, object, "center");
                let (r, segments) = (p.number(id, object, "r"), p.segments(id, object, 3));
                Some(EntityKind::Circle { center: center?, r: r?, segments: segments? })
            }
            Some("arc") => {
                let center = self.point(p, id, object, "center");
                let (start, end) = (self.point(p, id, object, "start"), self.point(p, id, object, "end"));
                let segments = p.segments(id, object, 1);
                Some(EntityKind::Arc { center: center?, start: start?, end: end?, segments: segments? })
            }
            _ => p.add(id, format_args!("unknown entity type {}", show(name))),
        }
    }

    fn constraint(&self, p: &mut Problems, sketch: &Sketch, id: &str, object: &Object) -> Option<Constraint> {
        let Some(name) = object.get("type").and_then(Value::as_str) else {
            return p.add(id, "\"type\" must be the name of a constraint");
        };
        let Some(kind) = ConstraintType::from_name(name) else {
            // Kept as it is, and not judged.
            return Some(Constraint { id: id.into(), kind: None, refs: vec![], value: None, driving: false });
        };
        let Some(list) = object.get("refs").and_then(Value::as_array) else {
            return p.add(id, "\"refs\" must be a list of ids");
        };
        let mut refs = Vec::with_capacity(list.len());
        for name in list {
            let Some(&entity) = name.as_str().and_then(|n| self.position.get(n)) else {
                return p.add(id, format_args!("{} is no entity of this sketch", show(Some(name))));
            };
            if refs.contains(&entity) {
                return p.add(id, format_args!("{} is listed more than once", show(Some(name))));
            }
            refs.push(entity);
        }
        if let Err(e) = sketch.check_refs(kind, &refs) {
            return p.add(id, e);
        }
        let driving = p.flag(id, object, "driving", true);
        let value = match kind.value_rule() {
            ValueRule::None => None,
            _ if !driving => object.get("value").and_then(Value::as_f64),
            rule => {
                let value = p.number(id, object, "value")?;
                if rule == ValueRule::Positive && value <= 0.0 {
                    return p.add(id, format_args!("\"value\" must be greater than 0, not {value}"));
                }
                Some(value)
            }
        };
        Some(Constraint { id: id.into(), kind: Some(kind), refs, value, driving })
    }
}

/// Reads everything but the sizes, which an edit may leave wrong until the solver has run. There is a sketch only
/// when there are no problems.
fn read_structure(object: &Object) -> (Option<Sketch>, Vec<String>) {
    let mut p = Problems::default();
    let name = object.get("plane");
    let plane = name.and_then(Value::as_str).and_then(Plane::from_name);
    if plane.is_none() {
        p.0.push(format!("\"plane\" must be \"XY\", \"XZ\" or \"YZ\", not {}", show(name)));
    }
    let offset = object.get("offset").map_or(Some(0.0), |v| v.as_f64().filter(|n| n.is_finite()));
    if offset.is_none() {
        p.0.push(format!("\"offset\" must be a number, not {}", show(object.get("offset"))));
    }
    let Some(entity_list) = object.get("entities").and_then(Value::as_array) else {
        p.0.push("\"entities\" must be a list".into());
        return (None, p.0);
    };
    let constraint_list = match object.get("constraints") {
        None => &[][..],
        Some(Value::Array(list)) => list,
        Some(_) => {
            p.0.push("\"constraints\" must be a list".into());
            &[]
        }
    };

    let mut seen = HashSet::new();
    let list = p.items(entity_list, "entity", &mut seen);
    let position = list.iter().enumerate().map(|(i, (id, _))| (*id, i)).collect();
    let items = Items { list, position };
    let mut entities = Vec::with_capacity(entity_list.len());
    for (id, object) in &items.list {
        let construction = p.flag(id, object, "construction", false);
        let kind = items.entity(&mut p, id, object);
        entities.extend(kind.map(|kind| Entity { id: (*id).into(), construction, kind }));
    }
    // An id may not be used by an entity and a constraint either.
    let constraint_items = p.items(constraint_list, "constraint", &mut seen);
    let (Some(plane), Some(offset), true) = (plane, offset, entities.len() == entity_list.len()) else {
        return (None, p.0);
    };
    let mut sketch = Sketch { plane, offset, entities, constraints: vec![] };
    for (id, object) in constraint_items {
        let constraint = items.constraint(&mut p, &sketch, id, object);
        sketch.constraints.extend(constraint);
    }
    (p.0.is_empty().then_some(sketch), p.0)
}

/// The sketch in a sketch feature, or everything that is wrong with it, as parts of sentences.
pub fn read_sketch(object: &Map<String, Value>) -> (Option<Sketch>, Vec<String>) {
    let (sketch, mut problems) = read_structure(object);
    if let Some(sketch) = &sketch {
        let sizes = sketch.check_sizes().into_iter();
        problems.extend(sizes.map(|(e, what)| format!("\"{}\": {what}", sketch.entities[e].id)));
    }
    (sketch.filter(|_| problems.is_empty()), problems)
}

/// Why a change to a sketch was not made.
#[derive(Clone, Debug, PartialEq)]
pub enum Refused {
    /// These constraints, by id, cannot all hold.
    Conflicting(Vec<String>),
    /// A line or radius would shrink to nothing.
    Collapsed,
    /// The sketch has this constraint of a type the app does not know, and stays as it is until that is deleted.
    ReadOnly(String),
    Invalid(Vec<Diagnostic>),
}

/// Why a corner was not rounded or bevelled.
#[derive(Clone, Debug, PartialEq)]
pub enum CornerRefused {
    Fault(CornerFault),
    Other(Refused),
}

/// Ids of what a rounded or bevelled corner added.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Corner {
    /// The arc or line in the corner.
    pub curve: String,
    /// The constraints with its sizes: one radius or two distances.
    pub sizes: Vec<String>,
}

/// A sketch while it is changed: its JSON, so that whatever this app does not know is kept.
pub struct SketchDraft<'a>(&'a mut Object);

fn id_of(item: &Value) -> &str {
    item["id"].as_str().unwrap_or_default()
}

/// Ids of the points that an entity refers to.
fn points_of(item: &Value) -> impl Iterator<Item = String> {
    ["a", "b", "center", "start", "end"].iter().filter_map(|f| Some(item.get(f)?.as_str()?.to_owned()))
}

impl<'a> SketchDraft<'a> {
    /// `object` must be a sketch feature that has the right structure.
    pub fn new(object: &'a mut Map<String, Value>) -> Self {
        Self(object)
    }

    fn list(&mut self, name: &str) -> &mut Vec<Value> {
        let list = self.0.entry(name).or_insert_with(|| json!([]));
        list.as_array_mut().expect("the sketch is valid")
    }

    fn add(&mut self, list: &str, prefix: &str, item: Value) -> String {
        let all = [self.list("entities").clone(), self.list("constraints").clone()].concat();
        let taken: HashSet<&str> = all.iter().map(id_of).collect();
        let mut ids = (1..).map(|n| format!("{prefix}{n}"));
        let id = ids.find(|id| !taken.contains(id.as_str())).expect("some number is free");
        let mut object = Map::from_iter([("id".to_owned(), Value::from(id.clone()))]);
        object.extend(item.as_object().expect("written as an object").clone());
        self.list(list).push(object.into());
        id
    }

    fn curve(&mut self, prefix: &str, mut item: Value, construction: bool) -> String {
        if construction {
            item["construction"] = true.into();
        }
        self.add("entities", prefix, item)
    }

    pub fn point(&mut self, [x, y]: Vec2) -> String {
        let item = json!({ "type": "point", "x": number_to_json(x), "y": number_to_json(y) });
        self.add("entities", "p", item)
    }

    pub fn line(&mut self, a: &str, b: &str, construction: bool) -> String {
        self.curve("l", json!({ "type": "line", "a": a, "b": b }), construction)
    }

    pub fn circle(&mut self, center: &str, r: f64, segments: u32, construction: bool) -> String {
        let item =
            json!({ "type": "circle", "center": center, "r": number_to_json(r), "segments": segments });
        self.curve("c", item, construction)
    }

    pub fn arc(&mut self, [center, start, end]: [&str; 3], segments: u32, construction: bool) -> String {
        let item =
            json!({ "type": "arc", "center": center, "start": start, "end": end, "segments": segments });
        self.curve("a", item, construction)
    }

    pub fn constrain(&mut self, kind: ConstraintType, refs: &[&str], value: Option<f64>) -> String {
        let mut item = json!({ "type": kind.as_str(), "refs": refs });
        if let Some(value) = value {
            item["value"] = number_to_json(value);
        }
        self.add("constraints", "k", item)
    }

    /// Adds an entity or constraint that is written already.
    pub fn push(&mut self, list: &str, item: Value) {
        self.list(list).push(item);
    }

    fn item(&mut self, id: &str) -> Option<&mut Value> {
        let list =
            if self.list("entities").iter().any(|e| id_of(e) == id) { "entities" } else { "constraints" };
        self.list(list).iter_mut().find(|item| id_of(item) == id)
    }

    /// Sets a field of an entity or constraint.
    pub fn set(&mut self, id: &str, field: &str, value: Value) {
        if let Some(item) = self.item(id) {
            item[field] = value;
        }
    }

    /// Takes a field away, so that it has its default.
    pub fn unset(&mut self, id: &str, field: &str) {
        if let Some(item) = self.item(id).and_then(Value::as_object_mut) {
            item.shift_remove(field);
        }
    }

    /// Removes entities and constraints, and with them the curves on removed points, the points that only removed
    /// curves used, and the constraints on anything removed. Points held by `fix` stay unless named.
    pub fn remove(&mut self, ids: &[String]) {
        let mut gone: HashSet<String> = ids.iter().cloned().collect();
        let entities = self.list("entities").clone();
        let curves = || entities.iter().filter(|e| e["type"] != "point");
        gone.extend(
            curves()
                .filter(|e| points_of(e).any(|p| gone.contains(&p)))
                .map(|e| id_of(e).into())
                .collect::<Vec<_>>(),
        );
        let (removed, kept): (Vec<&Value>, Vec<&Value>) = curves().partition(|e| gone.contains(id_of(e)));
        let mut needed: HashSet<String> = kept.into_iter().flat_map(points_of).collect();
        let fixes = self.list("constraints").iter().filter(|k| k["type"] == "fix");
        needed.extend(fixes.filter_map(|k| Some(k["refs"][0].as_str()?.to_owned())));
        gone.extend(removed.into_iter().flat_map(points_of).filter(|p| !needed.contains(p)));

        self.list("entities").retain(|e| !gone.contains(id_of(e)));
        self.list("constraints").retain(|k| {
            // The refs of an unknown type mean nothing here.
            let known = k["type"].as_str().and_then(ConstraintType::from_name).is_some();
            let mut refs = k["refs"].as_array().into_iter().flatten().filter_map(Value::as_str);
            !gone.contains(id_of(k)) && !(known && refs.any(|r| gone.contains(r)))
        });
    }

    /// Rounds or bevels the corner of two lines. Changes nothing when that is refused.
    pub fn cut_corner(&mut self, lines: [&str; 2], cut: CornerCut) -> Result<Corner, CornerRefused> {
        use ConstraintType as T;
        let sketch = self.read().map_err(CornerRefused::Other)?;
        let [Some(one), Some(two)] = lines.map(|l| sketch.find(l)) else {
            return Err(CornerRefused::Fault(CornerFault::Corner));
        };
        let plan = plan_corner(&sketch, [one, two], cut).map_err(CornerRefused::Fault)?;
        let id = |entity: usize| sketch.entities[entity].id.as_str();
        let ends = plan.ends.map(id);
        let tips = plan.tips.map(|p| self.point(p));

        // Lengths and middles are those of the full side.
        for (line, at) in lines.into_iter().zip([one, two]) {
            let whole =
                |k: &&Constraint| matches!(k.kind, Some(T::Equal | T::Midpoint)) && k.refs.contains(&at);
            let users: Vec<&str> = sketch.constraints.iter().filter(whole).map(|k| k.id.as_str()).collect();
            if let (false, EntityKind::Line { a, b }) = (users.is_empty(), &sketch.entities[at].kind) {
                let side = self.line(id(*a), id(*b), true);
                for user in users {
                    let refs = self.item(user).and_then(|k| k["refs"].as_array_mut()).expect("read before");
                    refs.iter_mut().filter(|r| **r == *line).for_each(|r| *r = side.clone().into());
                }
            }
        }
        for k in 0..2 {
            for field in ["a", "b"] {
                let item = self.item(lines[k]).expect("read before");
                if item[field] == *ends[k] {
                    item[field] = tips[k].clone().into();
                }
            }
        }
        for k in 0..2 {
            self.constrain(T::PointOn, &[ends[k], lines[k]], None);
        }
        Ok(match (cut, plan.center) {
            (CornerCut::Fillet { r, segments }, Some(center)) => {
                let center = self.point(center);
                let [start, end] = if plan.forward { [&tips[0], &tips[1]] } else { [&tips[1], &tips[0]] };
                let curve = self.arc([&center, start, end], segments, false);
                for k in 0..2 {
                    self.constrain(T::Tangent, &[lines[k], &curve, &tips[k]], None);
                }
                let size = self.constrain(T::Radius, &[&curve], Some(r));
                Corner { curve, sizes: vec![size] }
            }
            (CornerCut::Fillet { .. }, None) => unreachable!("a fillet has a centre"),
            (CornerCut::Chamfer { d, d2 }, _) => {
                let curve = self.line(&tips[0], &tips[1], false);
                let mut size = |k: usize, d| self.constrain(T::Distance, &[ends[k], &tips[k]], Some(d));
                let sizes = vec![size(0, d), size(1, d2)];
                Corner { curve, sizes }
            }
        })
    }

    /// Writes the coordinates of `now` where they differ from those of `before`.
    fn write(&mut self, before: &Sketch, now: &Sketch) {
        for (old, new) in before.entities.iter().zip(&now.entities) {
            match (&old.kind, &new.kind) {
                (EntityKind::Point { at: from }, EntityKind::Point { at: to }) => {
                    for (k, field) in ["x", "y"].into_iter().enumerate() {
                        if from[k] != to[k] {
                            self.set(&new.id, field, number_to_json(to[k]));
                        }
                    }
                }
                (EntityKind::Circle { r: from, .. }, EntityKind::Circle { r: to, .. }) if from != to => {
                    self.set(&new.id, "r", number_to_json(*to));
                }
                _ => {}
            }
        }
    }

    fn read(&self) -> Result<Sketch, Refused> {
        let (sketch, problems) = read_structure(self.0);
        sketch.ok_or_else(|| {
            let id = self.0.get("id").and_then(Value::as_str).unwrap_or_default();
            let say = |p| Diagnostic::feature(ErrorCode::Invalid, id, format_args!("{p}."));
            Refused::Invalid(problems.into_iter().map(say).collect())
        })
    }

    /// Solves from the coordinates it has now and writes the new ones, unless that fails.
    pub fn solve(&mut self) -> Result<Sketch, Refused> {
        let sketch = self.read()?;
        let solved = solve(&sketch).map_err(|failure| refused(&sketch, failure))?;
        self.write(&sketch, &solved);
        Ok(solved)
    }
}

fn refused(sketch: &Sketch, failure: Failure) -> Refused {
    let id = |k: usize| sketch.constraints[k].id.clone();
    match failure {
        Failure::Conflicting(list) => Refused::Conflicting(list.into_iter().map(id).collect()),
        Failure::Collapsed => Refused::Collapsed,
        Failure::Unknown(k) => Refused::ReadOnly(id(k)),
    }
}

impl Document {
    pub fn sketch(&self, feature: usize) -> Option<&Sketch> {
        match &self.features().get(feature)?.shape {
            Shape::Sketch(sketch) => Some(sketch),
            _ => None,
        }
    }

    /// Changes the sketch at `feature`, then solves it from the coordinates it has after the change.
    pub fn with_sketch(
        &self,
        feature: usize,
        change: impl FnOnce(&mut SketchDraft<'_>),
    ) -> Result<Self, Refused> {
        let before = self.sketch(feature).expect("the feature is a sketch");
        let mut problem = None;
        let edited = self.edited_features(|features| {
            let object = features[feature].as_object_mut().expect("the document is valid");
            change(&mut SketchDraft(object));
            problem = match read_structure(object).0 {
                // All that may be done to a sketch with constraints of unknown types is to delete those.
                Some(now) if now.unknown_constraint().is_some() && same_but_unknown(before, &now) => None,
                _ => SketchDraft(object).solve().err(),
            };
        });
        match problem {
            Some(problem) => Err(problem),
            None => edited.map_err(Refused::Invalid),
        }
    }

    /// Rounds or bevels the corner of two lines of the sketch at `feature`.
    pub fn with_corner(
        &self,
        feature: usize,
        lines: [&str; 2],
        cut: CornerCut,
    ) -> Result<(Self, Corner), CornerRefused> {
        let mut made = None;
        let edited = self.edited_features(|features| {
            let object = features[feature].as_object_mut().expect("the document is valid");
            made = Some(SketchDraft(object).cut_corner(lines, cut));
        });
        let corner = made.expect("the change was tried")?;
        Ok((edited.map_err(|e| CornerRefused::Other(Refused::Invalid(e)))?, corner))
    }

    /// Takes the coordinates of a sketch that was solved elsewhere, after a drag.
    pub fn with_solved(&self, feature: usize, solved: &Sketch) -> Result<Self, Vec<Diagnostic>> {
        let before = self.sketch(feature).expect("the feature is a sketch");
        self.edited_features(|features| {
            let object = features[feature].as_object_mut().expect("the document is valid");
            SketchDraft(object).write(before, solved);
        })
    }

    /// Moves points near to where they should be, and circles near to a radius, as far as the constraints allow.
    pub fn with_pull(
        &self,
        feature: usize,
        points: &[(usize, Vec2)],
        radii: &[(usize, f64)],
    ) -> Result<Self, Refused> {
        let sketch = self.sketch(feature).expect("the feature is a sketch");
        let mut drag = Drag::new(sketch).map_err(|f| refused(sketch, f))?;
        if !drag.pull(points, radii) {
            return Err(Refused::Collapsed);
        }
        self.with_solved(feature, drag.sketch()).map_err(Refused::Invalid)
    }

    /// Adds a sketch that holds a fixed point at the origin. It does not change what is shown.
    pub fn with_new_sketch(&self, plane: Plane, offset: f64) -> Result<Self, Vec<Diagnostic>> {
        let sketch = json!({
            "id": self.free_id("sketch"),
            "type": "sketch",
            "plane": plane.as_str(),
            "offset": number_to_json(offset),
            "entities": [{ "id": "origin", "type": "point", "x": 0, "y": 0 }],
            "constraints": [{ "id": "k1", "type": "fix", "refs": ["origin"] }],
        });
        self.edited_features(|f| f.push(sketch))
    }

    /// Pads the sketch at `feature` from `-h2` to `h`. The pad becomes the result: on its own, joined to `target`,
    /// or, for a pocket, taken away from it.
    pub fn with_pad(
        &self,
        feature: usize,
        [h, h2]: [f64; 2],
        target: Option<(&str, BooleanOp)>,
    ) -> Result<Self, Vec<Diagnostic>> {
        let pad = self.free_id("pad");
        let sketch = &self.features()[feature].id;
        let mut object = json!({ "id": pad, "type": "pad", "sketch": sketch, "h": number_to_json(h) });
        if h2 != 0.0 {
            object["h2"] = number_to_json(h2);
        }
        let mut root = pad.clone();
        let mut new = vec![object];
        if let Some((base, op)) = target {
            let kind = Shape::Boolean { op, inputs: vec![] }.feature_type().as_str();
            root = self.free_id(kind);
            new.push(json!({ "id": root, "type": kind, "inputs": [base, pad] }));
        }
        self.edited(|d| {
            d["features"].as_array_mut().expect("features is a list").extend(new);
            d.insert("root".into(), root.into());
        })
    }
}

/// Do the sketches differ in constraints of unknown types only?
fn same_but_unknown(a: &Sketch, b: &Sketch) -> bool {
    let known = |s: &Sketch| s.constraints.iter().filter(|k| k.kind.is_some()).cloned().collect::<Vec<_>>();
    a.entities == b.entities && known(a) == known(b)
}
