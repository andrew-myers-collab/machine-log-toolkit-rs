//! Command line: parse, report, attr, and demo. All output goes to strings, so tests can
//! check it; src/main.rs prints it and sets the exit code.

use crate::attributes::{attr_chart, attr_json, parse_attr};
use crate::capability::{assumptions, capability, Assumptions, Capability};
use crate::charts::{build_subgroups, compute_chart, type_label, Chart};
use crate::constants as c;
use crate::json::{self, Json};
use crate::num::{fmt_f, fmt_g};
use crate::parsers::{characteristics, parse_text, py_int, py_repr_str, records_csv, LogData, Record};
use crate::rules::{nelson_rules, rule_rank, sort_hits, we1_range, we_rules, Hit};
use crate::ToolError;
use std::fs;
use std::path::Path;

const PROG: &str = "mlt";

const USAGE: &str = "usage: mlt {parse,report,attr,demo} ...

commands:
  parse LOG [--format auto|csv|jsonl|kv] [--out records.csv]
  report LOG --specs SPECS.json [--format ...] [--baseline 25] [--size N] [--type xbar-s]
         [--rules we|nelson|both] [--assumptions] [--json OUT.json] [--svg-dir DIR]
  attr FILE.csv --type p|u [--baseline 20] [--json OUT.json] [--svg-dir DIR]
  demo
";

/// Text written to stdout and stderr.
#[derive(Default)]
struct Io {
    out: String,
    err: String,
}

impl Io {
    fn out(&mut self, line: &str) {
        self.out.push_str(line);
        self.out.push('\n');
    }
    fn err(&mut self, line: &str) {
        self.err.push_str(line);
        self.err.push('\n');
    }
}

/// Usage errors print the usage text; failures print "error: ...". Both give exit code 2.
enum CliError {
    Usage(String),
    Fail(String),
}

impl From<ToolError> for CliError {
    fn from(e: ToolError) -> CliError {
        CliError::Fail(e.text())
    }
}

/// Run the command line. Return (exit code, stdout text, stderr text).
pub fn run(args: &[String]) -> (i32, String, String) {
    let mut io = Io::default();
    let code = dispatch(args, &mut io);
    (code, io.out, io.err)
}

fn dispatch(args: &[String], io: &mut Io) -> i32 {
    if args.is_empty() {
        return usage_error(io, "the following arguments are required: command");
    }
    let cmd = args[0].as_str();
    let rest = &args[1..];
    let wants_help = cmd == "-h" || cmd == "--help" || rest.iter().any(|a| a.as_str() == "-h" || a.as_str() == "--help");
    if wants_help {
        io.out.push_str(USAGE);
        return 0;
    }
    let result = match cmd {
        "parse" => cmd_parse(rest, io),
        "report" => cmd_report(rest, io),
        "attr" => cmd_attr(rest, io),
        "demo" => cmd_demo(rest, io),
        "chart" => Err(CliError::Usage(
            "the chart command only writes SVG; this port does not have it (see README)".to_string(),
        )),
        other => Err(CliError::Usage(format!(
            "argument command: invalid choice: '{}' (choose from parse, report, attr, demo)",
            other
        ))),
    };
    match result {
        Ok(code) => code,
        Err(CliError::Usage(msg)) => usage_error(io, &msg),
        Err(CliError::Fail(msg)) => {
            io.err(&format!("error: {}", msg));
            2
        }
    }
}

fn usage_error(io: &mut Io, msg: &str) -> i32 {
    io.err.push_str(USAGE);
    io.err(&format!("{}: error: {}", PROG, msg));
    2
}

// ---- option parser (long options, --name value or --name=value, unique prefixes) ----

struct Opts {
    pos: Vec<String>,
    vals: Vec<(String, String)>,
    flags: Vec<String>,
}

impl Opts {
    fn get(&self, name: &str) -> Option<String> {
        let mut found: Option<String> = None;
        for (k, v) in self.vals.iter() {
            if k.as_str() == name {
                found = Some(v.clone());
            }
        }
        found
    }

    fn has(&self, name: &str) -> bool {
        self.flags.iter().any(|f| f.as_str() == name)
    }

    fn int(&self, name: &str, default: Option<i64>) -> Result<Option<i64>, CliError> {
        match self.get(name) {
            None => Ok(default),
            Some(v) => match py_int(&v) {
                Some(n) => Ok(Some(n)),
                None => Err(CliError::Usage(format!("argument {}: invalid int value: {}", name, py_repr_str(&v)))),
            },
        }
    }

    fn choice(&self, name: &str, choices: &[&str], default: Option<&str>) -> Result<Option<String>, CliError> {
        match self.get(name) {
            None => Ok(default.map(|d| d.to_string())),
            Some(v) => {
                if choices.contains(&v.as_str()) {
                    Ok(Some(v))
                } else {
                    Err(CliError::Usage(format!(
                        "argument {}: invalid choice: {} (choose from {})",
                        name,
                        py_repr_str(&v),
                        choices.join(", ")
                    )))
                }
            }
        }
    }

    fn required(&self, name: &str) -> Result<String, CliError> {
        match self.get(name) {
            Some(v) => Ok(v),
            None => Err(CliError::Usage(format!("the following arguments are required: {}", name))),
        }
    }

    /// Exactly one positional argument.
    fn one_positional(&self, label: &str) -> Result<String, CliError> {
        if self.pos.is_empty() {
            return Err(CliError::Usage(format!("the following arguments are required: {}", label)));
        }
        if self.pos.len() > 1 {
            return Err(CliError::Usage(format!("unrecognized arguments: {}", self.pos[1..].join(" "))));
        }
        Ok(self.pos[0].clone())
    }
}

fn resolve(name: &str, values: &[&str], flags: &[&str]) -> Result<String, CliError> {
    if values.contains(&name) || flags.contains(&name) {
        return Ok(name.to_string());
    }
    let mut found: Vec<&str> = Vec::new();
    for o in values.iter().chain(flags.iter()) {
        if o.starts_with(name) {
            found.push(*o);
        }
    }
    if found.len() == 1 {
        return Ok(found[0].to_string());
    }
    if found.len() > 1 {
        return Err(CliError::Usage(format!(
            "ambiguous option: {} could match {}",
            name,
            found.join(", ")
        )));
    }
    Err(CliError::Usage(format!("unrecognized arguments: {}", name)))
}

fn is_negative_number(text: &str) -> bool {
    text.len() > 1 && text.starts_with('-') && text[1..].chars().all(|ch| ch.is_ascii_digit() || ch == '.')
}

fn parse_opts(args: &[String], values: &[&str], flags: &[&str]) -> Result<Opts, CliError> {
    let mut opts = Opts {
        pos: Vec::new(),
        vals: Vec::new(),
        flags: Vec::new(),
    };
    let mut only_pos = false;
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if !only_pos && a == "--" {
            only_pos = true;
        } else if !only_pos && a.starts_with("--") {
            let (name, inline) = match a.find('=') {
                Some(k) => (a[..k].to_string(), Some(a[k + 1..].to_string())),
                None => (a.to_string(), None),
            };
            let full = resolve(&name, values, flags)?;
            if flags.contains(&full.as_str()) {
                if inline.is_some() {
                    return Err(CliError::Usage(format!("argument {}: ignored explicit argument", full)));
                }
                opts.flags.push(full);
            } else {
                let v = match inline {
                    Some(v) => v,
                    None => {
                        i += 1;
                        if i >= args.len() {
                            return Err(CliError::Usage(format!("argument {}: expected one argument", full)));
                        }
                        args[i].clone()
                    }
                };
                opts.vals.push((full, v));
            }
        } else if !only_pos && a.starts_with('-') && a.len() > 1 && !is_negative_number(a) {
            return Err(CliError::Usage(format!("unrecognized arguments: {}", a)));
        } else {
            opts.pos.push(a.to_string());
        }
        i += 1;
    }
    Ok(opts)
}

// ---- shared helpers ----

fn read_text(path: &str) -> Result<String, String> {
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    let text = String::from_utf8(bytes).map_err(|e| e.to_string())?;
    if let Some(rest) = text.strip_prefix('\u{feff}') {
        return Ok(rest.to_string());
    }
    Ok(text)
}

fn write_text(path: &str, text: &str) -> Result<(), CliError> {
    fs::write(path, text).map_err(|e| CliError::Fail(format!("cannot write {}: {}", path, e)))
}

fn base_name(path: &str) -> String {
    match Path::new(path).file_name() {
        Some(n) => n.to_string_lossy().to_string(),
        None => String::new(),
    }
}

fn read_log(path: &str, fmt: &str, io: &mut Io) -> Result<LogData, CliError> {
    if !Path::new(path).is_file() {
        return Err(CliError::Fail(format!("log file not found: {}", path)));
    }
    let text = read_text(path).map_err(|e| CliError::Fail(format!("cannot read {}: {}", path, e)))?;
    let data = parse_text(&text, fmt);
    for e in data.errors.iter() {
        io.err(&format!("line {}: {} {}", e.line, e.code, e.message));
    }
    Ok(data)
}

/// Limits of a specification.
#[derive(Clone, Debug)]
pub struct Spec {
    pub lsl: f64,
    pub usl: f64,
    pub target: Option<f64>,
}

fn spec_number(v: Option<&Json>) -> Option<f64> {
    match v {
        Some(Json::Int(n)) => Some(*n as f64),
        Some(Json::Float(x)) => Some(*x),
        Some(Json::Bool(b)) => Some(if *b { 1.0 } else { 0.0 }),
        Some(Json::Str(s)) => crate::parsers::py_float(s),
        _ => None,
    }
}

fn load_specs(path: &str) -> Result<Vec<(String, Spec)>, CliError> {
    let text = read_text(path).map_err(|e| CliError::Fail(format!("cannot read specs {}: {}", path, e)))?;
    let data = json::parse(&text).map_err(|e| CliError::Fail(format!("cannot read specs {}: {}", path, e)))?;
    let items = match data {
        Json::Obj(items) => items,
        _ => return Err(CliError::Fail("specs file must be a JSON object".to_string())),
    };
    let mut specs: Vec<(String, Spec)> = Vec::new();
    for (name, s) in items.into_iter() {
        let bad = || CliError::Fail(format!("spec for {}: lsl and usl are required numbers", name));
        let lsl = match spec_number(s.get("lsl")) {
            Some(v) => v,
            None => return Err(bad()),
        };
        let usl = match spec_number(s.get("usl")) {
            Some(v) => v,
            None => return Err(bad()),
        };
        if !(lsl.is_finite() && usl.is_finite() && lsl < usl) {
            return Err(CliError::Fail(format!("spec for {}: lsl must be less than usl", name)));
        }
        let target = match s.get("target") {
            None => None,
            Some(Json::Null) => None,
            Some(t) => match spec_number(Some(t)) {
                Some(v) => Some(v),
                None => return Err(CliError::Fail(format!("spec for {}: target must be a number", name))),
            },
        };
        specs.push((name.clone(), Spec { lsl, usl, target }));
    }
    Ok(specs)
}

fn find_spec<'a>(specs: &'a [(String, Spec)], name: &str) -> Option<&'a Spec> {
    for item in specs.iter() {
        if item.0 == name {
            return Some(&item.1);
        }
    }
    None
}

// ---- analysis of one characteristic ----

/// Chart, rule hits, and capability of one characteristic.
pub struct Analysis {
    pub name: String,
    pub chart: Chart,
    pub hits: Vec<Hit>,
    pub capability: Capability,
    pub flags: Vec<String>,
    pub spec: Spec,
    pub notes: Vec<String>,
    pub assumptions: Option<Assumptions>,
}

/// Settings of one report run.
pub struct Settings {
    pub chart_type: Option<String>,
    pub baseline: i64,
    pub size: Option<i64>,
    pub rules: String,
    pub assume: bool,
}

/// Analyze one characteristic. With --type xbar-s, size-1 data falls back to I-MR.
pub fn analyze(records: &[Record], name: &str, spec: &Spec, st: &Settings) -> Result<Analysis, ToolError> {
    let mut items: Vec<(Option<i64>, f64)> = Vec::new();
    for r in records.iter() {
        if r.characteristic == name {
            items.push((r.subgroup, r.value));
        }
    }
    let is_s = st.chart_type.as_deref() == Some("xbar-s");
    let (groups, notes) = build_subgroups(&items, st.size, is_s)?;
    let mut chart_type: Option<&str> = st.chart_type.as_deref();
    if is_s && groups[0].len() == 1 {
        chart_type = None;
    }
    let chart = compute_chart(&groups, chart_type, st.baseline)?;
    let mut hits: Vec<Hit> = Vec::new();
    if st.rules == "we" || st.rules == "both" {
        hits.extend(we_rules(&chart.points, chart.x.cl, chart.sigma_rules, chart.x.ucl, chart.x.lcl));
    }
    if st.rules == "nelson" || st.rules == "both" {
        hits.extend(nelson_rules(&chart.points, chart.x.cl, chart.sigma_rules));
    }
    let range_rule = if chart.kind == "xbar-s" { "WE1S" } else { "WE1R" };
    hits.extend(we1_range(&chart.rpoints, chart.r.ucl, range_rule));
    sort_hits(&mut hits);
    let (cap, mut flags) = capability(&chart.values, chart.sigma_within, spec.lsl, spec.usl);
    for n in notes.iter() {
        flags.push(n.split_whitespace().next().unwrap_or("").to_string());
    }
    let assume = if st.assume { Some(assumptions(&chart.points)) } else { None };
    Ok(Analysis {
        name: name.to_string(),
        chart,
        hits,
        capability: cap,
        flags,
        spec: spec.clone(),
        notes,
        assumptions: assume,
    })
}

fn fmt_index(v: Option<f64>) -> String {
    match v {
        Some(x) => fmt_f(x, 3),
        None => "n/a".to_string(),
    }
}

/// The text block of one characteristic in the report.
pub fn report_block(a: &Analysis) -> String {
    let ch = &a.chart;
    let cap = &a.capability;
    let mut hits = a.hits.clone();
    hits.sort_by_key(|h| (rule_rank(&h.rule), h.index));
    let mut tail: Vec<String> = hits.iter().map(|h| h.text()).collect();
    tail.extend(a.flags.iter().cloned());
    let tail_text = if tail.is_empty() { "OK".to_string() } else { tail.join("  ") };
    let mut lines: Vec<String> = vec![format!(
        "{}  type {}  n {}  Cp {}  Cpk {}  {}",
        a.name,
        type_label(&ch.kind),
        ch.points.len(),
        fmt_index(cap.cp),
        fmt_index(cap.cpk),
        tail_text
    )];
    let (xn, rn) = match ch.kind.as_str() {
        "imr" => ("I", "MR"),
        "xbar-s" => ("X-bar", "S"),
        _ => ("X-bar", "R"),
    };
    let panels = [(xn, ch.x), (rn, ch.r)];
    for p in panels.iter() {
        lines.push(format!(
            "  {:<6}CL {}  UCL {}  LCL {}",
            p.0,
            fmt_g(p.1.cl, 6),
            fmt_g(p.1.ucl, 6),
            fmt_g(p.1.lcl, 6)
        ));
    }
    lines.push(format!(
        "  subgroup size {}  sigma_within {}  mean {}  Pp {}  Ppk {}",
        ch.subgroup_size,
        fmt_g(ch.sigma_within, 6),
        fmt_g(cap.mean, 6),
        fmt_index(cap.pp),
        fmt_index(cap.ppk)
    ));
    for note in a.notes.iter() {
        lines.push(format!("  {}", note));
    }
    lines.join("\n")
}

fn limits_json(l: &crate::charts::Limits) -> Json {
    Json::obj(vec![
        ("cl", Json::Float(l.cl)),
        ("ucl", Json::Float(l.ucl)),
        ("lcl", Json::Float(l.lcl)),
    ])
}

fn strings_json(items: &[String]) -> Json {
    Json::Arr(items.iter().map(|s| Json::Str(s.clone())).collect())
}

/// The mlt-capability/1 export object (fixed key order).
pub fn export(results: &[Analysis], source: &str, baseline: i64) -> Json {
    let mut chars: Vec<Json> = Vec::new();
    for r in results.iter() {
        let ch = &r.chart;
        let limits = Json::Obj(vec![
            ("x".to_string(), limits_json(&ch.x)),
            (ch.range_key(), limits_json(&ch.r)),
        ]);
        let spec = Json::obj(vec![
            ("lsl", Json::Float(r.spec.lsl)),
            ("usl", Json::Float(r.spec.usl)),
            ("target", Json::opt_float(r.spec.target)),
        ]);
        let hits: Vec<Json> = r.hits.iter().map(|h| h.to_json()).collect();
        let mut entry = vec![
            ("name", Json::str(&r.name)),
            ("type", Json::str(&ch.kind)),
            ("subgroup_size", Json::Int(ch.subgroup_size as i64)),
            ("n", Json::Int(ch.points.len() as i64)),
            ("limits", limits),
            ("sigma_within", Json::Float(ch.sigma_within)),
            ("spec", spec),
            ("capability", r.capability.to_json()),
            ("flags", strings_json(&r.flags)),
            ("rule_hits", Json::Arr(hits)),
        ];
        if let Some(a) = &r.assumptions {
            entry.push(("assumptions", a.to_json()));
        }
        chars.push(Json::obj(entry));
    }
    Json::obj(vec![
        ("schema", Json::str("mlt-capability/1")),
        ("source", Json::Str(base_name(source))),
        ("baseline", Json::Int(baseline)),
        ("characteristics", Json::Arr(chars)),
    ])
}

// ---- commands ----

fn cmd_parse(args: &[String], io: &mut Io) -> Result<i32, CliError> {
    let o = parse_opts(args, &["--format", "--out"], &[])?;
    let log = o.one_positional("log")?;
    let fmt = o
        .choice("--format", &["auto", "csv", "jsonl", "kv"], Some("auto"))?
        .unwrap_or_else(|| "auto".to_string());
    let data = read_log(&log, &fmt, io)?;
    io.out(&format!(
        "format {}  records {}  rejected {}",
        data.format,
        data.records.len(),
        data.errors.len()
    ));
    for name in characteristics(&data.records).iter() {
        let count = data.records.iter().filter(|r| &r.characteristic == name).count();
        io.out(&format!("  {}  {}", name, count));
    }
    if let Some(out) = o.get("--out") {
        write_text(&out, &records_csv(&data.records))?;
        io.out(&format!("wrote {}", out));
    }
    Ok(if data.errors.is_empty() { 0 } else { 1 })
}

fn cmd_report(args: &[String], io: &mut Io) -> Result<i32, CliError> {
    let o = parse_opts(
        args,
        &[
            "--format", "--specs", "--baseline", "--size", "--type", "--json", "--svg-dir", "--rules",
        ],
        &["--assumptions"],
    )?;
    let log = o.one_positional("log")?;
    let specs_path = o.required("--specs")?;
    let fmt = o
        .choice("--format", &["auto", "csv", "jsonl", "kv"], Some("auto"))?
        .unwrap_or_else(|| "auto".to_string());
    let settings = Settings {
        chart_type: o.choice("--type", &["xbar-s"], None)?,
        baseline: o.int("--baseline", Some(c::BASELINE_DEFAULT))?.unwrap_or(c::BASELINE_DEFAULT),
        size: o.int("--size", None)?,
        rules: o
            .choice("--rules", &["we", "nelson", "both"], Some("we"))?
            .unwrap_or_else(|| "we".to_string()),
        assume: o.has("--assumptions"),
    };
    let specs = load_specs(&specs_path)?;
    let data = read_log(&log, &fmt, io)?;
    let mut results: Vec<Analysis> = Vec::new();
    for name in characteristics(&data.records).iter() {
        let spec = match find_spec(&specs, name) {
            Some(s) => s.clone(),
            None => {
                io.err(&format!("{}: no spec, skipped", name));
                continue;
            }
        };
        let a = analyze(&data.records, name, &spec, &settings)?;
        io.out(&report_block(&a));
        if let Some(asm) = &a.assumptions {
            io.out(&asm.line());
        }
        results.push(a);
    }
    io.out(&format!("rejected lines: {}", data.errors.len()));
    if let Some(path) = o.get("--json") {
        let doc = export(&results, &log, settings.baseline);
        write_text(&path, &(json::to_pretty(&doc) + "\n"))?;
    }
    let ok = results.iter().all(|r| {
        r.hits.is_empty()
            && match r.capability.cpk {
                Some(k) => k >= c::CPK_WARN,
                None => false,
            }
    });
    Ok(if ok { 0 } else { 1 })
}

fn cmd_attr(args: &[String], io: &mut Io) -> Result<i32, CliError> {
    let o = parse_opts(args, &["--type", "--baseline", "--json", "--svg-dir"], &[])?;
    let file = o.one_positional("file")?;
    o.required("--type")?;
    let kind = o.choice("--type", &["p", "u"], None)?.unwrap_or_else(|| "p".to_string());
    let baseline = o
        .int("--baseline", Some(c::ATT_BASELINE_DEFAULT))?
        .unwrap_or(c::ATT_BASELINE_DEFAULT);
    let text = match read_text(&file) {
        Ok(t) => t,
        Err(e) => return Err(CliError::Fail(format!("ATT004 cannot read {}: {}", file, e))),
    };
    let data = parse_attr(&text, &kind)?;
    let chart = attr_chart(&data, &kind, baseline)?;
    let center_name = if kind == "p" { "p-bar" } else { "u-bar" };
    io.out(&format!(
        "attr {}  periods {}  baseline {}  {} {}",
        kind,
        data.len(),
        baseline,
        center_name,
        fmt_g(chart.center, 6)
    ));
    for f in chart.findings.iter() {
        let pt = &chart.points[f.index - 1];
        let (label, limit) = if f.side == "upper" { ("UCL", pt.ucl) } else { ("LCL", pt.lcl) };
        io.out(&format!(
            "  ATT1 at {}  {} {}  {} {}",
            f.period,
            kind,
            fmt_g(pt.value, 6),
            label,
            fmt_g(limit, 6)
        ));
    }
    if chart.findings.is_empty() {
        io.out("  OK");
    }
    if o.get("--svg-dir").is_some() {
        io.err("note: this port writes no SVG; --svg-dir is ignored");
    }
    if let Some(path) = o.get("--json") {
        let doc = attr_json(&chart, &base_name(&file));
        write_text(&path, &(json::to_pretty(&doc) + "\n"))?;
    }
    Ok(if chart.findings.is_empty() { 0 } else { 1 })
}

/// Folder of the synthetic samples (next to Cargo.toml).
fn samples_dir() -> String {
    format!("{}/samples", env!("CARGO_MANIFEST_DIR"))
}

fn cmd_demo(args: &[String], io: &mut Io) -> Result<i32, CliError> {
    if !args.is_empty() {
        return Err(CliError::Usage(format!("unrecognized arguments: {}", args.join(" "))));
    }
    let dir = samples_dir();
    let report_args: Vec<String> = vec![
        format!("{}/presses.csv", dir),
        "--specs".to_string(),
        format!("{}/specs.json", dir),
        "--baseline".to_string(),
        "25".to_string(),
    ];
    let code = cmd_report(&report_args, io)?;
    io.out(&format!(
        "demo: report on samples/presses.csv gave exit code {} (1 is expected: the samples have planted defects)",
        code
    ));
    Ok(code)
}
