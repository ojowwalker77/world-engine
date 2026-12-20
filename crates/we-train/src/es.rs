//! Evolution strategies (Salimans et al. 2017): from the current weights, try pairs of small
//! random changes, one each way; score every try by living with it; move the weights toward
//! the changes that lived better. Only the final score of each life is used, so nothing about
//! how to live is ever told to the brain.
//!
//! Scores are turned into ranks before use, so one lucky life cannot pull the weights far.
//! The step is Adam (Kingma and Ba 2015) with a little weight decay.
//!
//! Every try is its own seeded run, so tries run in parallel and the result does not depend on
//! how many threads ran them.

use rayon::prelude::*;

use crate::{Rng, mix};

#[derive(Clone, Debug)]
pub struct Es {
    pub theta: Vec<f32>,
    /// Size of the random changes.
    pub sigma: f32,
    /// Step size.
    pub lr: f32,
    /// Pairs of tries per generation.
    pub pairs: usize,
    pub decay: f32,
    /// The weights tried and moved, if not all: the rest stay as they are.
    pub mask: Option<Vec<bool>>,
    m: Vec<f32>,
    v: Vec<f32>,
    t: i32,
}

/// What a generation scored.
#[derive(Clone, Debug)]
pub struct Generation {
    pub mean: f64,
    pub best: f64,
    pub worst: f64,
}

impl Es {
    pub fn new(theta: Vec<f32>, pairs: usize, sigma: f32, lr: f32) -> Es {
        let d = theta.len();
        Es {
            theta,
            sigma,
            lr,
            pairs,
            decay: 0.005,
            mask: None,
            m: vec![0.0; d],
            v: vec![0.0; d],
            t: 0,
        }
    }

    fn noise(&self, seed: u64, d: usize) -> Vec<f32> {
        let mut r = Rng::new(seed);
        let mut eps: Vec<f32> = (0..d).map(|_| r.normal()).collect();
        if let Some(mask) = &self.mask {
            for (e, &on) in eps.iter_mut().zip(mask) {
                if !on {
                    *e = 0.0;
                }
            }
        }
        eps
    }

    /// The seeds of a generation's pairs of tries.
    pub fn seeds(&self, generation: u64) -> Vec<u64> {
        (0..self.pairs as u64).map(|p| mix(generation, p)).collect()
    }

    /// The weights of one try: the pair of `seed`, changed up (`up`) or down.
    pub fn tried(&self, seed: u64, up: bool) -> Vec<f32> {
        let eps = self.noise(seed, self.theta.len());
        let s = if up { self.sigma } else { -self.sigma };
        self.theta
            .iter()
            .zip(&eps)
            .map(|(t, e)| t + s * e)
            .collect()
    }

    /// One generation. `score(weights, gen)` lives a set of lives with those weights and
    /// returns their mean score; every try of a generation is scored on the same lives.
    pub fn step(&mut self, generation: u64, score: impl Fn(&[f32]) -> f64 + Sync) -> Generation {
        let seeds = self.seeds(generation);
        let tries: Vec<(f64, f64)> = seeds
            .par_iter()
            .map(|&s| (score(&self.tried(s, true)), score(&self.tried(s, false))))
            .collect();
        self.learn(&seeds, &tries)
    }

    /// Move the weights toward the tries that scored better: `tries[p]` is how the pair of
    /// `seeds[p]` scored, up and down.
    pub fn learn(&mut self, seeds: &[u64], tries: &[(f64, f64)]) -> Generation {
        let d = self.theta.len();
        // Centred ranks over all tries.
        let mut all: Vec<(f64, usize)> = tries
            .iter()
            .enumerate()
            .flat_map(|(p, &(u, dn))| [(u, 2 * p), (dn, 2 * p + 1)])
            .collect();
        all.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let n = all.len();
        let mut util = vec![0.0f32; n];
        for (r, &(_, idx)) in all.iter().enumerate() {
            util[idx] = r as f32 / (n - 1).max(1) as f32 - 0.5;
        }
        let mut grad = vec![0.0f32; d];
        for (p, &s) in seeds.iter().enumerate() {
            let w = util[2 * p] - util[2 * p + 1];
            if w == 0.0 {
                continue;
            }
            let eps = self.noise(s, d);
            for (g, e) in grad.iter_mut().zip(&eps) {
                *g += w * e;
            }
        }
        let scale = 1.0 / (n as f32 * self.sigma);
        self.t += 1;
        let (b1, b2) = (0.9f32, 0.999f32);
        let c1 = 1.0 - b1.powi(self.t);
        let c2 = 1.0 - b2.powi(self.t);
        for (j, gj) in grad.iter().enumerate() {
            if self.mask.as_ref().is_some_and(|m| !m[j]) {
                continue;
            }
            let g = gj * scale - self.decay * self.theta[j];
            self.m[j] = b1 * self.m[j] + (1.0 - b1) * g;
            self.v[j] = b2 * self.v[j] + (1.0 - b2) * g * g;
            self.theta[j] += self.lr * (self.m[j] / c1) / ((self.v[j] / c2).sqrt() + 1e-8);
        }
        let scores: Vec<f64> = tries.iter().flat_map(|&(u, d)| [u, d]).collect();
        Generation {
            mean: scores.iter().sum::<f64>() / scores.len().max(1) as f64,
            best: scores.iter().cloned().fold(f64::MIN, f64::max),
            worst: scores.iter().cloned().fold(f64::MAX, f64::min),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn climbs_a_simple_hill() {
        // Best at all weights 0.5: the score is minus the distance to it.
        let target = 0.5f32;
        let mut es = Es::new(vec![0.0; 20], 16, 0.1, 0.05);
        let score = |w: &[f32]| -> f64 {
            -w.iter()
                .map(|x| ((x - target) * (x - target)) as f64)
                .sum::<f64>()
        };
        let start = score(&es.theta);
        for g in 0..150 {
            es.step(g, score);
        }
        assert!(
            score(&es.theta) > start * 0.05,
            "{} from {}",
            score(&es.theta),
            start
        );
    }

    #[test]
    fn same_seeds_same_weights() {
        let score =
            |w: &[f32]| -> f64 { -w.iter().map(|x| (x * x) as f64).sum::<f64>() + w[0] as f64 };
        let mut a = Es::new(vec![0.3; 10], 4, 0.1, 0.05);
        let mut b = a.clone();
        for g in 0..5 {
            a.step(g, score);
            b.step(g, score);
        }
        assert_eq!(a.theta, b.theta);
    }
}
