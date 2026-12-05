//! Capability indices (Cp, Cpk, Pp, Ppk) and the assumption checks (normality, independence).

use crate::constants as c;
use crate::json::Json;
use crate::num::{fmt_f, mean, neumaier_sum, normal_cdf, stdev};

/// Capability indices. An index is None when its sigma is 0.
#[derive(Clone, Debug, PartialEq)]
pub struct Capability {
    pub mean: f64,
    pub cp: Option<f64>,
    pub cpk: Option<f64>,
    pub pp: Option<f64>,
    pub ppk: Option<f64>,
}

impl Capability {
    pub fn to_json(&self) -> Json {
        Json::obj(vec![
            ("mean", Json::Float(self.mean)),
            ("cp", Json::opt_float(self.cp)),
            ("cpk", Json::opt_float(self.cpk)),
            ("pp", Json::opt_float(self.pp)),
            ("ppk", Json::opt_float(self.ppk)),
        ])
    }
}

/// Cp and Cpk use sigma_within; Pp and Ppk use s of all values. Return the indices and
/// the flags CAP001 (Cpk < 1.33), CAP002 (Cpk < 1.00, in place of CAP001), CAP003 (mean outside).
pub fn capability(values: &[f64], sigma_within: f64, lsl: f64, usl: f64) -> (Capability, Vec<String>) {
    let m = mean(values);
    let s = if values.len() > 1 { stdev(values) } else { 0.0 };
    let near = if usl - m < m - lsl { usl - m } else { m - lsl };
    let within = sigma_within > 0.0;
    let overall = s > 0.0;
    let cap = Capability {
        mean: m,
        cp: if within { Some((usl - lsl) / (6.0 * sigma_within)) } else { None },
        cpk: if within { Some(near / (3.0 * sigma_within)) } else { None },
        pp: if overall { Some((usl - lsl) / (6.0 * s)) } else { None },
        ppk: if overall { Some(near / (3.0 * s)) } else { None },
    };
    let mut flags: Vec<String> = Vec::new();
    if let Some(k) = cap.cpk {
        if k < c::CPK_FAIL {
            flags.push("CAP002".to_string());
        } else if k < c::CPK_WARN {
            flags.push("CAP001".to_string());
        }
    }
    if !(lsl <= m && m <= usl) {
        flags.push("CAP003".to_string());
    }
    (cap, flags)
}

/// Result of the assumption checks for one characteristic.
#[derive(Clone, Debug, PartialEq)]
pub struct Assumptions {
    pub ad_star: Option<f64>,
    pub r1: Option<f64>,
    pub flags: Vec<String>,
}

impl Assumptions {
    pub fn to_json(&self) -> Json {
        let flags: Vec<Json> = self.flags.iter().map(|f| Json::str(f)).collect();
        Json::obj(vec![
            ("ad_star", Json::opt_float(self.ad_star)),
            ("r1", Json::opt_float(self.r1)),
            ("flags", Json::Arr(flags)),
        ])
    }

    /// The report line, for example "  assumptions  AD* 0.41  r1 0.12".
    pub fn line(&self) -> String {
        if self.flags.len() == 1 && self.flags[0] == "DAT003" {
            return "  assumptions  DAT003 too few points".to_string();
        }
        let f = |v: Option<f64>| -> String {
            match v {
                Some(x) => fmt_f(x, 2),
                None => "n/a".to_string(),
            }
        };
        let mut parts: Vec<String> = vec![format!("AD* {}", f(self.ad_star)), format!("r1 {}", f(self.r1))];
        parts.extend(self.flags.iter().cloned());
        format!("  assumptions  {}", parts.join("  "))
    }
}

const TINY: f64 = 1e-300; // keeps ln() finite when a tail probability rounds to 0

/// Anderson-Darling AD* for a normal fit with estimated mean and s. None when s is 0.
pub fn anderson_darling(values: &[f64]) -> Option<f64> {
    let n = values.len();
    let s = stdev(values);
    if s == 0.0 {
        return None;
    }
    let m = mean(values);
    let mut z: Vec<f64> = values.iter().map(|v| (*v - m) / s).collect();
    z.sort_by(|a, b| a.total_cmp(b));
    let mut terms: Vec<f64> = Vec::new();
    for i in 1..=n {
        let lower = normal_cdf(z[i - 1]);
        let upper = 1.0 - normal_cdf(z[n - i]);
        let lower = if lower > TINY { lower } else { TINY };
        let upper = if upper > TINY { upper } else { TINY };
        terms.push((2 * i - 1) as f64 * (lower.ln() + upper.ln()));
    }
    let total = neumaier_sum(&terms);
    let nf = n as f64;
    let a2 = -nf - total / nf;
    Some(a2 * (1.0 + 0.75 / nf + 2.25 / (nf * nf)))
}

/// Lag-1 autocorrelation r1. None when all values are equal.
pub fn lag1(values: &[f64]) -> Option<f64> {
    let m = mean(values);
    let sq: Vec<f64> = values.iter().map(|x| (*x - m) * (*x - m)).collect();
    let den = neumaier_sum(&sq);
    if den == 0.0 {
        return None;
    }
    let prods: Vec<f64> = (1..values.len()).map(|i| (values[i - 1] - m) * (values[i] - m)).collect();
    Some(neumaier_sum(&prods) / den)
}

/// The checks on the points in time order: DAT001 (AD* above 0.752), DAT002 (|r1| above
/// 2 / sqrt(n)), DAT003 (fewer than 8 points; the checks are skipped).
pub fn assumptions(points: &[f64]) -> Assumptions {
    let n = points.len();
    if n < c::DAT_MIN_N {
        return Assumptions {
            ad_star: None,
            r1: None,
            flags: vec!["DAT003".to_string()],
        };
    }
    let ad = anderson_darling(points);
    let r1 = lag1(points);
    let mut flags: Vec<String> = Vec::new();
    if let Some(a) = ad {
        if a > c::AD_STAR_CRIT {
            flags.push("DAT001".to_string());
        }
    }
    if let Some(r) = r1 {
        if r.abs() > c::R1_SIGMAS / (n as f64).sqrt() {
            flags.push("DAT002".to_string());
        }
    }
    Assumptions { ad_star: ad, r1, flags }
}
