//! Golden tests: run the port on the inputs in golden/inputs and compare with the outputs
//! of the original Python tool (exit code, stdout, stderr, JSON, CSV).

use mlt::json::{self, Json};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Read a text file and change CRLF to LF (git can change line ends on Windows).
fn read_text(p: &Path) -> String {
    fs::read_to_string(p).unwrap_or_default().replace("\r\n", "\n")
}

/// Floats are equal when they agree to 1e-9 (relative); the original prints 6 digits or fewer.
fn close(a: f64, b: f64) -> bool {
    if a == b {
        return true;
    }
    let d = (a - b).abs();
    let scale = if a.abs() > b.abs() { a.abs() } else { b.abs() };
    d <= 1e-9 * scale || d <= 1e-12
}

fn same_json(a: &Json, b: &Json, at: &str) {
    match (a, b) {
        (Json::Float(x), Json::Float(y)) => assert!(close(*x, *y), "{}: {} != {}", at, x, y),
        (Json::Arr(xs), Json::Arr(ys)) => {
            assert_eq!(xs.len(), ys.len(), "{}: array length", at);
            for i in 0..xs.len() {
                same_json(&xs[i], &ys[i], &format!("{}[{}]", at, i));
            }
        }
        (Json::Obj(xs), Json::Obj(ys)) => {
            assert_eq!(xs.len(), ys.len(), "{}: number of keys", at);
            for i in 0..xs.len() {
                assert_eq!(xs[i].0, ys[i].0, "{}: key order", at);
                same_json(&xs[i].1, &ys[i].1, &format!("{}.{}", at, xs[i].0));
            }
        }
        _ => assert_eq!(a, b, "{}", at),
    }
}

fn run_case(name: &str) {
    let case = root().join("golden").join(name);
    let work = std::env::temp_dir().join(format!("mlt-rs-golden-{}-{}", name, std::process::id()));
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(&work).unwrap();
    for entry in fs::read_dir(root().join("golden").join("inputs")).unwrap() {
        let entry = entry.unwrap();
        fs::copy(entry.path(), work.join(entry.file_name())).unwrap();
    }
    let args_text = read_text(&case.join("args.txt"));
    let args: Vec<&str> = args_text.split_whitespace().collect();
    let output = Command::new(env!("CARGO_BIN_EXE_mlt"))
        .args(args.iter())
        .current_dir(&work)
        .output()
        .unwrap();

    let expected_code: i32 = read_text(&case.join("exit_code.txt")).trim().parse().unwrap();
    assert_eq!(output.status.code(), Some(expected_code), "exit code of {}", name);
    let stdout = String::from_utf8_lossy(&output.stdout).replace("\r\n", "\n");
    assert_eq!(stdout, read_text(&case.join("stdout.txt")), "stdout of {}", name);
    let stderr = String::from_utf8_lossy(&output.stderr).replace("\r\n", "\n");
    assert_eq!(stderr, read_text(&case.join("stderr.txt")), "stderr of {}", name);

    for file in ["report.json", "attr.json"] {
        let golden = case.join(file);
        if golden.exists() {
            let want = json::parse(&read_text(&golden)).unwrap();
            let got = json::parse(&read_text(&work.join(file))).unwrap();
            same_json(&got, &want, file);
        }
    }
    let golden_csv = case.join("records.csv");
    if golden_csv.exists() {
        assert_eq!(read_text(&work.join("records.csv")), read_text(&golden_csv), "records.csv of {}", name);
    }
    let _ = fs::remove_dir_all(&work);
}

#[test]
fn golden_report_planted() {
    run_case("report_planted");
}

#[test]
fn golden_report_v2_nelson_xbar_s_assumptions() {
    run_case("report_v2");
}

#[test]
fn golden_report_clean() {
    run_case("report_clean");
}

#[test]
fn golden_report_jsonl_size() {
    run_case("report_jsonl_size");
}

#[test]
fn golden_report_base19() {
    run_case("report_base19");
}

#[test]
fn golden_parse_kv() {
    run_case("parse_kv");
}

#[test]
fn golden_parse_csv() {
    run_case("parse_csv");
}

#[test]
fn golden_parse_bad_csv() {
    run_case("parse_bad_csv");
}

#[test]
fn golden_parse_bad_jsonl() {
    run_case("parse_bad_jsonl");
}

#[test]
fn golden_attr_p() {
    run_case("attr_p");
}

#[test]
fn golden_attr_u() {
    run_case("attr_u");
}

#[test]
fn golden_attr_short() {
    run_case("attr_short");
}

/// The JSON writer gives the same bytes as Python json.dump(indent=2) for the golden files.
#[test]
fn json_writer_matches_python_text() {
    for case in ["report_planted", "report_v2", "attr_p"] {
        let file = if case.starts_with("attr") { "attr.json" } else { "report.json" };
        let text = read_text(&root().join("golden").join(case).join(file));
        let doc = json::parse(&text).unwrap();
        assert_eq!(json::to_pretty(&doc) + "\n", text, "{}", case);
    }
}
