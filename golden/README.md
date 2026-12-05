# Golden files

Each folder holds one case: `args.txt` (the command after the program name), `exit_code.txt`,
`stdout.txt`, `stderr.txt`, and the files that the command wrote (`report.json`, `attr.json`, or
`records.csv`). The original Python tool `machine-log-toolkit` (Python 3.14) made all of them. Each
command ran with `golden/inputs/` as the working folder. Line ends are LF.

`tests/golden.rs` copies `golden/inputs/` to a temporary folder, runs the port with the same arguments,
and compares the exit code, stdout, and stderr as text, `records.csv` as text, and the JSON files key by key
(same keys, same key order, same integers and strings, floats equal to a relative 1e-9).

| Case | Kind | What it covers |
|---|---|---|
| report_planted | planted defects | The README demo: LOG001, LOG002, LOG003, LOG005, WE1 to WE4, WE1R, CAP002 |
| report_v2 | planted defects | `--rules both --type xbar-s --assumptions`: NEL rules, WE1S, X-bar/S, DAT001, DAT002 |
| report_clean | clean | One characteristic with no finding, exit 0 |
| report_jsonl_size | edge | JSONL input, `--size 2`, `--baseline 20`, `--rules nelson` |
| report_base19 | edge | BASE001, exit 2 |
| parse_kv | clean | key=value log, `--out records.csv` |
| parse_csv | planted defects | CSV log with four rejected lines |
| parse_bad_csv | edge | Hand-made CSV lines: ISO 8601 forms, underscores, `inf`, quoted commas, duplicates |
| parse_bad_jsonl | edge | Hand-made JSONL lines: true, null, NaN, arrays, numbers as names, `timestamp` keys |
| attr_p | planted defects | p chart, ATT1 at P25 |
| attr_u | edge | u chart with `--baseline 25` |
| attr_short | edge | BASE001 for an attribute file with one period |

Inputs: `presses.csv`, `presses.jsonl`, `presses.kv`, `specs.json`, and `attributes.csv` are copies of the
synthetic samples of the original. `clean_length.csv` is the `length_mm` lines of `presses.csv` without the
duplicate and bad lines. `bad_lines.csv`, `bad_lines.jsonl`, and `short_attr.csv` are small synthetic files
made for this port; their expected outputs still come from the original tool.

All data is synthetic.
