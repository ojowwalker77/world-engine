//! The gene pool report: a small band of founders over many generations, on many seeds, with
//! and without strangers joining, beside a bigger band. Written as `report.md` and `data.json`.

use std::fmt::Write;

use serde::Serialize;

use crate::band::{Band, Rules};
use crate::genome::LOCI;
use crate::traits::GIFTS;

/// One way of living to compare.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Case {
    pub name: &'static str,
    pub founders: usize,
    pub rules: Rules,
}

/// The cases the report compares.
pub fn cases() -> [Case; 3] {
    [
        Case {
            name: "11 founders alone",
            founders: 11,
            rules: Rules {
                room: 30,
                strangers: 0,
            },
        },
        Case {
            name: "11 founders, 1 stranger joins each generation",
            founders: 11,
            rules: Rules {
                room: 30,
                strangers: 1,
            },
        },
        Case {
            name: "40 founders alone",
            founders: 40,
            rules: Rules {
                room: 60,
                strangers: 0,
            },
        },
    ]
}

/// One generation, averaged over every run.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Row {
    pub generation: usize,
    /// Runs where the band still lives.
    pub alive_share: f32,
    pub adults: f32,
    /// Distinct copies per locus.
    pub variety: f32,
    pub heterozygosity: f32,
    /// What the population genetics law predicts from the band's own sizes: H0 times
    /// (1 - 1/(2N)) for each generation's N.
    pub heterozygosity_law: f32,
    pub children_born: f32,
    pub child_inbreeding: f32,
    pub died_young_share: f32,
    /// Share of children who died of matched hidden weaknesses.
    pub weakness_death_share: f32,
    /// Inclinations no adult carries.
    pub gifts_lost: f32,
    /// Runs that lost at least one inclination.
    pub runs_lost_a_gift: f32,
    /// Adults carrying each inclination, in [`GIFTS`] order.
    pub carriers: [f32; 6],
}

#[derive(Clone, Debug, Serialize)]
pub struct CaseResult {
    pub case: Case,
    pub rows: Vec<Row>,
}

/// Live every case on `runs` seeds for `generations` generations.
pub fn run(runs: u64, generations: usize) -> Vec<CaseResult> {
    cases()
        .into_iter()
        .map(|case| {
            let mut sums = vec![Row::default(); generations + 1];
            for seed in 0..runs {
                let mut band = Band::founders(case.founders, seed);
                let mut law = band.heterozygosity();
                let mut lost_any = false;
                for (g, row) in sums.iter_mut().enumerate() {
                    if g > 0 {
                        let n = band.adults.len() as f32;
                        if n > 0.0 {
                            law *= 1.0 - 1.0 / (2.0 * n);
                        }
                        let b = band.generation(case.rules);
                        row.children_born += b.born as f32;
                        row.child_inbreeding += b.inbreeding * b.born as f32;
                        row.died_young_share += b.died_young as f32;
                        row.weakness_death_share += b.died_of_weakness;
                    }
                    if band.adults.is_empty() {
                        continue;
                    }
                    row.alive_share += 1.0;
                    row.adults += band.adults.len() as f32;
                    row.variety += band.variety() as f32 / LOCI as f32;
                    row.heterozygosity += band.heterozygosity();
                    row.heterozygosity_law += law;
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
                row.generation = g;
                let alive = row.alive_share.max(1.0);
                let born = row.children_born.max(1.0);
                row.child_inbreeding /= born;
                row.died_young_share /= born;
                row.weakness_death_share /= born;
                row.children_born /= runs as f32;
                row.adults /= alive;
                row.variety /= alive;
                row.heterozygosity /= alive;
                row.heterozygosity_law /= alive;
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
    let _ = writeln!(s, "# Gene pool over generations\n");
    let _ = writeln!(
        s,
        "{runs} runs per case. Each generation adults pair at random (never with a brother or \
         sister), have children, about half of whom grow up, and the children become the next \
         adults. {LOCI} loci per person. Numbers are means over the runs where the band still \
         lives.\n"
    );
    for r in results {
        let _ = writeln!(s, "## {}\n", r.case.name);
        let _ = writeln!(
            s,
            "| gen | bands alive | adults | copies per locus | heterozygosity (law) | child inbreeding | died young | of weakness | inclinations lost | runs that lost one |"
        );
        let _ = writeln!(s, "|---|---|---|---|---|---|---|---|---|---|");
        for row in &r.rows {
            let _ = writeln!(
                s,
                "| {} | {} | {:.1} | {:.2} | {:.3} ({:.3}) | {} | {} | {} | {:.2} | {} |",
                row.generation,
                pct(row.alive_share),
                row.adults,
                row.variety,
                row.heterozygosity,
                row.heterozygosity_law,
                if row.generation == 0 {
                    "-".into()
                } else {
                    pct(row.child_inbreeding)
                },
                if row.generation == 0 {
                    "-".into()
                } else {
                    pct(row.died_young_share)
                },
                if row.generation == 0 {
                    "-".into()
                } else {
                    pct(row.weakness_death_share)
                },
                row.gifts_lost,
                pct(row.runs_lost_a_gift),
            );
        }
        let first = &r.rows[0];
        let last = r.rows.last().unwrap();
        let _ = writeln!(
            s,
            "\nCarriers of each inclination, first and last generation:\n"
        );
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
