//! Square grid helpers and the shared bits of land generation: smooth noise, depression
//! filling and drainage.
//!
//! Generation uses `f64`, but only `+ - * /` and `sqrt`, which IEEE 754 rounds exactly the same
//! on every machine; no `sin`, `exp` or `powf`, whose results differ between math libraries.
//! Loops run in a fixed order and nothing is summed in parallel. Results are stored as integers.

use std::cmp::Ordering;
use std::collections::BinaryHeap;

use we_core::rng::Rng;

pub const DIAG: f64 = std::f64::consts::SQRT_2;
/// Neighbour offsets, a fixed order so ties always break the same way.
pub const N8: [(i32, i32, f64); 8] = [
    (1, 0, 1.0),
    (-1, 0, 1.0),
    (0, 1, 1.0),
    (0, -1, 1.0),
    (1, 1, DIAG),
    (-1, -1, DIAG),
    (1, -1, DIAG),
    (-1, 1, DIAG),
];

#[derive(Clone, Copy, Debug)]
pub struct Grid {
    pub n: usize,
}

impl Grid {
    #[allow(clippy::len_without_is_empty)]
    pub fn len(&self) -> usize {
        self.n * self.n
    }
    pub fn xy(&self, i: usize) -> (usize, usize) {
        (i % self.n, i / self.n)
    }
    /// Neighbours of `i` with their distance in cells.
    pub fn around(&self, i: usize) -> impl Iterator<Item = (usize, f64)> + '_ {
        let (x, y) = self.xy(i);
        let n = self.n as i32;
        N8.iter().filter_map(move |&(dx, dy, d)| {
            let (nx, ny) = (x as i32 + dx, y as i32 + dy);
            (nx >= 0 && ny >= 0 && nx < n && ny < n)
                .then(|| (ny as usize * self.n + nx as usize, d))
        })
    }
}

/// Smooth value noise in 0..1, lattice every `cell` cells, smoothstep blended.
pub fn noise(n: usize, cell: usize, rng: &mut Rng) -> Vec<f64> {
    let m = n / cell + 2;
    let lattice: Vec<f64> = (0..m * m).map(|_| rng.unit_f32() as f64).collect();
    let at = |x: usize, y: usize| lattice[y * m + x];
    let s = |t: f64| t * t * (3.0 - 2.0 * t);
    let mut out = Vec::with_capacity(n * n);
    for y in 0..n {
        let (gy, fy) = (y / cell, s((y % cell) as f64 / cell as f64));
        for x in 0..n {
            let (gx, fx) = (x / cell, s((x % cell) as f64 / cell as f64));
            let top = at(gx, gy) * (1.0 - fx) + at(gx + 1, gy) * fx;
            let bot = at(gx, gy + 1) * (1.0 - fx) + at(gx + 1, gy + 1) * fx;
            out.push(top * (1.0 - fy) + bot * fy);
        }
    }
    out
}

/// Octaves of noise, weights summing to 1.
pub fn fbm(n: usize, rng: &mut Rng, octaves: &[(usize, f64)]) -> Vec<f64> {
    let mut out = vec![0.0; n * n];
    for &(cell, w) in octaves {
        for (o, v) in out.iter_mut().zip(noise(n, cell.max(1), rng)) {
            *o += v * w;
        }
    }
    out
}

#[derive(PartialEq)]
struct Node(f64, usize);
impl Eq for Node {}
impl Ord for Node {
    fn cmp(&self, o: &Self) -> Ordering {
        // Lowest first, then lowest index: a total order, so the fill is the same everywhere.
        o.0.total_cmp(&self.0).then(o.1.cmp(&self.1))
    }
}
impl PartialOrd for Node {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

/// Drainage of a heightmap toward its outlets.
pub struct Drainage {
    /// Height with every hollow filled to its spill point, plus a tiny tilt so water on flats
    /// still flows (priority flood with epsilon).
    pub filled: Vec<f64>,
    /// Where each cell's water goes next (itself at an outlet).
    pub to: Vec<usize>,
    /// Distance to `to`, in cells.
    pub dist: Vec<f64>,
    /// Cells ordered so every cell comes after the cell it drains to.
    pub order: Vec<usize>,
}

const EPS: f64 = 1e-4;

/// Fill hollows from `outlets` inward and route each cell to its steepest lower neighbour on the
/// filled surface.
pub fn drain(g: Grid, h: &[f64], outlets: &[usize]) -> Drainage {
    let mut filled = vec![f64::INFINITY; g.len()];
    let mut heap = BinaryHeap::with_capacity(g.len() / 8);
    let mut order = Vec::with_capacity(g.len());
    for &o in outlets {
        if filled[o].is_infinite() {
            filled[o] = h[o];
            heap.push(Node(h[o], o));
        }
    }
    while let Some(Node(f, i)) = heap.pop() {
        order.push(i);
        for (j, _) in g.around(i) {
            if filled[j].is_infinite() {
                let fj = if h[j] > f + EPS { h[j] } else { f + EPS };
                filled[j] = fj;
                heap.push(Node(fj, j));
            }
        }
    }
    let mut to: Vec<usize> = (0..g.len()).collect();
    let mut dist = vec![1.0; g.len()];
    for i in 0..g.len() {
        let mut best = 0.0;
        for (j, d) in g.around(i) {
            let s = (filled[i] - filled[j]) / d;
            if s > best {
                best = s;
                to[i] = j;
                dist[i] = d;
            }
        }
    }
    Drainage {
        filled,
        to,
        dist,
        order,
    }
}

impl Drainage {
    /// Sum `local` downstream: each cell gets its own value plus everything that drains into it.
    pub fn accumulate(&self, local: &[f64]) -> Vec<f64> {
        let mut acc = local.to_vec();
        for &i in self.order.iter().rev() {
            let r = self.to[i];
            if r != i {
                acc[r] += acc[i];
            }
        }
        acc
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pit_fills_and_drains_out() {
        let g = Grid { n: 5 };
        let mut h = vec![10.0; 25];
        h[12] = 1.0; // a pit in the middle
        for y in 0..5 {
            h[y * 5] = 0.0; // west edge is the outlet
        }
        let outlets: Vec<usize> = (0..5).map(|y| y * 5).collect();
        let d = drain(g, &h, &outlets);
        assert!(d.filled[12] >= 10.0);
        // Every cell reaches an outlet.
        for start in 0..25 {
            let mut i = start;
            for _ in 0..30 {
                i = d.to[i];
            }
            assert!(outlets.contains(&i));
        }
        assert_eq!(d.order.len(), 25);
        let acc = d.accumulate(&[1.0; 25]);
        let total: f64 = outlets.iter().map(|&o| acc[o]).sum();
        assert_eq!(total, 25.0);
    }
}
