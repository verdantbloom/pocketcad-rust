//! The pass rule of the shared format, used by the native test and by the browser test.

use std::collections::{HashMap, HashSet};

use pc_doc::{CornerRefused, Document, Refused, SketchDraft, read_sketch};
use pc_geom::Vec3;
use pc_kernel::Kernel;
use pc_sketch::{CornerCut, EntityKind, SOLVED, Sketch, analyse};
use serde_json::{Map, Value};

use crate::{Evaluation, Evaluator};

type Object = Map<String, Value>;

/// Runs one fixture, given the text of its `.pcad` and `.expected.json` files. Both results are a line of
/// text for the log.
pub fn check<K: Kernel>(evaluator: &mut Evaluator<K>, pcad: &str, expected: &str) -> Result<String, String> {
    let expected: Value =
        serde_json::from_str(expected).map_err(|e| format!("unreadable expected file: {e}"))?;
    let result = match Document::parse(pcad) {
        Ok(doc) => evaluator.evaluate(&doc),
        Err(problems) => Evaluation { problems, ..Default::default() },
    };
    let said = result.problems.iter().map(ToString::to_string).collect::<Vec<_>>().join(" | ");

    if let Some(code) = expected.get("error") {
        let code = code.as_str().ok_or("the expected error is not text")?;
        let ok = result.solid.is_none()
            && !result.problems.is_empty()
            && result.problems.iter().all(|p| p.code.as_str() == code);
        return if ok { Ok(said) } else { Err(format!("expected {code}, got: {said}")) };
    }

    let volume = expected["volume"].as_f64().ok_or("no expected volume")?;
    let corner = |i: usize| -> Option<Vec3> {
        let list = expected["bbox"][i].as_array()?;
        let numbers: Vec<f64> = list.iter().map(Value::as_f64).collect::<Option<_>>()?;
        numbers.try_into().ok()
    };
    let (min, max) = corner(0).zip(corner(1)).ok_or("no expected bounding box")?;

    let solid = result.solid.ok_or_else(|| format!("expected a solid, got: {said}"))?;
    solid.mesh.check_closed()?;
    let line = format!("volume {}, expected {volume}", solid.volume);
    // Written so that NaN fails.
    let volume_ok = solid.volume > 0.0 && (solid.volume - volume).abs() <= 1e-3 * volume;
    if !volume_ok {
        return Err(line);
    }
    if let Some(area) = expected.get("area") {
        let (got, want) = (solid.mesh.area(), area.as_f64().ok_or("the expected area is not a number")?);
        let area_ok = (got - want).abs() <= 1e-3 * want;
        if !area_ok {
            return Err(format!("surface area {got}, expected {want}"));
        }
    }
    let tolerance = 1e-3 * pc_geom::Aabb { min, max }.diagonal();
    for (got, want) in [(solid.bounds.min, min), (solid.bounds.max, max)] {
        if !got.iter().zip(want).all(|(g, w)| (g - w).abs() <= tolerance) {
            return Err(format!("bounding box corner {got:?}, expected {want:?}"));
        }
    }
    Ok(line)
}

/// Runs one solver case, given the text of its file.
pub fn check_solve(case: &str) -> Result<String, String> {
    let case: Value = serde_json::from_str(case).map_err(|e| format!("unreadable case: {e}"))?;
    let (edit, expected) = (&case["edit"], &case["expected"]);
    let object = case["sketch"].as_object().ok_or("no sketch")?;
    let read = |object| match read_sketch(object) {
        (Some(sketch), _) => Ok(sketch),
        (None, problems) => Err(problems.join(" | ")),
    };
    let stored = analyse(&read(object)?).worst;
    if stored > SOLVED {
        return Err(format!("the stored sketch is off by {stored}"));
    }

    let mut after = object.clone();
    let mut draft = SketchDraft::new(&mut after);
    if let Some(fields) = edit["set"].as_object() {
        let id = edit["id"].as_str().ok_or("the edit names nothing")?;
        for (field, value) in fields {
            draft.set(id, field, value.clone());
        }
    } else if let Some(constraint) = edit.get("add") {
        draft.push("constraints", constraint.clone());
    }
    let result = draft.solve();

    let ids = |field: &str| -> Vec<String> {
        let list = expected[field].as_array().into_iter().flatten();
        let mut ids: Vec<String> = list.filter_map(Value::as_str).map(Into::into).collect();
        ids.sort();
        ids
    };
    if expected["status"] == "conflicting" {
        return match result {
            Err(Refused::Conflicting(mut got)) => {
                got.sort();
                let line = format!("conflicting {}", got.join(", "));
                if got == ids("conflicting") { Ok(line) } else { Err(line) }
            }
            other => Err(format!("expected a conflict, got {other:?}")),
        };
    }

    let solved = result.map_err(|e| format!("expected a solution, got {e:?}"))?;
    // What was written must be what was solved, and must still be valid.
    let written = read(&after)?;
    if written != solved {
        return Err("the coordinates written differ from the solved ones".into());
    }
    let found = analyse(&written);
    let limit = expected["residual_limit"].as_f64().ok_or("no residual limit")?;
    let within = found.worst <= limit;
    if !within {
        return Err(format!("a residual is {}", found.worst));
    }
    if Some(found.dof as u64) != expected["dof"].as_u64() {
        return Err(format!("{} degrees of freedom, expected {}", found.dof, expected["dof"]));
    }
    let mut redundant: Vec<String> =
        found.redundant.iter().map(|&k| written.constraints[k].id.clone()).collect();
    redundant.sort();
    if redundant != ids("redundant") {
        return Err(format!("redundant {redundant:?}, expected {:?}", ids("redundant")));
    }
    let tolerance = if expected["unchanged"] == true { 0.0 } else { 1e-6 };
    let mut listed = 0;
    for (id, fields) in expected["coordinates"].as_object().ok_or("no coordinates")? {
        for (field, want) in fields.as_object().ok_or("coordinates must be named")? {
            let (got, want) = (coordinate(&written, id, field), want.as_f64());
            let (got, want) = got.zip(want).ok_or_else(|| format!("no {field} of {id}"))?;
            let near = (got - want).abs() <= tolerance;
            if !near {
                return Err(format!("{field} of {id} is {got}, expected {want}"));
            }
            listed += 1;
        }
    }
    Ok(format!("{} degrees of freedom, {listed} coordinates, residual {:.1e}", found.dof, found.worst))
}

fn coordinate(sketch: &Sketch, id: &str, field: &str) -> Option<f64> {
    match (&sketch.entities[sketch.find(id)?].kind, field) {
        (EntityKind::Point { at }, "x") => Some(at[0]),
        (EntityKind::Point { at }, "y") => Some(at[1]),
        (EntityKind::Circle { r, .. }, "r") => Some(*r),
        _ => None,
    }
}

/// Runs one case of a rounded or bevelled sketch corner, given the text of its file.
pub fn check_corner(case: &str) -> Result<String, String> {
    let case: Value = serde_json::from_str(case).map_err(|e| format!("unreadable case: {e}"))?;
    let (operation, expected) = (&case["operation"], &case["expected"]);
    let stored = case["sketch"].as_object().ok_or("no sketch")?;
    let lines = [&operation["lines"][0], &operation["lines"][1]].map(|l| l.as_str().unwrap_or_default());
    let size = |field: &str| operation[field].as_f64();
    let cut = if operation["type"] == "fillet" {
        let segments = operation["segments"].as_u64().ok_or("no segments")? as u32;
        CornerCut::Fillet { r: size("r").ok_or("no radius")?, segments }
    } else {
        let d = size("d").ok_or("no size")?;
        CornerCut::Chamfer { d, d2: size("d2").unwrap_or(d) }
    };
    let mut after = stored.clone();
    let result = SketchDraft::new(&mut after).cut_corner(lines, cut);
    if expected["status"] == "refused" {
        let want = expected["reason"].as_str().ok_or("no reason")?;
        return match result {
            _ if after != *stored => Err("a refused corner was changed".into()),
            Err(CornerRefused::Fault(fault)) if fault.as_str() == want => Ok(format!("refused: {want}")),
            other => Err(format!("expected a refusal for {want}, got {other:?}")),
        };
    }
    result.map_err(|e| format!("refused: {e:?}"))?;

    let want = expected["sketch"].as_object().ok_or("no expected sketch")?;
    let after = with_names_of(stored, &after, want)?;
    let read = |object| read_sketch(object).0.ok_or("the sketch is not valid");
    let (before, now) = (analyse(&read(stored)?), read(&after)?);
    let found = analyse(&now);
    let within = found.worst <= SOLVED;
    if !within {
        return Err(format!("a residual is {}", found.worst));
    }
    if found.dof != before.dof || Some(found.dof as u64) != expected["dof"].as_u64() {
        return Err(format!("{} degrees of freedom became {}", before.dof, found.dof));
    }
    let mut redundant: Vec<&str> = found.redundant.iter().map(|&k| now.constraints[k].id.as_str()).collect();
    redundant.sort_unstable();
    let list = expected["redundant"].as_array().into_iter().flatten();
    let mut wanted: Vec<&str> = list.filter_map(Value::as_str).collect();
    wanted.sort_unstable();
    if redundant != wanted {
        return Err(format!("redundant {redundant:?}, expected {wanted:?}"));
    }
    let steps = case["then"].as_array().map_or(&[][..], Vec::as_slice);
    for (i, step) in steps.iter().enumerate() {
        let mut step = step.clone();
        step["sketch"] = after.clone().into();
        check_solve(&step.to_string()).map_err(|e| format!("edit {} afterwards: {e}", i + 1))?;
    }
    Ok(format!("{} degrees of freedom, {} edits afterwards", found.dof, steps.len()))
}

/// The sketch `got` with the ids that `want` uses for what is new. Fails unless the two then say the same: old
/// things must be equal, new points in the same place within 1e-9 mm.
fn with_names_of(old: &Object, got: &Object, want: &Object) -> Result<Object, String> {
    let items = |sketch: &Object, list: &str| -> Vec<Value> {
        sketch.get(list).and_then(Value::as_array).cloned().unwrap_or_default()
    };
    let id = |item: &Value| item["id"].as_str().unwrap_or_default().to_owned();
    let known: HashSet<String> =
        ["entities", "constraints"].iter().flat_map(|l| items(old, l)).map(|item| id(&item)).collect();
    let mut names: HashMap<String, String> = HashMap::new();
    let mut out = got.clone();
    // Points first, as the others are told apart by the points they name.
    for (list, points) in [("entities", true), ("entities", false), ("constraints", false)] {
        let (mut all, wanted) = (items(&out, list), items(want, list));
        if all.len() != wanted.len() {
            return Err(format!("{} {list}, expected {}", all.len(), wanted.len()));
        }
        for item in all.iter_mut().filter(|i| list == "constraints" || (i["type"] == "point") == points) {
            let own = id(item);
            if let Some(object) = item.as_object_mut() {
                for (_, value) in
                    object.iter_mut().filter(|(field, _)| !["id", "type"].contains(&field.as_str()))
                {
                    rename(value, &names);
                }
            }
            let is_new = !known.contains(&own);
            let twin = |w: &&Value| {
                known.contains(&id(w)) != is_new
                    && !(is_new && names.values().any(|n| *n == id(w)))
                    && (is_new || id(w) == own)
                    && same(item, w)
            };
            let twin = wanted.iter().find(twin).ok_or_else(|| format!("unexpected {item}"))?;
            names.insert(own, id(twin));
            item["id"] = twin["id"].clone();
        }
        out.insert(list.into(), all.into());
    }
    Ok(out)
}

fn rename(value: &mut Value, names: &HashMap<String, String>) {
    match value {
        Value::String(name) => {
            if let Some(new) = names.get(name) {
                name.clone_from(new);
            }
        }
        Value::Array(list) => list.iter_mut().for_each(|v| rename(v, names)),
        _ => {}
    }
}

/// Equal but for the ids and for numbers within 1e-9.
fn same(a: &Value, b: &Value) -> bool {
    let fields = |v: &Value| v.as_object().map_or(0, |o| o.keys().filter(|k| *k != "id").count());
    let near = |x: &Value, y: &Value| match (x.as_f64(), y.as_f64()) {
        (Some(x), Some(y)) => (x - y).abs() <= 1e-9,
        _ => x == y,
    };
    let object = a.as_object().into_iter().flatten();
    fields(a) == fields(b) && object.filter(|(k, _)| *k != "id").all(|(k, v)| near(v, &b[k]))
}
