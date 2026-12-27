//! Every shared fixture. Reads the folders `cad` and `cad-v2*` in `../fixtures` next to this
//! repository, or next to `$POCKETCAD_FIXTURES`, which names the `cad` folder.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use pc_eval::{Evaluator, conformance};
use pc_kernel::ManifoldKernel;

fn folder(name: &str) -> PathBuf {
    std::env::var_os("POCKETCAD_FIXTURES")
        .map_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/cad"), PathBuf::from)
        .with_file_name(name)
}

fn files(folder: &Path, out: &mut Vec<PathBuf>) {
    let entries = fs::read_dir(folder).unwrap_or_else(|e| {
        panic!("{}: {e}. Set POCKETCAD_FIXTURES to the shared fixtures/cad folder.", folder.display())
    });
    for entry in entries {
        let path = entry.expect("readable folder").path();
        if path.is_dir() {
            files(&path, out);
        } else {
            out.push(path);
        }
    }
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// Runs the cases of a folder that end in `end`, and returns how many there are.
fn run(name: &str, end: &str, mut check: impl FnMut(&Path) -> Result<String, String>) -> usize {
    let folder = folder(name);
    let mut all = Vec::new();
    files(&folder, &mut all);
    all.sort();
    all.retain(|p| p.to_string_lossy().ends_with(end));
    let mut failed = 0;
    for path in &all {
        let start = Instant::now();
        let result = check(path);
        let ms = start.elapsed().as_secs_f64() * 1e3;
        failed += usize::from(result.is_err());
        let short = path.strip_prefix(&folder).unwrap_or(path).with_extension("");
        let (word, Ok(line) | Err(line)) = (if result.is_ok() { "pass" } else { "FAIL" }, result);
        println!("{word} {ms:6.1} ms  {name}/{}: {line}", short.display());
    }
    println!("{name}: {} of {} fixtures passed", all.len() - failed, all.len());
    assert_eq!(failed, 0, "failed fixtures in {name}");
    all.len()
}

fn solids(name: &str) -> usize {
    let mut evaluator = Evaluator::new(ManifoldKernel);
    let count = run(name, ".pcad", |path| {
        conformance::check(&mut evaluator, &read(path), &read(&path.with_extension("expected.json")))
    });
    let mut all = Vec::new();
    files(&folder(name), &mut all);
    let expected = all.iter().filter(|p| p.to_string_lossy().ends_with(".expected.json")).count();
    assert_eq!(count, expected, "files must pair up");
    count
}

// A lower count means that fixtures were not found.

#[test]
fn all_shared_fixtures_pass() {
    assert!(solids("cad") >= 37);
}

#[test]
fn all_sketch_fixtures_pass() {
    assert!(solids("cad-v2") >= 38 + 51);
}

#[test]
fn all_solver_fixtures_pass() {
    assert!(run("cad-v2-solve", ".json", |path| conformance::check_solve(&read(path))) >= 34);
}

#[test]
fn all_rim_fixtures_pass() {
    assert!(solids("cad-v2-rims") >= 40 + 51);
}

#[test]
fn all_corner_fixtures_pass() {
    assert!(run("cad-v2-corners", ".json", |path| conformance::check_corner(&read(path))) >= 34);
}

/// The checker itself must be able to fail.
#[test]
fn wrong_results_are_caught() {
    let pcad = pc_doc::Document::default().to_text();
    let check = |expected: &str| conformance::check(&mut Evaluator::new(ManifoldKernel), &pcad, expected);
    let right = r#"{"volume":8000,"bbox":[[-10,-10,0],[10,10,20]],"area":2400}"#;
    assert!(check(right).is_ok());
    assert!(check(&right.replace("8000", "8009")).is_err());
    assert!(check(&right.replace("20]]", "20.1]]")).is_err());
    assert!(check(&right.replace("2400", "2403")).is_err());
    assert!(check(r#"{"error":"E_INVALID"}"#).is_err());
    assert!(check("{}").is_err());
}

#[test]
fn wrong_solver_results_are_caught() {
    let case = r#"{"sketch":{"id":"s","type":"sketch","plane":"XY","entities":[
        {"id":"p","type":"point","x":0,"y":0},{"id":"q","type":"point","x":3,"y":4}],"constraints":[
        {"id":"f","type":"fix","refs":["p"]},{"id":"d","type":"distance","refs":["p","q"],"value":5}]},
        "edit":{"id":"d","set":{"value":10}},"expected":{"status":"solved","dof":1,"redundant":[],
        "residual_limit":1e-8,"unchanged":false,"coordinates":{"p":{"x":0,"y":0}}}}"#;
    conformance::check_solve(case).expect("a right case");
    for (from, to) in [
        (r#""dof":1"#, r#""dof":2"#),
        (r#""redundant":[]"#, r#""redundant":["d"]"#),
        (r#"{"p":{"x":0,"#, r#"{"p":{"x":1,"#),
        (r#""status":"solved""#, r#""status":"conflicting","conflicting":["d"]"#),
        (r#""value":5"#, r#""value":6"#),
    ] {
        let wrong = case.replace(from, to);
        assert_ne!(wrong, case);
        assert!(conformance::check_solve(&wrong).is_err(), "{to}");
    }
}

#[test]
fn wrong_corner_results_are_caught() {
    let case = read(&folder("cad-v2-corners").join("fillet-keeps-equal.json"));
    let case: serde_json::Value = serde_json::from_str(&case).expect("JSON");
    conformance::check_corner(&case.to_string()).expect("a right case");
    for (place, wrong) in [
        ("/expected/sketch/entities/8/x", 25.001),
        ("/expected/sketch/entities/1/x", 30.001),
        ("/expected/sketch/constraints/11/value", 6.0),
        ("/expected/dof", 1.0),
        ("/then/0/expected/coordinates/m/x", 45.1),
    ] {
        let mut case = case.clone();
        *case.pointer_mut(place).expect("something there") = wrong.into();
        assert!(conformance::check_corner(&case.to_string()).is_err(), "{place}");
    }
}
