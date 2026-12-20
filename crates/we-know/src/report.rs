//! The know-how report: a band of founders lives 150 years on many seeds, with know-how passed
//! on in different ways, and we count what the band still knows. Written as `report.md` and
//! `data.json`.

use std::fmt::Write;

use serde::Serialize;
use we_genes::band::Rules;

use crate::band::{KnowingBand, LEADER_AGE, LINE_OF_MASTERS, TRADITION_YEARS, Ways};
use crate::{CRAFT_COUNT, CRAFTS};

/// Founders in every case.
pub const FOUNDERS: usize = 11;
/// Years between rows.
pub const STEP: u32 = 15;

/// One way of passing know-how on.
#[derive(Clone, Debug, Serialize)]
pub struct Case {
    pub name: &'static str,
    pub ways: Ways,
}

/// The cases the report compares. The band lives the same life in each (same births, pairs
/// and deaths on the same seed); only what passes between heads differs.
pub fn cases() -> Vec<Case> {
    vec![
        Case {
            name: "no one passes know-how on (each learns only by doing, or finds it alone)",
            ways: Ways::ALONE,
        },
        Case {
            name: "people watch and pick things up, but no one teaches",
            ways: Ways {
                teach: false,
                ..Ways::ALL
            },
        },
        Case {
            name: "people watch, and children are taught",
            ways: Ways::ALL,
        },
    ]
}

/// The bands at one year, averaged over the runs where the band still lives.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Row {
    pub year: u32,
    pub alive_share: f32,
    pub people: f32,
    /// Crafts someone alive can do, of [`CRAFT_COUNT`].
    pub crafts_known: f32,
    /// Per craft: bands where someone can do it.
    pub known_share: [f32; CRAFT_COUNT],
    /// Per craft: people who can do it.
    pub knowers: [f32; CRAFT_COUNT],
    /// Per craft: people who do it well.
    pub skilled: [f32; CRAFT_COUNT],
    /// Per craft: bands where it is a tradition.
    pub tradition_share: [f32; CRAFT_COUNT],
    /// Per craft: bands that have lost it at least once by now.
    pub ever_lost_share: [f32; CRAFT_COUNT],
    /// Bands with at least one person who could be put forward to lead.
    pub leader_share: f32,
    /// People who could be put forward to lead.
    pub candidates: f32,
}

#[derive(Clone, Debug, Serialize)]
pub struct CaseResult {
    pub case: Case,
    pub rows: Vec<Row>,
}

/// Live every case on `runs` seeds for `years` years.
pub fn run(runs: u64, years: u32) -> Vec<CaseResult> {
    let steps = (years / STEP) as usize;
    cases()
        .into_iter()
        .map(|case| {
            let mut sums = vec![Row::default(); steps + 1];
            for seed in 0..runs {
                let mut b =
                    KnowingBand::founders(FOUNDERS, seed, case.ways, Rules { strangers: 0.0 });
                for (s, row) in sums.iter_mut().enumerate() {
                    if s > 0 {
                        b.live(STEP);
                    }
                    if b.band.people.is_empty() {
                        continue;
                    }
                    row.alive_share += 1.0;
                    row.people += b.band.people.len() as f32;
                    row.crafts_known += b.crafts_known() as f32;
                    for c in CRAFTS {
                        let i = c as usize;
                        let n = b.knowers(c);
                        row.known_share[i] += (n > 0) as u8 as f32;
                        row.knowers[i] += n as f32;
                        row.skilled[i] += b.skilled(c) as f32;
                        row.tradition_share[i] += b.tradition(c) as u8 as f32;
                        row.ever_lost_share[i] += (b.losses[i] > 0) as u8 as f32;
                    }
                    let n = b.leader_candidates().len();
                    row.leader_share += (n > 0) as u8 as f32;
                    row.candidates += n as f32;
                }
            }
            for (s, row) in sums.iter_mut().enumerate() {
                row.year = s as u32 * STEP;
                let alive = row.alive_share.max(1.0);
                row.people /= alive;
                row.crafts_known /= alive;
                for a in [
                    &mut row.known_share,
                    &mut row.knowers,
                    &mut row.skilled,
                    &mut row.tradition_share,
                    &mut row.ever_lost_share,
                ] {
                    for x in a.iter_mut() {
                        *x /= alive;
                    }
                }
                row.leader_share /= alive;
                row.candidates /= alive;
                row.alive_share /= runs as f32;
            }
            CaseResult { case, rows: sums }
        })
        .collect()
}

fn pct(x: f32) -> String {
    format!("{:.0}%", x * 100.0)
}

/// The report as Markdown.
pub fn markdown(results: &[CaseResult], runs: u64) -> String {
    let mut s = String::new();
    let _ = writeln!(s, "# Know-how, year by year\n");
    let _ = writeln!(
        s,
        "{runs} runs per case. {FOUNDERS} founders land knowing what settlers would: all can make \
         fire and work wood, about half fish well, one knows how to plant. The band lives the \
         stand-in yearly life from the gene pool report (no strangers); know-how is held only \
         in living heads. A craft held well by someone for {TRADITION_YEARS} years without a \
         break is a tradition. A master of a trade, {LEADER_AGE} or older, whose family line \
         has mastered it {LINE_OF_MASTERS} generations in a row (them included) can be put \
         forward to lead. Numbers are means over the runs where the band still lives.\n"
    );
    for r in results {
        let _ = writeln!(s, "## {}\n", r.case.name);
        let mut head = String::from("| year | bands alive | people | crafts known |");
        let mut rule = String::from("|---|---|---|---|");
        for c in CRAFTS {
            let _ = write!(head, " {} (known / hands / good) |", c.name());
            rule.push_str("---|");
        }
        head.push_str(" can put forward a leader (bands / people) |");
        rule.push_str("---|");
        let _ = writeln!(s, "{head}\n{rule}");
        for row in &r.rows {
            let _ = write!(
                s,
                "| {} | {} | {:.1} | {:.2} |",
                row.year,
                pct(row.alive_share),
                row.people,
                row.crafts_known
            );
            for i in 0..CRAFT_COUNT {
                let _ = write!(
                    s,
                    " {} / {:.1} / {:.1} |",
                    pct(row.known_share[i]),
                    row.knowers[i],
                    row.skilled[i]
                );
            }
            let _ = writeln!(s, " {} / {:.1} |", pct(row.leader_share), row.candidates);
        }
        let last = r.rows.last().expect("rows");
        let _ = writeln!(s, "\nAt year {}:\n", last.year);
        for c in CRAFTS {
            let i = c as usize;
            let _ = writeln!(
                s,
                "- {}: still known in {} of bands, lost at least once in {}, a tradition in {}",
                c.name(),
                pct(last.known_share[i]),
                pct(last.ever_lost_share[i]),
                pct(last.tradition_share[i])
            );
        }
        let _ = writeln!(s);
    }
    s
}
