//! The know-how report, headless.
//!
//!   we-know --report DIR [--runs N] [--years N]
//!
//! Lives a band of 11 founders for N years (default 150) on N seeds (default 400), with
//! know-how passed on in three ways: not at all, by watching, and by watching and teaching
//! children. Writes `report.md` and `data.json` into DIR.

use std::process::ExitCode;

use we_know::report;

fn main() -> ExitCode {
    let usage = "usage: we-know --report DIR [--runs N] [--years N]";
    let mut dir = None;
    let mut runs = 400u64;
    let mut years = 150u32;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        let mut val = || args.next().unwrap_or_default();
        match a.as_str() {
            "--report" => dir = Some(val()),
            "--runs" => runs = val().parse().unwrap_or(runs),
            "--years" => years = val().parse().unwrap_or(years),
            _ => {
                eprintln!("{usage}");
                return ExitCode::FAILURE;
            }
        }
    }
    let Some(dir) = dir else {
        eprintln!("{usage}");
        return ExitCode::FAILURE;
    };
    let results = report::run(runs, years);
    let md = report::markdown(&results, runs);
    let json = serde_json::to_string_pretty(&results).expect("report to json");
    if let Err(e) = std::fs::create_dir_all(&dir)
        .and_then(|_| std::fs::write(format!("{dir}/report.md"), &md))
        .and_then(|_| std::fs::write(format!("{dir}/data.json"), json))
    {
        eprintln!("writing {dir}: {e}");
        return ExitCode::FAILURE;
    }
    print!("{md}");
    ExitCode::SUCCESS
}
