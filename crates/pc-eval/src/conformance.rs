//! The pass rule of the shared format, used by the native test and by the browser test.

use pc_doc::Document;
use pc_geom::Vec3;
use pc_kernel::Kernel;
use serde_json::Value;

use crate::{Evaluation, Evaluator};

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
    let tolerance = 1e-3 * pc_geom::Aabb { min, max }.diagonal();
    for (got, want) in [(solid.bounds.min, min), (solid.bounds.max, max)] {
        if !got.iter().zip(want).all(|(g, w)| (g - w).abs() <= tolerance) {
            return Err(format!("bounding box corner {got:?}, expected {want:?}"));
        }
    }
    Ok(line)
}
