//! Read CSV, JSONL, and key=value machine logs into one record type. Bad lines get a LOG code.

use crate::json::{self, Json};
use crate::num::py_repr;
use std::collections::HashSet;

/// One accepted measurement.
#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    pub ts: String,
    pub machine: String,
    pub characteristic: String,
    pub subgroup: Option<i64>,
    pub value: f64,
}

/// One rejected line: line number (1-based), code, and message.
#[derive(Clone, Debug, PartialEq)]
pub struct LineError {
    pub line: usize,
    pub code: String,
    pub message: String,
}

/// The result of a parse.
#[derive(Clone, Debug)]
pub struct LogData {
    pub records: Vec<Record>,
    pub errors: Vec<LineError>,
    pub format: String,
}

pub const CSV_HEADER: [&str; 5] = ["timestamp", "machine", "characteristic", "subgroup", "value"];

/// The five raw fields of a line. None means absent or JSON null.
struct Fields {
    ts: Option<Json>,
    machine: Option<Json>,
    chr: Option<Json>,
    sg: Option<Json>,
    value: Option<Json>,
}

type LineResult<T> = Result<T, (String, String)>;

fn fail<T>(code: &str, message: String) -> LineResult<T> {
    Err((code.to_string(), message))
}

/// Format of the first non-blank line: "{" gives jsonl, "=" gives kv, else csv.
pub fn detect_format(lines: &[String]) -> String {
    for line in lines.iter() {
        let text = line.trim();
        if text.is_empty() {
            continue;
        }
        if text.starts_with('{') {
            return "jsonl".to_string();
        }
        if text.contains('=') {
            return "kv".to_string();
        }
        return "csv".to_string();
    }
    "csv".to_string()
}

/// Split text into lines on LF, CRLF, or CR.
pub fn split_lines(text: &str) -> Vec<String> {
    let clean = text.replace("\r\n", "\n").replace('\r', "\n");
    clean.lines().map(|l| l.to_string()).collect()
}

/// Python repr() of a str.
pub fn py_repr_str(text: &str) -> String {
    let q = if text.contains('\'') && !text.contains('"') { '"' } else { '\'' };
    let mut out = String::new();
    out.push(q);
    for c in text.chars() {
        let code = c as u32;
        if c == q || c == '\\' {
            out.push('\\');
            out.push(c);
        } else if c == '\n' {
            out.push_str("\\n");
        } else if c == '\r' {
            out.push_str("\\r");
        } else if c == '\t' {
            out.push_str("\\t");
        } else if code < 0x20 || code == 0x7f {
            out.push_str(&format!("\\x{:02x}", code));
        } else {
            out.push(c);
        }
    }
    out.push(q);
    out
}

/// Python repr() of a value read from JSON.
pub fn py_repr_json(v: &Json) -> String {
    match v {
        Json::Null => "None".to_string(),
        Json::Bool(b) => (if *b { "True" } else { "False" }).to_string(),
        Json::Int(n) => n.to_string(),
        Json::Float(x) => py_repr(*x),
        Json::Str(s) => py_repr_str(s),
        Json::Arr(items) => {
            let parts: Vec<String> = items.iter().map(py_repr_json).collect();
            format!("[{}]", parts.join(", "))
        }
        Json::Obj(items) => {
            let mut parts: Vec<String> = Vec::new();
            for item in items.iter() {
                parts.push(format!("{}: {}", py_repr_str(&item.0), py_repr_json(&item.1)));
            }
            format!("{{{}}}", parts.join(", "))
        }
    }
}

/// Python str() of a value read from JSON.
fn py_str(v: &Json) -> String {
    match v {
        Json::Str(s) => s.clone(),
        other => py_repr_json(other),
    }
}

/// Remove underscores that stand between two digits; None if an underscore is anywhere else.
fn remove_underscores(text: &str) -> Option<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    for i in 0..chars.len() {
        if chars[i] == '_' {
            let ok = i > 0 && i + 1 < chars.len() && chars[i - 1].is_ascii_digit() && chars[i + 1].is_ascii_digit();
            if !ok {
                return None;
            }
        } else {
            out.push(chars[i]);
        }
    }
    Some(out)
}

fn is_decimal_float(text: &str) -> bool {
    let b: Vec<char> = text.chars().collect();
    let mut i = 0;
    let mut digits = 0;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
        digits += 1;
    }
    if i < b.len() && b[i] == '.' {
        i += 1;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
            digits += 1;
        }
    }
    if digits == 0 {
        return false;
    }
    if i < b.len() && (b[i] == 'e' || b[i] == 'E') {
        i += 1;
        if i < b.len() && (b[i] == '+' || b[i] == '-') {
            i += 1;
        }
        let start = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        if i == start {
            return false;
        }
    }
    i == b.len()
}

/// Python float() of a str: spaces around, sign, underscores, inf and nan. None if not a number.
pub fn py_float(text: &str) -> Option<f64> {
    let s = text.trim();
    let (sign, body) = if let Some(rest) = s.strip_prefix('-') {
        (-1.0, rest)
    } else if let Some(rest) = s.strip_prefix('+') {
        (1.0, rest)
    } else {
        (1.0, s)
    };
    let lower = body.to_ascii_lowercase();
    if lower == "inf" || lower == "infinity" {
        return Some(sign * f64::INFINITY);
    }
    if lower == "nan" {
        return Some(f64::NAN);
    }
    let clean = remove_underscores(body)?;
    if !is_decimal_float(&clean) {
        return None;
    }
    match clean.parse::<f64>() {
        Ok(x) => Some(sign * x),
        Err(_) => None,
    }
}

/// Python int() of a str: spaces around, sign, digits, underscores. None if not an integer.
pub fn py_int(text: &str) -> Option<i64> {
    let s = text.trim();
    let (neg, body) = if let Some(rest) = s.strip_prefix('-') {
        (true, rest)
    } else if let Some(rest) = s.strip_prefix('+') {
        (false, rest)
    } else {
        (false, s)
    };
    let clean = remove_underscores(body)?;
    if clean.is_empty() || !clean.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let n: i64 = clean.parse().ok()?;
    Some(if neg { -n } else { n })
}

// ---- ISO 8601 check: the same forms that Python datetime.fromisoformat (3.11 and later) accepts ----

fn at(s: &[char], i: usize) -> char {
    if i < s.len() {
        s[i]
    } else {
        '\0'
    }
}

/// Read n ASCII digits at pos. Return the value and the next position.
fn digits(s: &[char], pos: usize, n: usize) -> Option<(u32, usize)> {
    let mut v: u32 = 0;
    for k in 0..n {
        let c = at(s, pos + k);
        if !c.is_ascii_digit() {
            return None;
        }
        v = v * 10 + (c as u32 - '0' as u32);
    }
    Some((v, pos + n))
}

fn is_leap(y: u32) -> bool {
    y % 4 == 0 && (y % 100 != 0 || y % 400 == 0)
}

fn days_in_month(y: u32, m: u32) -> u32 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap(y) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

/// Weekday of 1 January: 1 = Monday ... 6 = Saturday, 0 = Sunday.
fn jan1_weekday(y: u32) -> u32 {
    let p = (y - 1) as u64;
    let ordinal = p * 365 + p / 4 - p / 100 + p / 400 + 1;
    (ordinal % 7) as u32
}

/// Position of the date and time separator.
fn find_separator(s: &[char]) -> Option<usize> {
    let len = s.len();
    if len == 7 {
        return Some(7);
    }
    if at(s, 4) == '-' {
        if at(s, 5) == 'W' {
            if len < 8 {
                return None;
            }
            if len > 8 && at(s, 8) == '-' {
                if len == 9 {
                    return None;
                }
                if len > 10 && at(s, 10).is_ascii_digit() {
                    return Some(8);
                }
                return Some(10);
            }
            return Some(8);
        }
        return Some(10);
    }
    if at(s, 4) == 'W' {
        let mut idx = 7;
        while idx < len && at(s, idx).is_ascii_digit() {
            idx += 1;
        }
        if idx < 9 {
            return Some(idx);
        }
        if idx % 2 == 0 {
            return Some(7);
        }
        return Some(8);
    }
    Some(8)
}

/// Check the date part (calendar or ISO week date). Return (year, month, day) or, for a
/// week date, (year, 1, 1) after the week check.
fn parse_date(s: &[char], dlen: usize) -> Option<(u32, u32, u32)> {
    let (year, mut p) = digits(s, 0, 4)?;
    if year < 1 {
        return None;
    }
    let uses_sep = at(s, p) == '-';
    if uses_sep {
        p += 1;
    }
    if at(s, p) == 'W' {
        p += 1;
        let (week, p2) = digits(s, p, 2)?;
        p = p2;
        let mut day = 1;
        if p < dlen {
            if uses_sep {
                if at(s, p) != '-' {
                    return None;
                }
                p += 1;
            }
            let (d, _) = digits(s, p, 1)?;
            day = d;
        }
        if week == 0 || week >= 53 {
            let first = jan1_weekday(year);
            let long_year = first == 4 || (first == 3 && is_leap(year));
            if !(week == 53 && long_year) {
                return None;
            }
        }
        if day == 0 || day >= 8 {
            return None;
        }
        return Some((year, 1, 1));
    }
    let (month, p2) = digits(s, p, 2)?;
    p = p2;
    if uses_sep {
        if at(s, p) != '-' {
            return None;
        }
        p += 1;
    }
    let (day, _) = digits(s, p, 2)?;
    Some((year, month, day))
}

/// Parse [HH[:MM[:SS[.fff]]]] between start and end. Return (h, m, s, us, text_after).
fn parse_hms(t: &[char], start: usize, end: usize) -> Option<(u32, u32, u32, u32, bool)> {
    let mut vals = [0u32; 3];
    let mut p = start;
    let mut has_sep = true;
    for i in 0..3 {
        let (v, np) = digits(t, p, 2)?;
        vals[i] = v;
        p = np;
        let c = at(t, p);
        p += 1;
        if i == 0 {
            has_sep = c == ':';
        }
        if p >= end {
            return Some((vals[0], vals[1], vals[2], 0, c != '\0'));
        } else if has_sep && c == ':' {
            continue;
        } else if c == '.' || c == ',' {
            break;
        } else if !has_sep {
            p -= 1;
        } else {
            return None;
        }
    }
    let remain = if end > p { end - p } else { 0 };
    let to_parse = if remain >= 6 { 6 } else { remain };
    if to_parse == 0 {
        return None;
    }
    let (mut us, mut np) = digits(t, p, to_parse)?;
    if to_parse < 6 {
        us *= 10u32.pow((6 - to_parse) as u32);
    }
    while at(t, np).is_ascii_digit() {
        np += 1;
    }
    Some((vals[0], vals[1], vals[2], us, at(t, np) != '\0'))
}

/// Parse the time part with an optional Z or +HH:MM offset. Return (h, m, s, us).
fn parse_time(t: &[char]) -> Option<(u32, u32, u32, u32)> {
    let len = t.len();
    let mut tz = 0;
    loop {
        let c = at(t, tz);
        if c == 'Z' || c == '+' || c == '-' {
            break;
        }
        tz += 1;
        if tz >= len {
            break;
        }
    }
    let (h, m, s, us, after) = parse_hms(t, 0, tz)?;
    if tz >= len {
        if after {
            return None;
        }
        return Some((h, m, s, us));
    }
    if at(t, tz) == 'Z' {
        if at(t, tz + 1) != '\0' {
            return None;
        }
        return Some((h, m, s, us));
    }
    let (th, tm, ts, tus, after_tz) = parse_hms(t, tz + 1, len)?;
    if after_tz {
        return None;
    }
    // The offset must be less than 24 hours.
    let micros = ((th as u64) * 3600 + (tm as u64) * 60 + ts as u64) * 1_000_000 + tus as u64;
    if micros >= 86_400_000_000 {
        return None;
    }
    Some((h, m, s, us))
}

/// True when Python datetime.fromisoformat accepts the text (common forms; see README limits).
pub fn is_iso_datetime(text: &str) -> bool {
    let s: Vec<char> = text.chars().collect();
    let sep = match find_separator(&s) {
        Some(k) => k,
        None => return false,
    };
    let (mut year, mut month, mut day) = match parse_date(&s, sep) {
        Some(d) => d,
        None => return false,
    };
    let mut hour = 0;
    let mut minute = 0;
    let mut second = 0;
    let mut micro = 0;
    if sep < s.len() {
        let t: Vec<char> = s[sep + 1..].to_vec();
        match parse_time(&t) {
            Some((h, m, sec, us)) => {
                hour = h;
                minute = m;
                second = sec;
                micro = us;
            }
            None => return false,
        }
    }
    if hour == 24 {
        // 24:00 is midnight at the end of the day.
        if minute != 0 || second != 0 || micro != 0 {
            return false;
        }
        hour = 0;
        if (1..=12).contains(&month) {
            day += 1;
            if day > days_in_month(year, month) {
                day = 1;
                month += 1;
                if month > 12 {
                    month = 1;
                    year += 1;
                }
            }
        }
    }
    (1..=9999).contains(&year)
        && (1..=12).contains(&month)
        && day >= 1
        && day <= days_in_month(year, month)
        && hour < 24
        && minute < 60
        && second < 60
        && micro < 1_000_000
}

// ---- fields per format ----

fn missing(v: &Option<Json>) -> bool {
    match v {
        None => true,
        Some(Json::Null) => true,
        Some(Json::Str(s)) => s.trim().is_empty(),
        Some(_) => false,
    }
}

fn opt(v: Option<&Json>) -> Option<Json> {
    match v {
        None => None,
        Some(Json::Null) => None,
        Some(x) => Some(x.clone()),
    }
}

/// The first key that is present wins, also when its value is null.
fn pick(obj: &Json, keys: &[&str]) -> Option<Json> {
    for k in keys.iter() {
        if let Some(v) = obj.get(k) {
            return opt(Some(v));
        }
    }
    None
}

/// Split one CSV line. Quoted fields can hold commas; "" in a quoted field is one quote.
pub fn split_csv_line(line: &str) -> Vec<String> {
    let mut fields: Vec<String> = Vec::new();
    if line.is_empty() {
        return fields;
    }
    let chars: Vec<char> = line.chars().collect();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut at_start = true;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if in_quotes {
            if c == '"' {
                if i + 1 < chars.len() && chars[i + 1] == '"' {
                    field.push('"');
                    i += 1;
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(c);
            }
        } else if c == ',' {
            fields.push(field.clone());
            field.clear();
            at_start = true;
            i += 1;
            continue;
        } else if c == '"' && at_start {
            in_quotes = true;
        } else {
            field.push(c);
        }
        at_start = false;
        i += 1;
    }
    fields.push(field);
    fields
}

fn csv_fields(header: &[String], row: &[String]) -> LineResult<Fields> {
    if row.len() != header.len() {
        return fail("LOG004", format!("expected {} fields, found {}", header.len(), row.len()));
    }
    // A repeated column name: the last one wins.
    let col = |name: &str| -> Option<Json> {
        let mut found: Option<Json> = None;
        for i in 0..header.len() {
            if header[i] == name {
                found = Some(Json::Str(row[i].clone()));
            }
        }
        found
    };
    Ok(Fields {
        ts: col("timestamp"),
        machine: col("machine"),
        chr: col("characteristic"),
        sg: col("subgroup"),
        value: col("value"),
    })
}

fn jsonl_fields(line: &str) -> LineResult<Fields> {
    let d = match json::parse(line) {
        Ok(v) => v,
        Err(_) => return fail("LOG004", "line is not valid JSON".to_string()),
    };
    if !matches!(d, Json::Obj(_)) {
        return fail("LOG004", "line is not a JSON object".to_string());
    }
    Ok(Fields {
        ts: pick(&d, &["ts", "timestamp"]),
        machine: pick(&d, &["machine"]),
        chr: pick(&d, &["char", "characteristic"]),
        sg: pick(&d, &["sg", "subgroup"]),
        value: pick(&d, &["value"]),
    })
}

fn kv_fields(line: &str) -> LineResult<Fields> {
    let mut tokens: Vec<&str> = line.split_whitespace().collect();
    let mut pairs: Vec<(String, Json)> = Vec::new();
    if !tokens.is_empty() && !tokens[0].contains('=') {
        pairs.push(("ts".to_string(), Json::str(tokens[0])));
        tokens.remove(0);
    }
    for tok in tokens.iter() {
        let (key, val) = match tok.find('=') {
            Some(k) => (&tok[..k], &tok[k + 1..]),
            None => return fail("LOG004", format!("token {} is not key=value", py_repr_str(tok))),
        };
        if key.is_empty() {
            return fail("LOG004", format!("token {} is not key=value", py_repr_str(tok)));
        }
        let mut found = false;
        for p in pairs.iter_mut() {
            if p.0 == key {
                p.1 = Json::str(val);
                found = true;
            }
        }
        if !found {
            pairs.push((key.to_string(), Json::str(val)));
        }
    }
    let d = Json::Obj(pairs);
    Ok(Fields {
        ts: pick(&d, &["ts", "timestamp"]),
        machine: pick(&d, &["machine"]),
        chr: pick(&d, &["char", "characteristic"]),
        sg: pick(&d, &["sg", "subgroup"]),
        value: pick(&d, &["value"]),
    })
}

fn subgroup_of(raw: &Json) -> Result<i64, String> {
    let n = match raw {
        Json::Int(n) => *n,
        Json::Float(x) => {
            if !x.is_finite() || x.fract() != 0.0 {
                return Err(py_repr(*x));
            }
            *x as i64
        }
        Json::Str(s) => match py_int(s) {
            Some(n) => n,
            None => return Err(py_repr_json(raw)),
        },
        other => return Err(py_repr_json(other)),
    };
    // After the int conversion, the message shows the integer.
    if n < 1 {
        return Err(n.to_string());
    }
    Ok(n)
}

fn validate(f: Fields) -> LineResult<Record> {
    let names = ["timestamp", "machine", "characteristic", "value"];
    let checks = [&f.ts, &f.machine, &f.chr, &f.value];
    for i in 0..4 {
        if missing(checks[i]) {
            return fail("LOG001", format!("field '{}' missing", names[i]));
        }
    }
    let value = f.value.clone().unwrap_or(Json::Null);
    let number = match &value {
        Json::Int(n) => *n as f64,
        Json::Float(x) => *x,
        Json::Str(s) => match py_float(s) {
            Some(x) => x,
            None => return fail("LOG002", format!("value {} is not a number", py_repr_json(&value))),
        },
        _ => return fail("LOG002", format!("value {} is not a number", py_repr_json(&value))),
    };
    if !number.is_finite() {
        return fail("LOG002", format!("value {} is not finite", py_repr_json(&value)));
    }
    let ts_json = f.ts.clone().unwrap_or(Json::Null);
    let ts = match &ts_json {
        Json::Str(s) => s.trim().to_string(),
        other => return fail("LOG003", format!("timestamp {} is not ISO 8601", py_repr_json(other))),
    };
    if !is_iso_datetime(&ts) {
        return fail("LOG003", format!("timestamp {} is not ISO 8601", py_repr_json(&ts_json)));
    }
    let subgroup = if missing(&f.sg) {
        None
    } else {
        let raw = f.sg.clone().unwrap_or(Json::Null);
        match subgroup_of(&raw) {
            Ok(n) => Some(n),
            Err(text) => return fail("LOG004", format!("subgroup {} is not a positive integer", text)),
        }
    };
    let machine = py_str(&f.machine.clone().unwrap_or(Json::Null)).trim().to_string();
    let chr = py_str(&f.chr.clone().unwrap_or(Json::Null)).trim().to_string();
    Ok(Record {
        ts,
        machine,
        characteristic: chr,
        subgroup,
        value: number,
    })
}

/// Parse text lines. `fmt` is auto, csv, jsonl, or kv.
pub fn parse_lines(lines: &[String], fmt: &str) -> LogData {
    let format = if fmt == "auto" { detect_format(lines) } else { fmt.to_string() };
    let mut records: Vec<Record> = Vec::new();
    let mut errors: Vec<LineError> = Vec::new();
    let mut seen: HashSet<(String, String, String)> = HashSet::new();
    let mut header: Option<Vec<String>> = None;
    for (idx, raw) in lines.iter().enumerate() {
        let no = idx + 1;
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let fields: LineResult<Fields> = if format == "csv" {
            let row = split_csv_line(line);
            if header.is_none() {
                let cols: Vec<String> = row.iter().map(|c| c.trim().to_string()).collect();
                let ok = CSV_HEADER.iter().all(|h| cols.iter().any(|c| c.as_str() == *h));
                if ok {
                    header = Some(cols);
                } else {
                    errors.push(LineError {
                        line: no,
                        code: "LOG004".to_string(),
                        message: format!("CSV header must be {}", CSV_HEADER.join(",")),
                    });
                    header = Some(CSV_HEADER.iter().map(|h| h.to_string()).collect());
                }
                continue;
            }
            match &header {
                Some(h) => csv_fields(h, &row),
                None => fail("LOG004", "no header".to_string()),
            }
        } else if format == "jsonl" {
            jsonl_fields(line)
        } else {
            kv_fields(line)
        };
        let checked = match fields {
            Ok(f) => validate(f),
            Err(e) => Err(e),
        };
        let checked = match checked {
            Ok(rec) => {
                let key = (rec.machine.clone(), rec.characteristic.clone(), rec.ts.clone());
                if seen.contains(&key) {
                    fail(
                        "LOG005",
                        format!("duplicate of machine {}, {}, {}", rec.machine, rec.characteristic, rec.ts),
                    )
                } else {
                    seen.insert(key);
                    Ok(rec)
                }
            }
            Err(e) => Err(e),
        };
        match checked {
            Ok(rec) => records.push(rec),
            Err((code, message)) => errors.push(LineError { line: no, code, message }),
        }
    }
    LogData {
        records,
        errors,
        format,
    }
}

/// Parse the full text of a log file.
pub fn parse_text(text: &str, fmt: &str) -> LogData {
    let body = text.strip_prefix('\u{feff}').unwrap_or(text);
    parse_lines(&split_lines(body), fmt)
}

/// Characteristic names in order of first appearance.
pub fn characteristics(records: &[Record]) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for r in records.iter() {
        if !names.contains(&r.characteristic) {
            names.push(r.characteristic.clone());
        }
    }
    names
}

fn csv_cell(text: &str) -> String {
    if text.contains(',') || text.contains('"') || text.contains('\n') || text.contains('\r') {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_string()
    }
}

/// Records in the CSV log format (LF line ends).
pub fn records_csv(records: &[Record]) -> String {
    let mut out = CSV_HEADER.join(",");
    out.push('\n');
    for r in records.iter() {
        let sg = match r.subgroup {
            Some(n) => n.to_string(),
            None => String::new(),
        };
        let cells = [csv_cell(&r.ts), csv_cell(&r.machine), csv_cell(&r.characteristic), sg, py_repr(r.value)];
        out.push_str(&cells.join(","));
        out.push('\n');
    }
    out
}
