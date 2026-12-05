//! Rule tests: each rule ID fires on planted data and stays quiet on clean data.
//! Expected values come from the original Python functions on the same inputs.

use mlt::attributes::{attr_chart, parse_attr};
use mlt::capability::{assumptions, capability};
use mlt::charts::{build_subgroups, compute_chart};
use mlt::constants as c;
use mlt::num::{erfc, fmt_g, fsum, py_repr};
use mlt::parsers::{is_iso_datetime, parse_lines};
use mlt::rules::{nelson_rules, we1_range, we_rules, Hit};

fn rules_of(hits: &[Hit]) -> Vec<String> {
    hits.iter().map(|h| h.text()).collect()
}

fn lines(text: &str) -> Vec<String> {
    text.lines().map(|l| l.to_string()).collect()
}

#[test]
fn we1_fires_beyond_limit_not_on_limit() {
    let hits = we_rules(&[0.0, 0.0, 0.0, 0.0, 0.0, 3.5, 3.0, -3.2], 0.0, 1.0, 3.0, -3.0);
    assert_eq!(rules_of(&hits), vec!["WE1 at 6", "WE2 at 7", "WE1 at 8"]);
    assert_eq!(hits[0].side.as_deref(), Some("upper"));
    assert_eq!(hits[2].side.as_deref(), Some("lower"));
    // 3.0 is on the UCL: no WE1 at point 7.
    assert!(!hits.iter().any(|h| h.rule == "WE1" && h.index == 7));
}

#[test]
fn we2_two_of_three_beyond_two_sigma() {
    let hits = we_rules(&[2.5, 0.0, 2.5], 0.0, 1.0, 3.0, -3.0);
    assert_eq!(rules_of(&hits), vec!["WE2 at 3"]);
    let quiet = we_rules(&[2.5, 0.0, -2.5], 0.0, 1.0, 3.0, -3.0);
    assert!(quiet.is_empty());
}

#[test]
fn we3_four_of_five_beyond_one_sigma() {
    let hits = we_rules(&[1.5, 1.5, 0.5, 1.5, 1.5], 0.0, 1.0, 3.0, -3.0);
    assert_eq!(rules_of(&hits), vec!["WE3 at 5"]);
    let quiet = we_rules(&[1.5, 1.5, 0.5, 0.5, 1.5], 0.0, 1.0, 3.0, -3.0);
    assert!(quiet.is_empty());
}

#[test]
fn we4_eight_on_one_side() {
    let hits = we_rules(&[0.5; 8], 0.0, 1.0, 3.0, -3.0);
    assert_eq!(rules_of(&hits), vec!["WE4 from 1 (run 8)"]);
    assert!(we_rules(&[0.5; 7], 0.0, 1.0, 3.0, -3.0).is_empty());
}

#[test]
fn we4_point_on_center_line_ends_run() {
    let mut points = vec![0.5; 4];
    points.push(0.0);
    points.extend(vec![0.5; 4]);
    assert!(we_rules(&points, 0.0, 1.0, 3.0, -3.0).is_empty());
}

#[test]
fn we1r_range_point_beyond_ucl() {
    let hits = we1_range(&[None, Some(1.0), Some(5.0), Some(4.0)], 4.0, "WE1R");
    assert_eq!(rules_of(&hits), vec!["WE1R at 3"]);
    assert_eq!(hits[0].side, None);
}

#[test]
fn we1s_rule_name_on_s_panel() {
    let hits = we1_range(&[Some(0.1), Some(0.9)], 0.5, "WE1S");
    assert_eq!(rules_of(&hits), vec!["WE1S at 2"]);
}

#[test]
fn nel1_beyond_three_sigma() {
    let hits = nelson_rules(&[0.0, 0.0, 3.5], 0.0, 1.0);
    assert!(rules_of(&hits).contains(&"NEL1 at 3".to_string()));
}

#[test]
fn nel2_nine_on_one_side() {
    assert_eq!(rules_of(&nelson_rules(&[0.5; 9], 0.0, 1.0)), vec!["NEL2 from 1 (run 9)"]);
    assert!(nelson_rules(&[0.5; 8], 0.0, 1.0).is_empty());
}

#[test]
fn nel3_six_rising() {
    let hits = nelson_rules(&[-1.0, -0.5, -0.2, 0.1, 0.4, 0.8], 0.0, 1.0);
    assert_eq!(rules_of(&hits), vec!["NEL3 from 1 (run 6)"]);
    assert_eq!(hits[0].side.as_deref(), Some("rising"));
}

#[test]
fn nel4_fourteen_alternating() {
    let mut points: Vec<f64> = Vec::new();
    for _ in 0..7 {
        points.push(0.5);
        points.push(-0.5);
    }
    assert_eq!(rules_of(&nelson_rules(&points, 0.0, 1.0)), vec!["NEL4 from 1 (run 14)"]);
    points.pop();
    assert!(nelson_rules(&points, 0.0, 1.0).is_empty());
}

#[test]
fn nel5_and_nel6_same_thresholds_as_we2_we3() {
    assert_eq!(rules_of(&nelson_rules(&[2.5, 0.0, 2.5], 0.0, 1.0)), vec!["NEL5 at 3"]);
    assert_eq!(rules_of(&nelson_rules(&[1.5, 1.5, 0.5, 1.5, 1.5], 0.0, 1.0)), vec!["NEL6 at 5"]);
}

#[test]
fn nel7_fifteen_within_one_sigma() {
    let mut points: Vec<f64> = Vec::new();
    for _ in 0..7 {
        points.push(0.5);
        points.push(-0.5);
    }
    points.push(0.5);
    let texts = rules_of(&nelson_rules(&points, 0.0, 1.0));
    assert_eq!(texts, vec!["NEL4 from 1 (run 15)", "NEL7 from 1 (run 15)"]);
}

#[test]
fn nel8_eight_beyond_one_sigma_either_side() {
    let points = [1.5, -1.5, 1.5, -1.5, 1.5, -1.5, 1.5, -1.5];
    assert_eq!(rules_of(&nelson_rules(&points, 0.0, 1.0)), vec!["NEL8 from 1 (run 8)"]);
}

#[test]
fn dat001_dat002_dat003() {
    let mut skewed = vec![0.0; 9];
    skewed.push(10.0);
    let a = assumptions(&skewed);
    assert_eq!(a.flags, vec!["DAT001"]);
    assert!((a.ad_star.unwrap() - 3.5208423523272367).abs() < 1e-9);
    assert!((a.r1.unwrap() - -0.011111111111111112).abs() < 1e-12);

    let alt = [1.0, -1.0, 1.0, -1.0, 1.0, -1.0, 1.0, -1.0, 1.0, -1.0];
    let b = assumptions(&alt);
    assert_eq!(b.flags, vec!["DAT001", "DAT002"]);
    assert!((b.ad_star.unwrap() - 1.7989603524971538).abs() < 1e-9);
    assert_eq!(b.line(), "  assumptions  AD* 1.80  r1 -0.90  DAT001  DAT002");

    let few = assumptions(&[1.0; 5]);
    assert_eq!(few.flags, vec!["DAT003"]);
    assert_eq!(few.line(), "  assumptions  DAT003 too few points");
}

#[test]
fn cap001_cap002_cap003() {
    let v = [-1.0, 0.0, 1.0];
    let (cap, flags) = capability(&v, 1.0, -3.5, 3.5);
    assert_eq!(flags, vec!["CAP001"]);
    assert!((cap.cpk.unwrap() - 1.1666666666666667).abs() < 1e-12);
    let (_, flags) = capability(&v, 1.0, -2.0, 2.0);
    assert_eq!(flags, vec!["CAP002"]);
    let (cap, flags) = capability(&v, 1.0, 1.0, 5.0);
    assert_eq!(flags, vec!["CAP002", "CAP003"]);
    assert!((cap.ppk.unwrap() - -0.3333333333333333).abs() < 1e-12);
    let (cap, flags) = capability(&[2.0, 2.0], 0.0, 1.0, 5.0);
    assert!(flags.is_empty());
    assert_eq!(cap.cp, None);
    assert_eq!(cap.pp, None);
}

#[test]
fn att1_point_beyond_limit() {
    let mut text = String::from("period,count,size\n");
    for i in 1..=20 {
        text.push_str(&format!("P{:02},5,100\n", i));
    }
    text.push_str("P21,30,100\n");
    let rows = parse_attr(&text, "p").unwrap();
    let chart = attr_chart(&rows, "p", 20).unwrap();
    assert_eq!(chart.findings.len(), 1);
    assert_eq!(chart.findings[0].period, "P21");
    assert_eq!(chart.findings[0].side, "upper");
    assert!((chart.center - 0.05).abs() < 1e-15);
}

#[test]
fn att001_to_att004_input_codes() {
    let code = |text: &str, kind: &str| parse_attr(text, kind).unwrap_err().code;
    assert_eq!(code("period,count,size\nP1,5,4\n", "p"), "ATT001");
    assert_eq!(code("period,count,size\nP1,-1,4\n", "p"), "ATT002");
    assert_eq!(code("period,count,size\nP1,1.5,4\n", "u"), "ATT002");
    assert_eq!(code("period,count,size\nP1,1,0\n", "u"), "ATT003");
    assert_eq!(code("when,count,size\nP1,1,4\n", "u"), "ATT004");
    assert_eq!(code("period,count,size\nP1,x,4\n", "u"), "ATT004");
    // A u chart accepts a count above the size.
    assert!(parse_attr("period,count,size\nP1,5,4\n", "u").is_ok());
}

#[test]
fn log001_to_log005_parser_codes() {
    let text = "timestamp,machine,characteristic,subgroup,value\n\
2026-11-10T06:00:00,M01,a,,\n\
2026-11-10T06:00:01,M01,a,,abc\n\
10/11/2026,M01,a,,1.0\n\
2026-11-10T06:00:02,M01,a,,1,9\n\
2026-11-10T06:00:03,M01,a,,1.0\n\
2026-11-10T06:00:03,M01,a,,2.0\n";
    let data = parse_lines(&lines(text), "auto");
    let codes: Vec<String> = data.errors.iter().map(|e| e.code.clone()).collect();
    assert_eq!(codes, vec!["LOG001", "LOG002", "LOG003", "LOG004", "LOG005"]);
    assert_eq!(data.errors[0].message, "field 'value' missing");
    assert_eq!(data.records.len(), 1);
    assert_eq!(data.format, "csv");
}

#[test]
fn log_formats_auto_detect() {
    let kv = parse_lines(&lines("2026-11-10T06:00:00 machine=M01 char=a sg=2 value=1.5"), "auto");
    assert_eq!(kv.format, "kv");
    assert_eq!(kv.records[0].subgroup, Some(2));
    let js = parse_lines(&lines("{\"ts\":\"2026-11-10T06:00:00\",\"machine\":\"M01\",\"char\":\"a\",\"value\":1.5}"), "auto");
    assert_eq!(js.format, "jsonl");
    assert_eq!(js.records[0].value, 1.5);
}

#[test]
fn iso_8601_forms() {
    for ok in ["2026-11-10T08:00:00", "2026-11-10", "2026-11-10 08:00", "20261110T080000Z", "2026-W45-1", "2026-11-10T08:00:00+01:00", "2026-11-10T24:00"] {
        assert!(is_iso_datetime(ok), "{}", ok);
    }
    for bad in ["10/11/2026", "2026-02-30", "2026-11-10T25:00", "2026-11-10T08:00:00+24:00", "2026", ""] {
        assert!(!is_iso_datetime(bad), "{}", bad);
    }
}

#[test]
fn sub001_and_sub002_subgroups() {
    let mixed = vec![(Some(1), 1.0), (None, 2.0)];
    assert_eq!(build_subgroups(&mixed, None, false).unwrap_err().code, "SUB001");
    let items: Vec<(Option<i64>, f64)> = (0..7).map(|i| (None, i as f64)).collect();
    let (groups, notes) = build_subgroups(&items, Some(3), false).unwrap();
    assert_eq!(groups.len(), 2);
    assert_eq!(notes, vec!["SUB002 final subgroup of 1 dropped (size 3)"]);
    let many: Vec<(Option<i64>, f64)> = (0..22).map(|i| (None, i as f64)).collect();
    let big = build_subgroups(&many, Some(11), false).unwrap_err();
    assert_eq!(big.code, "SUB001");
    assert_eq!(big.message, "subgroup size must be 1 to 10");
}

#[test]
fn base001_baseline_rules() {
    let groups: Vec<Vec<f64>> = (0..30).map(|i| vec![i as f64]).collect();
    let low = compute_chart(&groups, None, 19).unwrap_err();
    assert_eq!(low.text(), "BASE001 baseline 19 is below the minimum 20");
    let short = compute_chart(&groups[..21], None, 25).unwrap_err();
    assert_eq!(short.text(), "BASE001 baseline 25 needs 25 subgroups or points, found 21");
    assert!(compute_chart(&groups, None, 20).is_ok());
}

#[test]
fn xbar_s_constants_match_formulas() {
    let want = [
        (5, 0.9399856029866257, 1.4272992929222161, 0.0, 2.088997868630279),
        (10, 0.9726592741215869, 0.9753500771452305, 0.28370555644199413, 1.7162944435580059),
        (25, 0.9896403755857051, 0.6062808418107418, 0.5647857094849194, 1.4352142905150806),
    ];
    for w in want.iter() {
        assert!((c::c4(w.0) - w.1).abs() < 1e-13, "c4 {}", w.0);
        assert!((c::a3(w.0) - w.2).abs() < 1e-12, "A3 {}", w.0);
        assert!((c::b3(w.0) - w.3).abs() < 1e-12, "B3 {}", w.0);
        assert!((c::b4(w.0) - w.4).abs() < 1e-12, "B4 {}", w.0);
    }
}

#[test]
fn python_number_text() {
    assert_eq!(py_repr(12.0), "12.0");
    assert_eq!(py_repr(0.1), "0.1");
    assert_eq!(py_repr(1e-7), "1e-07");
    assert_eq!(py_repr(1e20), "1e+20");
    assert_eq!(py_repr(1.5e300), "1.5e+300");
    assert_eq!(py_repr(0.0046209166666665675), "0.0046209166666665675");
    assert_eq!(fmt_g(100.0, 6), "100");
    assert_eq!(fmt_g(0.0150965347, 6), "0.0150965");
    assert_eq!(fmt_g(1234567.0, 6), "1.23457e+06");
    assert_eq!(fmt_g(0.00001234, 6), "1.234e-05");
    assert_eq!(fmt_g(9.9999996, 6), "10");
    assert_eq!(fmt_g(0.0, 6), "0");
}

#[test]
fn exact_sum_and_erfc() {
    assert_eq!(fsum(&[0.1; 10]), 1.0);
    assert_eq!(fsum(&[1e100, 1.0, -1e100]), 1.0);
    assert!((erfc(1.0) - 0.15729920705028513).abs() < 1e-15);
    assert!((erfc(3.0) / 2.209049699858544e-05 - 1.0).abs() < 1e-12);
    assert!((erfc(-0.5) - 1.5204998778130465).abs() < 1e-14);
}
