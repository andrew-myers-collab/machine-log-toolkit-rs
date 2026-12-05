//! Input and command-line tests: missing file, empty file, bad value, wrong option, demo.
//! Exit codes: 0 no finding, 1 findings, 2 usage or input error (the same as the original).

use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn specs() -> String {
    root().join("samples").join("specs.json").to_string_lossy().to_string()
}

/// Write a file in a private temp folder and return its path.
fn temp_file(name: &str, text: &str) -> String {
    let dir = std::env::temp_dir().join(format!("mlt-rs-inputs-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    fs::write(&path, text).unwrap();
    path.to_string_lossy().to_string()
}

/// Run the binary. Return (exit code, stdout, stderr).
fn run(args: &[&str]) -> (i32, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_mlt")).args(args.iter()).output().unwrap();
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"),
        String::from_utf8_lossy(&out.stderr).replace("\r\n", "\n"),
    )
}

#[test]
fn missing_log_file_gives_2() {
    let s = specs();
    let (code, _, err) = run(&["report", "no-such-file.csv", "--specs", &s]);
    assert_eq!(code, 2);
    assert_eq!(err, "error: log file not found: no-such-file.csv\n");
    let (code, _, _) = run(&["parse", "no-such-file.csv"]);
    assert_eq!(code, 2);
}

#[test]
fn empty_log_gives_0_like_the_original() {
    let empty = temp_file("empty.csv", "");
    let (code, out, _) = run(&["parse", &empty]);
    assert_eq!(code, 0);
    assert_eq!(out, "format csv  records 0  rejected 0\n");
    let s = specs();
    let (code, out, _) = run(&["report", &empty, "--specs", &s]);
    assert_eq!(code, 0);
    assert_eq!(out, "rejected lines: 0\n");
}

#[test]
fn empty_attribute_file_gives_2() {
    let empty = temp_file("empty_attr.csv", "");
    let (code, _, err) = run(&["attr", &empty, "--type", "p"]);
    assert_eq!(code, 2);
    assert_eq!(err, "error: ATT004 header must be period,count,size\n");
}

#[test]
fn bad_value_gives_documented_code() {
    let bad = temp_file("neg_attr.csv", "period,count,size\nP01,-1,50\n");
    let (code, _, err) = run(&["attr", &bad, "--type", "p"]);
    assert_eq!(code, 2);
    assert_eq!(err, "error: ATT002 line 2: count -1 is negative or not an integer\n");

    let log = temp_file("bad_value.csv", "timestamp,machine,characteristic,subgroup,value\n2026-11-10T06:00:00,M01,a,,x1\n");
    let (code, _, err) = run(&["parse", &log]);
    assert_eq!(code, 1);
    assert_eq!(err, "line 2: LOG002 value 'x1' is not a number\n");
}

#[test]
fn wrong_option_gives_2() {
    let s = specs();
    let log = root().join("samples").join("presses.csv").to_string_lossy().to_string();
    let (code, _, err) = run(&["report", &log, "--specs", &s, "--bogus"]);
    assert_eq!(code, 2);
    assert!(err.contains("unrecognized arguments: --bogus"), "{}", err);
    let (code, _, err) = run(&["report", &log, "--specs", &s, "--baseline", "x"]);
    assert_eq!(code, 2);
    assert!(err.contains("argument --baseline: invalid int value: 'x'"), "{}", err);
    let (code, _, err) = run(&["attr", &log, "--type", "q"]);
    assert_eq!(code, 2);
    assert!(err.contains("invalid choice: 'q'"), "{}", err);
    let (code, _, err) = run(&["report", &log]);
    assert_eq!(code, 2);
    assert!(err.contains("required: --specs"), "{}", err);
    let (code, _, _) = run(&["chart", &log]);
    assert_eq!(code, 2);
    let (code, _, _) = run(&[]);
    assert_eq!(code, 2);
}

#[test]
fn help_gives_0() {
    let (code, out, _) = run(&["--help"]);
    assert_eq!(code, 0);
    assert!(out.starts_with("usage: mlt"));
}

#[test]
fn demo_exits_1_with_the_original_summary() {
    let (code, out, err) = run(&["demo"]);
    assert_eq!(code, 1, "the samples have planted defects, so the demo exits 1");
    assert!(out.contains("bore_mm  type I-MR  n 60  Cp 1.627  Cpk 1.553  WE1 at 30  WE2 at 37  WE3 at 44  WE4 from 50 (run 8)"));
    assert!(out.contains("length_mm  type I-MR  n 60  Cp 2.032  Cpk 2.031  OK"));
    assert!(out.contains("rejected lines: 4\n"));
    assert!(out.contains("demo: report on samples/presses.csv gave exit code 1"));
    assert!(err.contains("line 332: LOG005 duplicate of machine M04, length_mm, 2026-11-10T14:06:00"));
}

#[test]
fn json_export_is_deterministic() {
    let s = specs();
    let log = root().join("samples").join("presses.csv").to_string_lossy().to_string();
    let a = temp_file("run_a.json", "");
    let b = temp_file("run_b.json", "");
    run(&["report", &log, "--specs", &s, "--json", &a]);
    run(&["report", &log, "--specs", &s, "--json", &b]);
    let ta = fs::read(&a).unwrap();
    let tb = fs::read(&b).unwrap();
    assert!(!ta.is_empty());
    assert_eq!(ta, tb);
}
