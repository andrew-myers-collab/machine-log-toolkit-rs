//! Western Electric rules WE1 to WE4, WE1R and WE1S, and Nelson rules NEL1 to NEL8.
//! Indexes are 1-based.

use crate::constants as c;
use crate::json::Json;

pub const RULE_ORDER: [&str; 14] = [
    "WE1", "WE2", "WE3", "WE4", "WE1R", "WE1S", "NEL1", "NEL2", "NEL3", "NEL4", "NEL5", "NEL6", "NEL7", "NEL8",
];

/// One rule hit. A run hit has a run length; its index is the first point of the run.
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub rule: String,
    pub index: usize,
    pub run_length: Option<usize>,
    pub side: Option<String>,
}

impl Hit {
    pub fn at(rule: &str, index: usize, side: Option<&str>) -> Hit {
        Hit {
            rule: rule.to_string(),
            index,
            run_length: None,
            side: side.map(|s| s.to_string()),
        }
    }

    pub fn run(rule: &str, first_index: usize, run_length: usize, side: Option<String>) -> Hit {
        Hit {
            rule: rule.to_string(),
            index: first_index,
            run_length: Some(run_length),
            side,
        }
    }

    /// JSON object with the same keys and key order as the original export.
    pub fn to_json(&self) -> Json {
        let side = match &self.side {
            Some(s) => Json::Str(s.clone()),
            None => Json::Null,
        };
        match self.run_length {
            Some(len) => Json::obj(vec![
                ("rule", Json::str(&self.rule)),
                ("first_index", Json::Int(self.index as i64)),
                ("run_length", Json::Int(len as i64)),
                ("side", side),
            ]),
            None => Json::obj(vec![
                ("rule", Json::str(&self.rule)),
                ("index", Json::Int(self.index as i64)),
                ("side", side),
            ]),
        }
    }

    /// Text in the report line: "WE1 at 30" or "WE4 from 50 (run 8)".
    pub fn text(&self) -> String {
        match self.run_length {
            Some(len) => format!("{} from {} (run {})", self.rule, self.index, len),
            None => format!("{} at {}", self.rule, self.index),
        }
    }
}

/// Place of a rule in RULE_ORDER.
pub fn rule_rank(rule: &str) -> usize {
    for (i, r) in RULE_ORDER.iter().enumerate() {
        if *r == rule {
            return i;
        }
    }
    RULE_ORDER.len()
}

/// Sort by position, then by rule order. The sort is stable.
pub fn sort_hits(hits: &mut [Hit]) {
    hits.sort_by_key(|h| (h.index, rule_rank(&h.rule)));
}

/// k of m consecutive points beyond cl +/- dist on one side.
/// Report the last qualifying point of each firing window, once.
fn k_of_m(points: &[f64], cl: f64, dist: f64, k: usize, m: usize, rule: &str) -> Vec<Hit> {
    let mut hits: Vec<Hit> = Vec::new();
    let sides: [(&str, f64); 2] = [("upper", 1.0), ("lower", -1.0)];
    for s in 0..2 {
        let side = sides[s].0;
        let sign = sides[s].1;
        let beyond: Vec<bool> = points.iter().map(|x| sign * (*x - cl) > dist).collect();
        if points.len() < m {
            continue;
        }
        for end in (m - 1)..points.len() {
            let mut count = 0;
            let mut last = 0;
            for i in (end + 1 - m)..=end {
                if beyond[i] {
                    count += 1;
                    last = i;
                }
            }
            if count >= k {
                let index = last + 1;
                let known = hits.iter().any(|h| h.index == index && h.side.as_deref() == Some(side));
                if !known {
                    hits.push(Hit::at(rule, index, Some(side)));
                }
            }
        }
    }
    hits
}

/// One point beyond UCL or LCL. A point on a limit is not beyond it.
fn beyond_limits(points: &[f64], ucl: f64, lcl: f64, rule: &str) -> Vec<Hit> {
    let mut hits: Vec<Hit> = Vec::new();
    for (i, x) in points.iter().enumerate() {
        if *x > ucl {
            hits.push(Hit::at(rule, i + 1, Some("upper")));
        } else if *x < lcl {
            hits.push(Hit::at(rule, i + 1, Some("lower")));
        }
    }
    hits
}

fn side_of(x: f64, cl: f64) -> Option<String> {
    if x > cl {
        Some("upper".to_string())
    } else if x < cl {
        Some("lower".to_string())
    } else {
        None
    }
}

/// WE4: runs of 8 or more points on one side of CL. A point on CL ends a run.
fn we4(points: &[f64], cl: f64) -> Vec<Hit> {
    let mut hits: Vec<Hit> = Vec::new();
    let mut side: Option<String> = None;
    let mut start = 0;
    let mut length = 0;
    for (i, x) in points.iter().enumerate() {
        let s = side_of(*x, cl);
        if s.is_some() && s == side {
            length += 1;
        } else {
            if side.is_some() && length >= c::WE4_RUN {
                hits.push(Hit::run("WE4", start + 1, length, side.clone()));
            }
            side = s;
            start = i;
            length = 1;
        }
    }
    if side.is_some() && length >= c::WE4_RUN {
        hits.push(Hit::run("WE4", start + 1, length, side.clone()));
    }
    hits
}

/// Run WE1 to WE4 on the X-bar or I points. WE1 uses the chart limits.
pub fn we_rules(points: &[f64], cl: f64, sigma: f64, ucl: f64, lcl: f64) -> Vec<Hit> {
    let mut hits = beyond_limits(points, ucl, lcl, "WE1");
    hits.extend(k_of_m(points, cl, c::WE2_SIGMA * sigma, c::WE2_K, c::WE2_M, "WE2"));
    hits.extend(k_of_m(points, cl, c::WE3_SIGMA * sigma, c::WE3_K, c::WE3_M, "WE3"));
    hits.extend(we4(points, cl));
    sort_hits(&mut hits);
    hits
}

/// WE1 on the R, MR, or S panel: a point beyond UCL. None items are skipped.
pub fn we1_range(rpoints: &[Option<f64>], ucl: f64, rule: &str) -> Vec<Hit> {
    let mut hits: Vec<Hit> = Vec::new();
    for (i, r) in rpoints.iter().enumerate() {
        if let Some(v) = r {
            if *v > ucl {
                hits.push(Hit::at(rule, i + 1, None));
            }
        }
    }
    hits
}

/// Maximal runs of one equal key (None breaks a run). One hit per run: first index and length.
/// `extra` adds points to the length (a run of N steps spans N + 1 points).
/// With `keep_side`, the key is the side of the hit.
fn runs(keys: &[Option<String>], min_len: usize, rule: &str, extra: usize, keep_side: bool) -> Vec<Hit> {
    let mut hits: Vec<Hit> = Vec::new();
    let mut start = 0;
    for i in 0..=keys.len() {
        if i < keys.len() && keys[i].is_some() && i > start && keys[i] == keys[start] {
            continue;
        }
        if start < keys.len() && keys[start].is_some() && i - start + extra >= min_len {
            let side = if keep_side { keys[start].clone() } else { None };
            hits.push(Hit::run(rule, start + 1, i - start + extra, side));
        }
        start = i;
    }
    hits
}

/// Run the Nelson rules NEL1 to NEL8 on the X-bar or I points.
pub fn nelson_rules(points: &[f64], cl: f64, sigma: f64) -> Vec<Hit> {
    let mut hits = beyond_limits(points, cl + c::NEL1_SIGMA * sigma, cl - c::NEL1_SIGMA * sigma, "NEL1");
    let sides: Vec<Option<String>> = points.iter().map(|x| side_of(*x, cl)).collect();
    hits.extend(runs(&sides, c::NEL2_RUN, "NEL2", 0, true));
    let steps: Vec<f64> = (1..points.len()).map(|i| points[i] - points[i - 1]).collect();
    let dirs: Vec<Option<String>> = steps
        .iter()
        .map(|d| {
            if *d > 0.0 {
                Some("rising".to_string())
            } else if *d < 0.0 {
                Some("falling".to_string())
            } else {
                None
            }
        })
        .collect();
    hits.extend(runs(&dirs, c::NEL3_RUN, "NEL3", 1, true));
    // An alternating chain has sign(step) * (-1)^j constant.
    let mut alt: Vec<Option<String>> = Vec::new();
    for (j, d) in steps.iter().enumerate() {
        if *d == 0.0 {
            alt.push(None);
        } else {
            let up = *d > 0.0;
            let odd = j % 2 == 1;
            alt.push(Some((up != odd).to_string()));
        }
    }
    hits.extend(runs(&alt, c::NEL4_RUN, "NEL4", 1, false));
    hits.extend(k_of_m(points, cl, c::NEL5_SIGMA * sigma, c::NEL5_K, c::NEL5_M, "NEL5"));
    hits.extend(k_of_m(points, cl, c::NEL6_SIGMA * sigma, c::NEL6_K, c::NEL6_M, "NEL6"));
    let inside: Vec<Option<String>> = points
        .iter()
        .map(|x| if (*x - cl).abs() < c::NEL7_SIGMA * sigma { Some("in".to_string()) } else { None })
        .collect();
    hits.extend(runs(&inside, c::NEL7_RUN, "NEL7", 0, false));
    let outside: Vec<Option<String>> = points
        .iter()
        .map(|x| if (*x - cl).abs() > c::NEL8_SIGMA * sigma { Some("out".to_string()) } else { None })
        .collect();
    hits.extend(runs(&outside, c::NEL8_RUN, "NEL8", 0, false));
    sort_hits(&mut hits);
    hits
}
