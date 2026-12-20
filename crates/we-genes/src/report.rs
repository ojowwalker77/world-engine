//! The gene pool report: a band of founders lives pass after pass, on many seeds, alone, raised
//! toward one trait every pass, and with strangers joining. Written as `report.md` and
//! `data.json`.

use std::fmt::Write;

use serde::Serialize;

use crate::band::{Band, PASS_YEARS, Rules};
use crate::traits::{GIFTS, Trait};

/// One way of living to compare.
#[derive(Clone, Debug, Serialize)]
pub struct Case {
    pub name: &'static str,
    pub founders: usize,
    pub rules: Rules,
    /// Traits the elders raise the children toward at every pass.
    pub picks: Vec<Trait>,
}

/// The cases the report compares.
pub fn cases() -> Vec<Case> {
    vec![
        Case {
            name: "11 founders alone",
            founders: 11,
            rules: Rules { strangers: 0.0 },
            picks: vec![],
        },
        Case {
            name: "11 founders alone, children raised bold and to the sea at every pass",
            founders: 11,
            rules: Rules { strangers: 0.0 },
            picks: vec![Trait::Boldness, Trait::Sea],
        },
        Case {
            name: "11 founders, a stranger joins about every 15 years",
            founders: 11,
            rules: Rules { strangers: 1.0 },
            picks: vec![],
        },
    ]
}

/// The band at one pass, averaged over every run.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Row {
    pub pass: usize,
    pub year: u32,
    /// Runs where the band still lives.
    pub alive_share: f32,
    pub people: f32,
    pub grown: f32,
    pub elders: f32,
    pub heterozygosity: f32,
    pub inbreeding: f32,
    /// Share of children born in the pass who died before growing up.
    pub died_young_share: f32,
    /// Share of children born in the pass who died of matched hidden weaknesses.
    pub weakness_death_share: f32,
    /// Inclinations no one carries.
    pub gifts_lost: f32,
    /// Runs that have lost at least one inclination.
    pub runs_lost_a_gift: f32,
    pub boldness: f32,
    /// People carrying each inclination, in [`GIFTS`] order.
    pub carriers: [f32; 6],
}

#[derive(Clone, Debug, Serialize)]
pub struct CaseResult {
    pub case: Case,
    pub rows: Vec<Row>,
}

/// Live every case on `runs` seeds for `passes` generation passes.
pub fn run(runs: u64, passes: usize) -> Vec<CaseResult> {
    cases()
        .into_iter()
        .map(|case| {
            let mut sums = vec![Row::default(); passes + 1];
            let mut born = vec![0.0f32; passes + 1];
            for seed in 0..runs {
                let mut band = Band::founders(case.founders, seed);
                let mut lost_any = false;
                for (g, row) in sums.iter_mut().enumerate() {
                    if g > 0 {
                        let t = band.pass(&case.picks, case.rules);
                        born[g] += t.born as f32;
                        row.died_young_share += t.died_young as f32;
                        row.weakness_death_share += t.died_of_weakness as f32;
                    }
                    if band.people.is_empty() {
                        continue;
                    }
                    row.alive_share += 1.0;
                    row.people += band.people.len() as f32;
                    row.grown += band.grown().count() as f32;
                    row.elders += band.elders() as f32;
                    row.heterozygosity += band.heterozygosity();
                    row.inbreeding += band.inbreeding();
                    row.boldness += band.mean_temperament(Trait::Boldness);
                    let c = band.gift_carriers();
                    let lost = c.iter().filter(|&&n| n == 0).count();
                    lost_any |= lost > 0;
                    row.gifts_lost += lost as f32;
                    row.runs_lost_a_gift += lost_any as u8 as f32;
                    for (sum, n) in row.carriers.iter_mut().zip(c) {
                        *sum += n as f32;
                    }
                }
            }
            for (g, row) in sums.iter_mut().enumerate() {
                row.pass = g;
                row.year = g as u32 * PASS_YEARS;
                let alive = row.alive_share.max(1.0);
                let b = born[g].max(1.0);
                row.died_young_share /= b;
                row.weakness_death_share /= b;
                row.people /= alive;
                row.grown /= alive;
                row.elders /= alive;
                row.heterozygosity /= alive;
                row.inbreeding /= alive;
                row.boldness /= alive;
                row.gifts_lost /= alive;
                row.runs_lost_a_gift /= alive;
                for c in &mut row.carriers {
                    *c /= alive;
                }
                row.alive_share /= runs as f32;
            }
            CaseResult { case, rows: sums }
        })
        .collect()
}

fn pct(x: f32) -> String {
    format!("{:.1}%", x * 100.0)
}

/// The report as Markdown.
pub fn markdown(results: &[CaseResult], runs: u64) -> String {
    let mut s = String::new();
    let _ = writeln!(s, "# Gene pool, pass by pass\n");
    let _ = writeln!(
        s,
        "{runs} runs per case. Each pass jumps {PASS_YEARS} years of a stand-in yearly life: \
         people die by age, pair (never with a parent, brother or sister), and have children. \
         One pick per elder (40 or older) at the pass. Numbers are means over the runs where \
         the band still lives.\n"
    );
    for r in results {
        let _ = writeln!(s, "## {}\n", r.case.name);
        let _ = writeln!(
            s,
            "| pass | year | bands alive | people | grown | elders | heterozygosity | inbreeding | died young | of weakness | inclinations lost | runs that lost one | boldness |"
        );
        let _ = writeln!(s, "|---|---|---|---|---|---|---|---|---|---|---|---|---|");
        for row in &r.rows {
            let first = row.pass == 0;
            let _ = writeln!(
                s,
                "| {} | {} | {} | {:.1} | {:.1} | {:.1} | {:.3} | {} | {} | {} | {:.2} | {} | {:+.2} |",
                row.pass,
                row.year,
                pct(row.alive_share),
                row.people,
                row.grown,
                row.elders,
                row.heterozygosity,
                pct(row.inbreeding),
                if first {
                    "-".into()
                } else {
                    pct(row.died_young_share)
                },
                if first {
                    "-".into()
                } else {
                    pct(row.weakness_death_share)
                },
                row.gifts_lost,
                pct(row.runs_lost_a_gift),
                row.boldness,
            );
        }
        let first = &r.rows[0];
        let last = r.rows.last().unwrap();
        let _ = writeln!(s, "\nCarriers of each inclination, first and last pass:\n");
        for (i, t) in GIFTS.iter().enumerate() {
            let _ = writeln!(
                s,
                "- {}: {:.1} -> {:.1}",
                t.name(),
                first.carriers[i],
                last.carriers[i]
            );
        }
        let _ = writeln!(s);
    }
    s
}
