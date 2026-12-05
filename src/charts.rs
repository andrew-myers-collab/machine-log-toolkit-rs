//! Subgroups, baseline limits, and chart data for I-MR, X-bar/R, and X-bar/S.

use crate::constants as c;
use crate::num::{mean, stdev};
use crate::ToolError;

/// Center line and control limits of one chart panel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limits {
    pub cl: f64,
    pub ucl: f64,
    pub lcl: f64,
}

/// Chart data for one characteristic.
#[derive(Clone, Debug)]
pub struct Chart {
    /// "imr", "xbar-r", or "xbar-s".
    pub kind: String,
    pub subgroup_size: usize,
    /// X-bar or I values, one per subgroup or point.
    pub points: Vec<f64>,
    /// R, MR, or S values; for I-MR the first item is None.
    pub rpoints: Vec<Option<f64>>,
    /// Limits of the X-bar or I panel.
    pub x: Limits,
    /// Limits of the R, MR, or S panel.
    pub r: Limits,
    pub sigma_within: f64,
    pub sigma_rules: f64,
    /// All individual values in the chart.
    pub values: Vec<f64>,
}

impl Chart {
    /// Key of the second panel in the JSON export: "s" for X-bar/S, else "r".
    pub fn range_key(&self) -> String {
        if self.kind == "xbar-s" {
            "s".to_string()
        } else {
            "r".to_string()
        }
    }
}

/// The label in the text report.
pub fn type_label(kind: &str) -> String {
    match kind {
        "imr" => "I-MR".to_string(),
        "xbar-s" => "X-bar/S".to_string(),
        _ => "X-bar/R".to_string(),
    }
}

fn sub001(message: String) -> ToolError {
    ToolError::new("SUB001", message)
}

/// Group values. `items` holds (subgroup number, value) in file order.
/// Return the groups and the notes (SUB002). `allow_large` accepts sizes up to 25 (X-bar/S).
pub fn build_subgroups(
    items: &[(Option<i64>, f64)],
    size: Option<i64>,
    allow_large: bool,
) -> Result<(Vec<Vec<f64>>, Vec<String>), ToolError> {
    let mut notes: Vec<String> = Vec::new();
    let with_sg = items.iter().filter(|it| it.0.is_some()).count();
    let mut groups: Vec<Vec<f64>> = Vec::new();
    if !items.is_empty() && with_sg == items.len() {
        // Group by subgroup number, in order of first appearance.
        let mut keys: Vec<i64> = Vec::new();
        for it in items.iter() {
            let k = it.0.unwrap_or(0);
            match keys.iter().position(|x| *x == k) {
                Some(p) => groups[p].push(it.1),
                None => {
                    keys.push(k);
                    groups.push(vec![it.1]);
                }
            }
        }
    } else if with_sg > 0 {
        return Err(sub001("some records have a subgroup number and some do not".to_string()));
    } else {
        // Size 0 or no size gives 1; a negative size gives no groups.
        let n = match size {
            None => 1,
            Some(0) => 1,
            Some(v) => v,
        };
        if n > 0 {
            let n = n as usize;
            let mut i = 0;
            while i < items.len() {
                let end = if i + n < items.len() { i + n } else { items.len() };
                groups.push(items[i..end].iter().map(|it| it.1).collect());
                i += n;
            }
        }
    }
    if groups.len() > 1 {
        let first = groups[0].len();
        let last = groups[groups.len() - 1].len();
        let all_equal = groups[..groups.len() - 1].iter().all(|g| g.len() == first);
        if last < first && all_equal {
            notes.push(format!("SUB002 final subgroup of {} dropped (size {})", last, first));
            groups.pop();
        }
    }
    let mut sizes: Vec<usize> = groups.iter().map(|g| g.len()).collect();
    sizes.sort();
    sizes.dedup();
    if sizes.len() > 1 {
        let text: Vec<String> = sizes.iter().map(|s| s.to_string()).collect();
        return Err(sub001(format!("subgroup sizes differ: [{}]", text.join(", "))));
    }
    let top = if allow_large { c::MAX_SUBGROUP_S } else { c::MAX_SUBGROUP };
    if groups.is_empty() || sizes[0] < c::MIN_SUBGROUP || sizes[0] > top {
        return Err(sub001(format!("subgroup size must be {} to {}", c::MIN_SUBGROUP, top)));
    }
    Ok((groups, notes))
}

fn range_of(g: &[f64]) -> f64 {
    let mut lo = g[0];
    let mut hi = g[0];
    for v in g.iter() {
        if *v < lo {
            lo = *v;
        }
        if *v > hi {
            hi = *v;
        }
    }
    hi - lo
}

/// Build chart data. Limits come from the first `baseline` subgroups or points only.
pub fn compute_chart(groups: &[Vec<f64>], chart_type: Option<&str>, baseline: i64) -> Result<Chart, ToolError> {
    let n = groups[0].len();
    let kind: String = match chart_type {
        Some(t) => t.to_string(),
        None => (if n == 1 { "imr" } else { "xbar-r" }).to_string(),
    };
    if kind == "imr" && n != 1 {
        return Err(sub001(format!("I-MR needs subgroup size 1, found {}", n)));
    }
    if kind == "xbar-r" && n < 2 {
        return Err(sub001("X-bar/R needs subgroup size 2 to 10".to_string()));
    }
    if kind == "xbar-s" && !(2..=c::MAX_SUBGROUP_S).contains(&n) {
        return Err(sub001(format!("X-bar/S needs subgroup size 2 to {}", c::MAX_SUBGROUP_S)));
    }
    if kind == "xbar-r" && n > c::MAX_SUBGROUP {
        return Err(sub001(format!("X-bar/R needs subgroup size 2 to {}", c::MAX_SUBGROUP)));
    }
    if baseline < c::BASELINE_MIN {
        return Err(ToolError::new(
            "BASE001",
            format!("baseline {} is below the minimum {}", baseline, c::BASELINE_MIN),
        ));
    }
    if (groups.len() as i64) < baseline {
        return Err(ToolError::new(
            "BASE001",
            format!(
                "baseline {} needs {} subgroups or points, found {}",
                baseline,
                baseline,
                groups.len()
            ),
        ));
    }
    let b = baseline as usize;
    let values: Vec<f64> = groups.iter().flat_map(|g| g.iter().copied()).collect();
    if kind == "imr" {
        let points: Vec<f64> = groups.iter().map(|g| g[0]).collect();
        let mut rpoints: Vec<Option<f64>> = vec![None];
        for i in 1..points.len() {
            rpoints.push(Some((points[i] - points[i - 1]).abs()));
        }
        let base = &points[..b];
        let cl = mean(base);
        let mrs: Vec<f64> = (1..base.len()).map(|i| (base[i] - base[i - 1]).abs()).collect();
        let mrbar = mean(&mrs);
        let sigma = mrbar / c::MR_D2;
        let e2 = c::e2();
        return Ok(Chart {
            kind,
            subgroup_size: n,
            points,
            rpoints,
            x: Limits {
                cl,
                ucl: cl + e2 * mrbar,
                lcl: cl - e2 * mrbar,
            },
            r: Limits {
                cl: mrbar,
                ucl: c::MR_D4 * mrbar,
                lcl: c::MR_D3 * mrbar,
            },
            sigma_within: sigma,
            sigma_rules: sigma,
            values,
        });
    }
    let points: Vec<f64> = groups.iter().map(|g| mean(g)).collect();
    let base_means: Vec<f64> = points[..b].to_vec();
    let xbb = mean(&base_means);
    if kind == "xbar-s" {
        let rpoints: Vec<Option<f64>> = groups.iter().map(|g| Some(stdev(g))).collect();
        let sds: Vec<f64> = groups[..b].iter().map(|g| stdev(g)).collect();
        let sbar = mean(&sds);
        let a3 = c::a3(n);
        return Ok(Chart {
            kind,
            subgroup_size: n,
            points,
            rpoints,
            x: Limits {
                cl: xbb,
                ucl: xbb + a3 * sbar,
                lcl: xbb - a3 * sbar,
            },
            r: Limits {
                cl: sbar,
                ucl: c::b4(n) * sbar,
                lcl: c::b3(n) * sbar,
            },
            sigma_within: sbar / c::c4(n),
            sigma_rules: a3 * sbar / 3.0,
            values,
        });
    }
    let rpoints: Vec<Option<f64>> = groups.iter().map(|g| Some(range_of(g))).collect();
    let ranges: Vec<f64> = groups[..b].iter().map(|g| range_of(g)).collect();
    let rbar = mean(&ranges);
    Ok(Chart {
        kind,
        subgroup_size: n,
        points,
        rpoints,
        x: Limits {
            cl: xbb,
            ucl: xbb + c::A2[n] * rbar,
            lcl: xbb - c::A2[n] * rbar,
        },
        r: Limits {
            cl: rbar,
            ucl: c::D4[n] * rbar,
            lcl: c::D3[n] * rbar,
        },
        sigma_within: rbar / c::D2[n],
        sigma_rules: c::A2[n] * rbar / 3.0,
        values,
    })
}
