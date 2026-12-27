//! Every shared fixture. Reads `../fixtures/cad` next to this repository, or `$POCKETCAD_FIXTURES`.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use pc_eval::{Evaluator, conformance};
use pc_kernel::ManifoldKernel;

fn folder() -> PathBuf {
    std::env::var_os("POCKETCAD_FIXTURES")
        .map_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/cad"), PathBuf::from)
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

#[test]
fn all_shared_fixtures_pass() {
    let folder = folder();
    let mut all = Vec::new();
    files(&folder, &mut all);
    all.sort();
    let is = |p: &PathBuf, end: &str| p.to_string_lossy().ends_with(end);
    let documents: Vec<_> = all.iter().filter(|p| is(p, ".pcad")).collect();
    assert!(!documents.is_empty(), "no fixtures in {}", folder.display());
    assert_eq!(documents.len(), all.iter().filter(|p| is(p, ".expected.json")).count(), "files must pair up");

    let mut evaluator = Evaluator::new(ManifoldKernel);
    let mut failed = 0;
    for path in &documents {
        let read = |p: &Path| fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
        let (pcad, expected) = (read(path), read(&path.with_extension("expected.json")));
        let start = Instant::now();
        let result = conformance::check(&mut evaluator, &pcad, &expected);
        let ms = start.elapsed().as_secs_f64() * 1e3;
        let name = path.strip_prefix(&folder).unwrap_or(path).with_extension("");
        failed += usize::from(result.is_err());
        let (word, Ok(line) | Err(line)) = (if result.is_ok() { "pass" } else { "FAIL" }, result);
        println!("{word} {ms:6.1} ms  {}: {line}", name.display());
    }
    println!("{} of {} fixtures passed", documents.len() - failed, documents.len());
    assert_eq!(failed, 0, "failed fixtures");
}

/// The checker itself must be able to fail.
#[test]
fn wrong_results_are_caught() {
    let pcad = pc_doc::Document::default().to_text();
    let check = |expected: &str| conformance::check(&mut Evaluator::new(ManifoldKernel), &pcad, expected);
    let right = r#"{"volume":8000,"bbox":[[-10,-10,0],[10,10,20]]}"#;
    assert!(check(right).is_ok());
    assert!(check(&right.replace("8000", "8009")).is_err());
    assert!(check(&right.replace("20]", "20.1]")).is_err());
    assert!(check(r#"{"error":"E_INVALID"}"#).is_err());
    assert!(check("{}").is_err());
}
