//! The sim thread. Plain Rust only: nothing here may touch a Godot type, because gdext's
//! threading support is still experimental and Godot objects are not safe to use off the main
//! thread.

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use we_core::prelude::*;
use we_world::drift::{Cell, Drift, Drifter};

/// What the view may read: a copy made at the end of a tick, never live world state.
#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub tick: u64,
    pub hash: u64,
    pub cells: Vec<(i32, i32)>,
}

enum Control {
    Advance(u32),
    Stop,
}

/// Owns the sim thread. Dropping it stops the thread.
pub struct SimThread {
    tx: Sender<Control>,
    latest: Arc<Mutex<Snapshot>>,
    handle: Option<JoinHandle<()>>,
}

impl SimThread {
    pub fn start(seed: u64) -> Self {
        let (tx, rx) = mpsc::channel();
        let latest = Arc::new(Mutex::new(Snapshot::default()));
        let out = latest.clone();
        let handle = std::thread::Builder::new()
            .name("we-sim".into())
            .spawn(move || run(seed, rx, out))
            .expect("could not start sim thread");
        Self {
            tx,
            latest,
            handle: Some(handle),
        }
    }

    /// Ask the sim to run `ticks` more ticks. Returns at once.
    pub fn advance(&self, ticks: u32) {
        if ticks > 0 {
            let _ = self.tx.send(Control::Advance(ticks));
        }
    }

    /// The most recent finished snapshot.
    pub fn latest(&self) -> Snapshot {
        self.latest.lock().map(|s| s.clone()).unwrap_or_default()
    }
}

impl Drop for SimThread {
    fn drop(&mut self) {
        let _ = self.tx.send(Control::Stop);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn snapshot(sim: &mut Sim<NoGame>) -> Snapshot {
    let mut q = sim
        .world_mut()
        .query_filtered::<(&StableId, &Cell), With<Drifter>>();
    let mut rows: Vec<_> = q
        .iter(sim.world())
        .map(|(id, c)| (*id, (c.x, c.y)))
        .collect();
    rows.sort_unstable_by_key(|(id, _)| *id);
    Snapshot {
        tick: sim.tick().0,
        hash: sim.state_hash(),
        cells: rows.into_iter().map(|(_, c)| c).collect(),
    }
}

fn run(seed: u64, rx: Receiver<Control>, out: Arc<Mutex<Snapshot>>) {
    let mut sim: Sim<NoGame> = SimBuilder::new(seed).add_plugin(Drift::default()).build();
    if let Ok(mut s) = out.lock() {
        *s = snapshot(&mut sim);
    }
    while let Ok(msg) = rx.recv() {
        match msg {
            Control::Advance(n) => {
                sim.run(n as u64);
                let snap = snapshot(&mut sim);
                if let Ok(mut s) = out.lock() {
                    *s = snap;
                }
            }
            Control::Stop => break,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thread_matches_direct_run() {
        let t = SimThread::start(7);
        t.advance(25);
        t.advance(25);
        // Wait for the thread to catch up.
        let snap = loop {
            let s = t.latest();
            if s.tick == 50 {
                break s;
            }
            std::thread::yield_now();
        };
        let mut direct: Sim<NoGame> = SimBuilder::new(7).add_plugin(Drift::default()).build();
        direct.run(50);
        assert_eq!(snap.hash, direct.state_hash());
    }
}
