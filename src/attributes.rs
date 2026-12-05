//! Attribute control charts: p (fraction nonconforming) and u (defects per unit).

use crate::constants as c;
use crate::json::Json;
use crate::num::{neumaier_sum, py_repr};
use crate::parsers::{py_float, split_csv_line, split_lines};
use crate::ToolError;

/// One period: name, count, and size. The size stays an integer when it is a whole number.
#[derive(Clone, Debug, PartialEq)]
pub struct AttrRow {
    pub period: String,
    pub count: i64,
    pub size: f64,
    pub size_is_int: bool,
}

impl AttrRow {
    fn size_json(&self) -> Json {
        if self.size_is_int {
            Json::Int(self.size as i64)
        } else {
            Json::Float(self.size)
        }
    }
}

/// One plotted period.
#[derive(Clone, Debug, PartialEq)]
pub struct AttrPoint {
    pub row: AttrRow,
    pub value: f64,
    pub ucl: f64,
    pub lcl: f64,
}

/// ATT1: a point beyond a limit.
#[derive(Clone, Debug, PartialEq)]
pub struct AttrFinding {
    pub index: usize,
    pub period: String,
    pub side: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AttrChart {
    pub kind: String,
    pub baseline: i64,
    pub center: f64,
    pub points: Vec<AttrPoint>,
    pub findings: Vec<AttrFinding>,
}

fn whole(x: f64) -> bool {
    x.is_finite() && x.fract() == 0.0
}

/// Read the text of a `period,count,size` file. Codes: ATT001 to ATT004.
pub fn parse_attr(text: &str, chart_type: &str) -> Result<Vec<AttrRow>, ToolError> {
    let body = text.strip_prefix('\u{feff}').unwrap_or(text);
    let rows: Vec<Vec<String>> = split_lines(body).iter().map(|l| split_csv_line(l)).collect();
    let header_ok = match rows.first() {
        Some(h) => {
            let cols: Vec<String> = h.iter().map(|x| x.trim().to_string()).collect();
            cols == vec!["period".to_string(), "count".to_string(), "size".to_string()]
        }
        None => false,
    };
    if !header_ok {
        return Err(ToolError::new("ATT004", "header must be period,count,size".to_string()));
    }
    let mut out: Vec<AttrRow> = Vec::new();
    for (k, row) in rows.iter().enumerate().skip(1) {
        let no = k + 1;
        if row.is_empty() {
            continue;
        }
        if row.len() != 3 || row[0].trim().is_empty() {
            return Err(ToolError::new("ATT004", format!("line {}: expected period,count,size", no)));
        }
        let (count, size) = match (py_float(&row[1]), py_float(&row[2])) {
            (Some(a), Some(b)) => (a, b),
            _ => {
                return Err(ToolError::new(
                    "ATT004",
                    format!("line {}: count and size must be numbers", no),
                ))
            }
        };
        if !count.is_finite() || !size.is_finite() {
            return Err(ToolError::new("ATT004", format!("line {}: count and size must be finite", no)));
        }
        if count < 0.0 || !whole(count) {
            return Err(ToolError::new(
                "ATT002",
                format!("line {}: count {} is negative or not an integer", no, row[1].trim()),
            ));
        }
        if size <= 0.0 {
            return Err(ToolError::new(
                "ATT003",
                format!("line {}: size {} must be above 0", no, row[2].trim()),
            ));
        }
        if chart_type == "p" && count > size {
            return Err(ToolError::new(
                "ATT001",
                format!("line {}: count {} is above size {}", no, count as i64, row[2].trim()),
            ));
        }
        out.push(AttrRow {
            period: row[0].trim().to_string(),
            count: count as i64,
            size,
            size_is_int: whole(size),
        });
    }
    Ok(out)
}

/// Center line from the baseline periods, then a value and a limit pair for every period.
pub fn attr_chart(data: &[AttrRow], chart_type: &str, baseline: i64) -> Result<AttrChart, ToolError> {
    if baseline < c::BASELINE_MIN {
        return Err(ToolError::new(
            "BASE001",
            format!("baseline {} is below the minimum {}", baseline, c::BASELINE_MIN),
        ));
    }
    if (data.len() as i64) < baseline {
        return Err(ToolError::new(
            "BASE001",
            format!("baseline {} needs {} periods, found {}", baseline, baseline, data.len()),
        ));
    }
    let base = &data[..baseline as usize];
    let count_sum: i64 = base.iter().map(|d| d.count).sum();
    let size_sum: f64 = if base.iter().all(|d| d.size_is_int) {
        let total: i64 = base.iter().map(|d| d.size as i64).sum();
        total as f64
    } else {
        let sizes: Vec<f64> = base.iter().map(|d| d.size).collect();
        neumaier_sum(&sizes)
    };
    let center = count_sum as f64 / size_sum;
    let mut points: Vec<AttrPoint> = Vec::new();
    let mut findings: Vec<AttrFinding> = Vec::new();
    for (i, d) in data.iter().enumerate() {
        let value = d.count as f64 / d.size;
        let spread = if chart_type == "p" { center * (1.0 - center) } else { center };
        let width = c::ATT_SIGMA * (spread / d.size).sqrt();
        let ucl = center + width;
        let low = center - width;
        let lcl = if low > 0.0 { low } else { 0.0 };
        if value > ucl {
            findings.push(AttrFinding {
                index: i + 1,
                period: d.period.clone(),
                side: "upper".to_string(),
            });
        } else if value < lcl {
            findings.push(AttrFinding {
                index: i + 1,
                period: d.period.clone(),
                side: "lower".to_string(),
            });
        }
        points.push(AttrPoint {
            row: d.clone(),
            value,
            ucl,
            lcl,
        });
    }
    Ok(AttrChart {
        kind: chart_type.to_string(),
        baseline,
        center,
        points,
        findings,
    })
}

/// The mlt-attributes/1 export object (fixed key order).
pub fn attr_json(chart: &AttrChart, source: &str) -> Json {
    let mut points: Vec<Json> = Vec::new();
    for p in chart.points.iter() {
        points.push(Json::obj(vec![
            ("period", Json::str(&p.row.period)),
            ("count", Json::Int(p.row.count)),
            ("size", p.row.size_json()),
            ("value", Json::Float(p.value)),
            ("ucl", Json::Float(p.ucl)),
            ("lcl", Json::Float(p.lcl)),
        ]));
    }
    let mut findings: Vec<Json> = Vec::new();
    for f in chart.findings.iter() {
        findings.push(Json::obj(vec![
            ("rule", Json::str("ATT1")),
            ("index", Json::Int(f.index as i64)),
            ("period", Json::str(&f.period)),
            ("side", Json::str(&f.side)),
        ]));
    }
    Json::obj(vec![
        ("schema", Json::str("mlt-attributes/1")),
        ("source", Json::str(source)),
        ("type", Json::str(&chart.kind)),
        ("baseline", Json::Int(chart.baseline)),
        ("center", Json::Float(chart.center)),
        ("points", Json::Arr(points)),
        ("findings", Json::Arr(findings)),
    ])
}

/// Short text of a size for messages (Python str of int or float).
pub fn size_text(row: &AttrRow) -> String {
    if row.size_is_int {
        (row.size as i64).to_string()
    } else {
        py_repr(row.size)
    }
}
