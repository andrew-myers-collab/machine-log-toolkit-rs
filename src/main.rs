//! Entry point: run the command line, print its output, and exit with its code.

use std::io::Write;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (code, out, err) = mlt::cli::run(&args);
    let mut stdout = std::io::stdout();
    let _ = stdout.write_all(out.as_bytes());
    let _ = stdout.flush();
    let mut stderr = std::io::stderr();
    let _ = stderr.write_all(err.as_bytes());
    let _ = stderr.flush();
    std::process::exit(code);
}
