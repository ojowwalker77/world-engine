//! The gene pool report, headless.
//!
//!   we-genes --report DIR [--runs N] [--generations N]
//!
//! Lives a band of founders for N generations on N seeds (default 400 runs, 10 generations),
//! alone, with strangers joining, and beside a bigger band, and writes `report.md` and
//! `data.json` into DIR.

use std::process::ExitCode;

use we_genes::report;

fn main() -> ExitCode {
    let mut dir = None;
    let mut runs = 400u64;
    let mut generations = 10usize;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        let mut val = || args.next().unwrap_or_default();
        match a.as_str() {
            "--report" => dir = Some(val()),
            "--runs" => runs = val().parse().unwrap_or(runs),
            "--generations" => generations = val().parse().unwrap_or(generations),
            _ => {
                eprintln!("usage: we-genes --report DIR [--runs N] [--generations N]");
                return ExitCode::FAILURE;
            }
        }
    }
    let Some(dir) = dir else {
        eprintln!("usage: we-genes --report DIR [--runs N] [--generations N]");
        return ExitCode::FAILURE;
    };
    let results = report::run(runs, generations);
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
