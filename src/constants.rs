//! All chart constants and thresholds. No other module holds a constant value.
//!
//! Factors for X-bar/R: D. C. Montgomery, Introduction to Statistical Quality Control
//! (table of factors for control charts). The ISO 7870-2 tables agree.

/// Factors for subgroup size n = 2 to 10, indexed by n. Index 0 and 1 are not used.
pub const A2: [f64; 11] = [0.0, 0.0, 1.880, 1.023, 0.729, 0.577, 0.483, 0.419, 0.373, 0.337, 0.308];
pub const D3: [f64; 11] = [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.076, 0.136, 0.184, 0.223];
pub const D4: [f64; 11] = [0.0, 0.0, 3.267, 2.574, 2.282, 2.114, 2.004, 1.924, 1.864, 1.816, 1.777];
pub const D2: [f64; 11] = [0.0, 0.0, 1.128, 1.693, 2.059, 2.326, 2.534, 2.704, 2.847, 2.970, 3.078];

/// I-MR uses moving ranges of two points (n = 2). E2 = 3 / d2 (about 2.660).
pub fn e2() -> f64 {
    3.0 / D2[2]
}
pub const MR_D2: f64 = 1.128;
pub const MR_D3: f64 = 0.0;
pub const MR_D4: f64 = 3.267;

/// Gamma(m / 2) for m >= 1, exact recursion from Gamma(1) = 1 and Gamma(1/2) = sqrt(pi).
fn gamma_half(m: usize) -> f64 {
    let mut r;
    let mut a;
    if m % 2 == 0 {
        r = 1.0;
        a = 1.0;
    } else {
        r = std::f64::consts::PI.sqrt();
        a = 0.5;
    }
    let target = m as f64 / 2.0;
    while a < target - 0.25 {
        r *= a;
        a += 1.0;
    }
    r
}

/// c4(n) = sqrt(2 / (n - 1)) Gamma(n / 2) / Gamma((n - 1) / 2), for n = 2 to 25.
pub fn c4(n: usize) -> f64 {
    (2.0 / (n as f64 - 1.0)).sqrt() * gamma_half(n) / gamma_half(n - 1)
}

/// A3 = 3 / (c4 sqrt n).
pub fn a3(n: usize) -> f64 {
    3.0 / (c4(n) * (n as f64).sqrt())
}

/// B3 = max(0, 1 - 3 sqrt(1 - c4^2) / c4).
pub fn b3(n: usize) -> f64 {
    let c = c4(n);
    let v = 1.0 - 3.0 * (1.0 - c * c).sqrt() / c;
    if v > 0.0 {
        v
    } else {
        0.0
    }
}

/// B4 = 1 + 3 sqrt(1 - c4^2) / c4.
pub fn b4(n: usize) -> f64 {
    let c = c4(n);
    1.0 + 3.0 * (1.0 - c * c).sqrt() / c
}

// Subgroup size limits for the charts.
pub const MIN_SUBGROUP: usize = 1;
pub const MAX_SUBGROUP: usize = 10;
pub const MAX_SUBGROUP_S: usize = 25; // only with --type xbar-s

// Baseline: number of subgroups or points that set the limits.
pub const BASELINE_DEFAULT: i64 = 25;
pub const BASELINE_MIN: i64 = 20;

// Western Electric rules (1956 handbook).
pub const WE1_SIGMA: f64 = 3.0;
pub const WE2_SIGMA: f64 = 2.0;
pub const WE2_K: usize = 2;
pub const WE2_M: usize = 3;
pub const WE3_SIGMA: f64 = 1.0;
pub const WE3_K: usize = 4;
pub const WE3_M: usize = 5;
pub const WE4_RUN: usize = 8;

// Nelson rules (Nelson, J. Quality Technology 16(4), 1984).
pub const NEL1_SIGMA: f64 = 3.0;
pub const NEL2_RUN: usize = 9;
pub const NEL3_RUN: usize = 6;
pub const NEL4_RUN: usize = 14;
pub const NEL5_SIGMA: f64 = 2.0;
pub const NEL5_K: usize = 2;
pub const NEL5_M: usize = 3;
pub const NEL6_SIGMA: f64 = 1.0;
pub const NEL6_K: usize = 4;
pub const NEL6_M: usize = 5;
pub const NEL7_RUN: usize = 15;
pub const NEL7_SIGMA: f64 = 1.0;
pub const NEL8_RUN: usize = 8;
pub const NEL8_SIGMA: f64 = 1.0;

// Assumption checks (--assumptions).
pub const DAT_MIN_N: usize = 8;
pub const AD_STAR_CRIT: f64 = 0.752; // 5 % critical value, estimated mean and s
pub const R1_SIGMAS: f64 = 2.0; // DAT002 when |r1| > R1_SIGMAS / sqrt(n)

// Attribute charts (p and u).
pub const ATT_BASELINE_DEFAULT: i64 = 20;
pub const ATT_SIGMA: f64 = 3.0;

// Capability thresholds.
pub const CPK_WARN: f64 = 1.33; // CAP001 below this
pub const CPK_FAIL: f64 = 1.00; // CAP002 below this
