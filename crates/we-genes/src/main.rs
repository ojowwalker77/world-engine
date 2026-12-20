//! The gene pool report, headless.
//!
//!   we-genes --report DIR [--runs N] [--passes N]
//!
//! Lives a band of 11 founders for N generation passes of 15 years on N seeds (default 400 runs,
//! 10 passes): alone, raised toward picks at every pass, and with strangers joining. Writes
//! `report.md` and `data.json` into DIR.

use std::process::ExitCode;

use we_genes::report;

fn main() -> ExitCode {
    let mut dir = None;
    let mut runs = 400u64;
    let mut passes = 10usize;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        let mut val = || args.next().unwrap_or_default();
        match a.as_str() {
            "--report" => dir = Some(val()),
            "--runs" => runs = val().parse().unwrap_or(runs),
            "--passes" => passes = val().parse().unwrap_or(passes),
            _ => {
                eprintln!("usage: we-genes --report DIR [--runs N] [--passes N]");
                return ExitCode::FAILURE;
            }
        }
    }
    let Some(dir) = dir else {
        eprintln!("usage: we-genes --report DIR [--runs N] [--passes N]");
        return ExitCode::FAILURE;
    };
    let results = report::run(runs, passes);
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
