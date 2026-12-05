# machine-log-toolkit-rs

[![ci](https://github.com/andrew-myers-collab/machine-log-toolkit-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/andrew-myers-collab/machine-log-toolkit-rs/actions/workflows/ci.yml)

A Rust port of `machine-log-toolkit` (Python). Same rules, same rule IDs, same rounding, same exit codes,
and the same results on the same synthetic data. Standard library only, no crates.

## Problem

Machines write measurement logs in different formats, and process-capability work needs one clean table
first. This tool reads CSV, JSONL, and key=value logs into one record type and rejects bad lines with a
reason. It computes X-bar/R, X-bar/S, and I-MR control limits, flags the Western Electric rules (and
optionally the Nelson rules), computes Cp, Cpk, Pp, and Ppk, checks normality and independence on request,
and computes p and u attribute charts. The port gives the text report and the JSON export of the original.

## Quick start

Rust stable (edition 2021). No crates to download.

```
cargo run --quiet -- demo
cargo run --quiet -- report samples/presses.csv --specs samples/specs.json --baseline 25 --json report.json
cargo run --quiet -- parse samples/presses.kv --out records.csv
cargo run --quiet -- attr samples/attributes.csv --type p
cargo test
```

| Command | Exit codes |
|---|---|
| `parse LOG [--format auto\|csv\|jsonl\|kv] [--out records.csv]` | 0 all lines good, 1 a line was rejected, 2 usage error |
| `report LOG --specs SPECS.json [--baseline 25] [--size N] [--type xbar-s] [--rules we\|nelson\|both] [--assumptions] [--json OUT.json]` | 0 no rule fired and Cpk >= 1.33 everywhere, 1 otherwise, 2 usage or data error |
| `attr FILE.csv --type p\|u [--baseline 20] [--json OUT.json]` | 0 no point beyond a limit, 1 a point beyond, 2 input error |
| `demo` | the `report` command on `samples/presses.csv`; exit 1 by design (planted defects) |

Rejected lines go to stderr as `line N: LOGxxx message`. `--size N` sets the subgroup size when the log has
no subgroup column. If the chart type is not given, subgroup size 1 gives I-MR and 2 to 10 gives X-bar/R.
`--type xbar-s` accepts subgroup sizes 2 to 25; a characteristic with subgroup size 1 stays I-MR.
`--json` writes `mlt-capability/1` (report) or `mlt-attributes/1` (attr) with fixed key order and no
timestamp, so two runs give identical bytes.

Input formats:

```
CSV    timestamp,machine,characteristic,subgroup,value
       2026-11-10T08:00:00,M01,bore_mm,1,12.003
JSONL  {"ts":"2026-11-10T08:00:00","machine":"M01","char":"bore_mm","sg":1,"value":12.003}
KV     2026-11-10T08:00:00 machine=M01 char=bore_mm sg=1 value=12.003
Specs  {"bore_mm":{"lsl":11.98,"usl":12.02,"target":12.0}}
Attr   period,count,size
```

## Sample output

`cargo run --quiet -- demo` (stdout, then the stderr lines; exit code 1):

```
bore_mm  type I-MR  n 60  Cp 1.627  Cpk 1.553  WE1 at 30  WE2 at 37  WE3 at 44  WE4 from 50 (run 8)
  I     CL 11.9999  UCL 12.0122  LCL 11.9876
  MR    CL 0.00462092  UCL 0.0150965  LCL 0
  subgroup size 1  sigma_within 0.00409656  mean 12.0009  Pp 1.733  Ppk 1.654
wall_mm  type X-bar/R  n 40  Cp 2.221  Cpk 2.205  WE1 at 30  WE1R at 35
  X-bar CL 2.99995  UCL 3.008  LCL 2.99189
  R     CL 0.0139629  UCL 0.0295176  LCL 0
  subgroup size 5  sigma_within 0.00600298  mean 3.00029  Pp 1.907  Ppk 1.894
shaft_mm  type I-MR  n 60  Cp 1.877  Cpk 0.617  CAP002
  I     CL 10.0201  UCL 10.0361  LCL 10.0042
  MR    CL 0.00600988  UCL 0.0196343  LCL 0
  subgroup size 1  sigma_within 0.0053279  mean 10.0201  Pp 3.117  Ppk 1.024
length_mm  type I-MR  n 60  Cp 2.032  Cpk 2.031  OK
  I     CL 99.9976  UCL 100.244  LCL 99.7515
  MR    CL 0.0925244  UCL 0.302277  LCL 0
  subgroup size 1  sigma_within 0.0820252  mean 100  Pp 3.657  Ppk 3.655
rejected lines: 4
demo: report on samples/presses.csv gave exit code 1 (1 is expected: the samples have planted defects)
line 13: LOG001 field 'value' missing
line 301: LOG002 value 'NaN' is not finite
line 321: LOG003 timestamp '10/11/2026' is not ISO 8601
line 332: LOG005 duplicate of machine M04, length_mm, 2026-11-10T14:06:00
```

The lines above are the output of the original tool on the same data (golden case `report_planted`)
plus the one `demo:` line of the port. The port must print the same text; `cargo test` checks this.

## Rules and codes

The port keeps every rule ID of the original: WE1 to WE4, WE1R, WE1S, NEL1 to NEL8, DAT001 to DAT003,
ATT1, ATT001 to ATT004, CAP001 to CAP003, LOG001 to LOG005, SUB001, SUB002, BASE001. Conditions and message
texts are the same; see the README of the original for the full table. Constants and thresholds are in
`src/constants.rs` and nowhere else. X-bar/S factors are computed from the formulas
(c4 from an exact Gamma recursion for half-integers).

## Design notes

- Limits come from the baseline only (the first `--baseline` subgroups or points, default 25, minimum 20).
  The rules run on all points.
- sigma_within (from R-bar, S-bar, or MR-bar) drives Cp and Cpk. The overall sample standard deviation
  drives Pp and Ppk.
- Means use a correctly rounded sum (the algorithm of Python `math.fsum`), and the sums that Python does with
  the built-in `sum()` use the same compensated sum as Python 3.12 and later. This keeps the numbers equal to
  the original to about 1e-15.
- The number text is the text of Python: `%.6g`, `%.3f`, and the shortest `repr()` of a float in the JSON
  export and in `records.csv`. `src/num.rs` builds it from the shortest-digit output of Rust.
- `src/json.rs` is a small reader and writer. The writer gives the same bytes as Python `json.dump(indent=2)`;
  a test checks this on the golden files.
- All command output goes to strings first (`cli::run`), so the library can be tested without a process.
- The tests compare the port with `golden/` (made by the original tool): text output must be equal, JSON
  floats must agree to a relative 1e-9.

## Differences from the original

- No SVG output. The `chart` command (its only output is an SVG file) is not ported; it gives exit code 2.
  `report` accepts `--svg-dir` and writes no SVG (the original writes one SVG per characteristic to `out/`
  by default). `attr --svg-dir` writes no SVG and prints a note to stderr.
- Not ported: `tools/gen_samples.py` (the sample generator) and `tools/ci_check.py`. The samples are copies.
- Option parser: long options, `--name value`, `--name=value`, and unique prefixes, as in Python argparse.
  The usage and error texts on stderr are shorter than the argparse texts; the exit code (2) is the same.
- Standard deviation: Python computes it with exact fractions; the port uses a compensated two-pass sum.
  The results agree to about 1e-15 relative.
- ISO 8601 check: the port follows the rules of Python `datetime.fromisoformat` (3.11 and later) for
  calendar dates, ISO week dates, basic and extended times, fractions, `Z`, offsets, and `24:00`. Rare
  edge forms (for example week 53 at the year 1 or 9999 limits) are not checked the same way.
- Text input: lines split on LF, CRLF, and CR only (Python also splits on some other Unicode separators).
  Numbers accept ASCII digits only (Python also accepts other Unicode digits).
- A spec `target` that is not a number gives exit code 2 with a message; the original stops with a Python
  traceback. A file that the tool cannot write gives exit code 2.
- `demo` is new: it runs `report` on `samples/presses.csv` and adds one summary line. The original demo is
  `python tools/ci_check.py demo`, which runs the same report and expects exit 1.

## Limits

- The limits and the capability indices assume normal, independent data. `--assumptions` only warns
  (DAT001, DAT002); it does not correct anything. The Anderson-Darling critical value is a fixed 5 % value
  for estimated mean and s, and the checks need at least 8 points.
- The sample logs alternate above and below the center line by design, so Nelson NEL4 and NEL7 fire on them
  and DAT002 shows a negative r1. This is a property of the synthetic data.
- No CUSUM, EWMA, or non-normal capability. No live streaming.
- Attribute charts: p and u only, no np or c, and no Laney correction for overdispersion.
- Records stay in file order; the tool assumes the log is in time order.
- The tool checks the rules and indices listed above. It does not claim compliance with ISO 7870-2,
  ISO 22514, or any other standard, and its output needs review by a qualified engineer.

## References

- ISO 7870-2:2023, Control charts, Part 2: Shewhart control charts (edition 2). The tool computes the
  statistics listed above; it does not claim conformity to this or any other standard.
- ISO 22514-1 and ISO 22514-2, Statistical methods in process management, capability and performance
  (check the current editions).
- W. Nelson, "The Shewhart Control Chart - Tests for Special Causes", Journal of Quality Technology 16(4), 1984.
- R. B. D'Agostino and M. A. Stephens (eds.), *Goodness-of-Fit Techniques*, 1986 (Anderson-Darling critical value 0.752).
- Western Electric Company, *Statistical Quality Control Handbook*, 1956.
- D. C. Montgomery, *Introduction to Statistical Quality Control* (table of chart constants).

All data is synthetic. Machine names (M01 to M04) and characteristics are invented.

## License

MIT. See [LICENSE](LICENSE).
