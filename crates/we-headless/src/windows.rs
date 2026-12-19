//! Windows: which square of the land has the most different things in it.
//!
//!   we-headless --rift-floor --land 136 --seed 85 --ticks 12960 --windows DIR [--window-m 100] [--mark X,Y]
//!
//! Slides a square window (`--window-m` metres, default 100) over the land and counts the
//! separate things the sim made inside it that a person standing there could see: open water
//! with a shore, a stream, a spring, marsh, a reed bed, bare rock, a steep bank or ledge, open
//! ground, a closed wood, the main tree and bush kinds (up to three and two), and a few
//! metres of rise. The score is how many of those are there. Nothing is placed or guessed: the
//! window only looks at what the land, water and plants already are.
//!
//! Writes `windows.md` (the best three separate windows and what is in each, plus the window
//! around `--mark` if given), `overview.png` (the plants map with the three boxed in white, the
//! marked one in red) and `window-1.png` .. `window-3.png` (each window, enlarged).

use std::fmt::Write as _;

use we_world::land::Land;
use we_world::land::water::kind;
use we_world::life::plants::{ALL, FULL, Layer, Plants};

use crate::map;

/// One window and what was found in it.
pub struct Window {
    /// Top-left cell.
    pub x: usize,
    pub y: usize,
    /// Cells across.
    pub size: usize,
    /// The things found, in words.
    pub things: Vec<String>,
    /// Share of dry land under tree or bush cover, 0..1.
    pub woody: f64,
    /// Share of the window that is water.
    pub water: f64,
}

impl Window {
    pub fn score(&self) -> usize {
        self.things.len()
    }
    fn centre(&self) -> (usize, usize) {
        (self.x + self.size / 2, self.y + self.size / 2)
    }
}

/// Look at the window whose top-left cell is (x0, y0).
pub fn look(land: &Land, p: &Plants, x0: usize, y0: usize, size: usize) -> Window {
    let w = &land.water;
    let full = FULL as f64;
    let mut cells = Vec::with_capacity(size * size);
    for y in y0..y0 + size {
        for x in x0..x0 + size {
            cells.push(land.index(x, y));
        }
    }
    let total = cells.len() as f64;
    let count = |f: &dyn Fn(usize) -> bool| cells.iter().filter(|&&i| f(i)).count();
    let wet = |i: usize| land.is_sea(i) || w.is(i, kind::POND);
    let dry: Vec<usize> = cells.iter().copied().filter(|&i| !wet(i)).collect();
    let dry_n = dry.len().max(1) as f64;
    let layer_share = |i: usize, l: Layer| {
        ALL.iter()
            .filter(|k| k.traits().layer == l)
            .map(|&k| p.get(k, i) as f64)
            .sum::<f64>()
            / full
    };
    let woody_at =
        |i: usize| (layer_share(i, Layer::Canopy) + layer_share(i, Layer::Shrub)).min(1.0);

    let mut things = Vec::new();
    let water = count(&wet) as f64 / total;
    if (0.05..=0.6).contains(&water) {
        things.push(format!(
            "open water with a shore ({:.0}% of the window)",
            water * 100.0
        ));
    }
    let stream = count(&|i| w.is(i, kind::STREAM) && !w.is(i, kind::POND));
    if stream >= 3 {
        let seasonal = count(&|i| w.is(i, kind::STREAM) && w.is(i, kind::SEASONAL));
        let how = if seasonal * 2 > stream {
            "seasonal stream"
        } else {
            "stream"
        };
        things.push(format!("{how} ({stream} cells)"));
    }
    let springs = count(&|i| w.is(i, kind::SPRING));
    if springs > 0 {
        things.push(format!("spring ({springs} cells)"));
    }
    let marsh = count(&|i| w.is(i, kind::MARSH));
    if marsh >= 3 {
        things.push(format!("marsh ({marsh} cells)"));
    }
    let reeds = dry
        .iter()
        .filter(|&&i| {
            ALL.iter()
                .filter(|k| k.traits().layer == Layer::Ground && !k.traits().cures)
                .map(|&k| p.get(k, i) as f64)
                .sum::<f64>()
                / full
                > 0.3
        })
        .count();
    if reeds >= 3 {
        things.push(format!("reed bed ({reeds} cells)"));
    }
    let bare = dry.iter().filter(|&&i| land.soil.depth[i] == 0).count();
    if bare >= 3 {
        things.push(format!("bare rock ({bare} cells)"));
    }
    let steep = dry.iter().filter(|&&i| land.slope(i) > 0.3).count();
    if steep >= 3 {
        things.push(format!("steep bank or ledge ({steep} cells)"));
    }
    let open = dry.iter().filter(|&&i| woody_at(i) < 0.3).count() as f64 / dry_n;
    if open >= 0.2 && !dry.is_empty() {
        things.push(format!("open ground ({:.0}% of the land)", open * 100.0));
    }
    let closed = dry
        .iter()
        .filter(|&&i| layer_share(i, Layer::Canopy) >= 0.6)
        .count() as f64
        / dry_n;
    if closed >= 0.15 && !dry.is_empty() {
        things.push(format!("closed wood ({:.0}% of the land)", closed * 100.0));
    }
    // Each tree or bush kind with a real share of the cover is a thing to see, but only the
    // three main tree kinds and two main bush kinds count: past that, more kinds of tree make
    // a wood richer, not a place more varied.
    for (l, least, keep) in [(Layer::Canopy, 0.02, 3), (Layer::Shrub, 0.03, 2)] {
        let mut kinds: Vec<(f64, &str)> = ALL
            .iter()
            .filter(|k| k.traits().layer == l)
            .map(|&k| {
                let share = dry.iter().map(|&i| p.get(k, i) as f64).sum::<f64>() / full / dry_n;
                (share, k.traits().name)
            })
            .filter(|&(share, _)| share >= least)
            .collect();
        kinds.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (share, name) in kinds.into_iter().take(keep) {
            things.push(format!(
                "{} ({:.0}% cover)",
                name.replace('_', " "),
                share * 100.0
            ));
        }
    }
    let mut h: Vec<f64> = dry.iter().map(|&i| land.height_m(i)).collect();
    h.sort_by(f64::total_cmp);
    if h.len() > 10 {
        let rise = h[h.len() * 98 / 100] - h[h.len() * 2 / 100];
        if rise >= 4.0 {
            things.push(format!("{rise:.0} m of rise"));
        }
    }
    let woody = dry.iter().map(|&i| woody_at(i)).sum::<f64>() / dry_n;
    Window {
        x: x0,
        y: y0,
        size,
        things,
        woody,
        water,
    }
}

/// Every window, two cells apart, best first. Ties go to the more open window.
pub fn all(land: &Land, p: &Plants, size: usize) -> Vec<Window> {
    let n = land.size();
    let mut v = Vec::new();
    if size > n {
        return v;
    }
    for y in (0..=n - size).step_by(2) {
        for x in (0..=n - size).step_by(2) {
            v.push(look(land, p, x, y, size));
        }
    }
    v.sort_by(|a, b| {
        b.score()
            .cmp(&a.score())
            .then(a.woody.total_cmp(&b.woody))
            .then((a.y, a.x).cmp(&(b.y, b.x)))
    });
    v
}

/// The best `k` windows that overlap each other by at most a quarter of their width.
pub fn best(all: &[Window], k: usize) -> Vec<&Window> {
    let mut out: Vec<&Window> = Vec::new();
    for w in all {
        let apart = |o: &&Window| {
            let (ax, ay) = w.centre();
            let (bx, by) = o.centre();
            ax.abs_diff(bx).max(ay.abs_diff(by)) * 4 >= w.size * 3
        };
        if out.iter().all(apart) {
            out.push(w);
            if out.len() == k {
                break;
            }
        }
    }
    out
}

fn describe(s: &mut String, title: &str, w: &Window, cell_m: usize) {
    let (cx, cy) = w.centre();
    let _ = writeln!(
        s,
        "## {title}\n\nCells {}..{} across, {}..{} down (centre {cx}, {cy}; {} m from the west edge, {} m from the north). \
         Score {}. Water {:.0}% of the window, tree and bush cover {:.0}% of the land.\n",
        w.x,
        w.x + w.size - 1,
        w.y,
        w.y + w.size - 1,
        cx * cell_m,
        cy * cell_m,
        w.score(),
        w.water * 100.0,
        w.woody * 100.0
    );
    for t in &w.things {
        let _ = writeln!(s, "- {t}");
    }
    let _ = writeln!(s);
}

fn frame(img: &mut [u8], n: usize, w: &Window, rgb: [u8; 3]) {
    let (x1, y1) = (w.x + w.size - 1, w.y + w.size - 1);
    for x in w.x..=x1 {
        for y in [w.y, y1] {
            img[(y * n + x) * 3..(y * n + x) * 3 + 3].copy_from_slice(&rgb);
        }
    }
    for y in w.y..=y1 {
        for x in [w.x, x1] {
            img[(y * n + x) * 3..(y * n + x) * 3 + 3].copy_from_slice(&rgb);
        }
    }
}

fn crop(img: &[u8], n: usize, w: &Window, scale: usize) -> Vec<u8> {
    let side = w.size * scale;
    let mut out = Vec::with_capacity(side * side * 3);
    for py in 0..side {
        for px in 0..side {
            let (x, y) = (w.x + px / scale, w.y + py / scale);
            out.extend_from_slice(&img[(y * n + x) * 3..(y * n + x) * 3 + 3]);
        }
    }
    map::png(side, side, &out)
}

/// Score the land and write the report and pictures into `dir`.
pub fn write(
    dir: &str,
    land: &Land,
    p: &Plants,
    burn: Option<&[u8]>,
    window_m: usize,
    mark: Option<(usize, usize)>,
) -> std::io::Result<Vec<String>> {
    let n = land.size();
    let cell_m = land.config.cell_m as usize;
    let size = (window_m / cell_m).clamp(4, n);
    let every = all(land, p, size);
    let top = best(&every, 3);
    let marked = mark.map(|(cx, cy)| {
        let x = cx.saturating_sub(size / 2).min(n - size);
        let y = cy.saturating_sub(size / 2).min(n - size);
        look(land, p, x, y, size)
    });

    let mut s = String::new();
    let _ = writeln!(
        s,
        "# Windows of {} m ({size} cells of {cell_m} m)\n\n{} windows looked at. Score = how many separate things the sim made inside the window. \
         Best score {}, median {}.\n",
        size * cell_m,
        every.len(),
        every.first().map_or(0, |w| w.score()),
        every.get(every.len() / 2).map_or(0, |w| w.score())
    );
    for (k, w) in top.iter().enumerate() {
        describe(&mut s, &format!("Window {}", k + 1), w, cell_m);
    }
    if let Some(w) = &marked {
        describe(&mut s, "Marked window (for comparison)", w, cell_m);
    }

    std::fs::create_dir_all(dir)?;
    let path = |f: &str| std::path::Path::new(dir).join(f);
    std::fs::write(path("windows.md"), &s)?;
    let mut img = map::plants_pixels(land, p, burn);
    for (k, w) in top.iter().enumerate() {
        std::fs::write(path(&format!("window-{}.png", k + 1)), crop(&img, n, w, 12))?;
    }
    if let Some(w) = &marked {
        std::fs::write(path("window-marked.png"), crop(&img, n, w, 12))?;
        frame(&mut img, n, w, [230, 40, 40]);
    }
    for w in &top {
        frame(&mut img, n, w, [255, 255, 255]);
    }
    let mut big = Vec::with_capacity(n * n * 3 * 16);
    for py in 0..n * 4 {
        for px in 0..n * 4 {
            let i = ((py / 4) * n + px / 4) * 3;
            big.extend_from_slice(&img[i..i + 3]);
        }
    }
    std::fs::write(path("overview.png"), map::png(n * 4, n * 4, &big))?;
    Ok(top
        .iter()
        .map(|w| format!("({}, {}) score {}", w.centre().0, w.centre().1, w.score()))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(x: usize, y: usize, score: usize) -> Window {
        Window {
            x,
            y,
            size: 20,
            things: vec![String::new(); score],
            woody: 0.0,
            water: 0.0,
        }
    }

    #[test]
    fn best_keeps_windows_apart() {
        let all = vec![w(0, 0, 9), w(2, 0, 9), w(16, 0, 8), w(40, 40, 7)];
        let b = best(&all, 3);
        let at: Vec<(usize, usize)> = b.iter().map(|w| (w.x, w.y)).collect();
        assert_eq!(at, vec![(0, 0), (16, 0), (40, 40)]);
    }
}
