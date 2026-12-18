//! Godot bridge (stub). `WorldView` is a Node that runs the sim on its own thread at a fixed tick
//! rate and exposes the latest snapshot to GDScript. Drawing (terrain, MultiMesh crowds, the
//! pixel pipeline) comes later; this proves the boundary: Godot drives time, the sim never calls
//! Godot.

pub mod snapshot;
pub mod valley;

use godot::prelude::*;
use we_core::time::FixedClock;

use snapshot::SimThread;

struct WorldEngineExtension;

#[gdextension]
unsafe impl ExtensionLibrary for WorldEngineExtension {}

/// Ticks per second of game time at speed 1.
const TICK_RATE: u32 = 20;

#[derive(GodotClass)]
#[class(base = Node)]
pub struct WorldView {
    #[export]
    seed: i64,
    #[export]
    autostart: bool,
    clock: FixedClock,
    sim: Option<SimThread>,
    base: Base<Node>,
}

#[godot_api]
impl INode for WorldView {
    fn init(base: Base<Node>) -> Self {
        Self {
            seed: 1,
            autostart: true,
            clock: FixedClock::new(TICK_RATE),
            sim: None,
            base,
        }
    }

    fn ready(&mut self) {
        if self.autostart {
            self.start_world();
        }
    }

    fn process(&mut self, delta: f64) {
        if let Some(sim) = &self.sim {
            let ticks = self
                .clock
                .advance(std::time::Duration::from_secs_f64(delta.max(0.0)));
            sim.advance(ticks);
        }
    }
}

#[godot_api]
impl WorldView {
    /// (Re)start the world from `seed`.
    #[func]
    fn start_world(&mut self) {
        self.sim = None; // stops any running thread first
        self.clock = FixedClock::new(TICK_RATE);
        self.sim = Some(SimThread::start(self.seed as u64));
    }

    /// 0 pauses; 1 is normal; higher is faster.
    #[func]
    fn set_speed(&mut self, speed: i64) {
        self.clock.speed = speed.clamp(0, 64) as u32;
    }

    #[func]
    fn get_tick(&self) -> i64 {
        self.sim.as_ref().map_or(0, |s| s.latest().tick as i64)
    }

    /// World hash as hex, for desync checks from GDScript.
    #[func]
    fn get_state_hash(&self) -> GString {
        let h = self.sim.as_ref().map_or(0, |s| s.latest().hash);
        GString::from(&format!("{h:016x}"))
    }

    /// Walker cells from the latest snapshot.
    #[func]
    fn get_cells(&self) -> PackedVector2Array {
        let snap = self.sim.as_ref().map(|s| s.latest()).unwrap_or_default();
        snap.cells
            .iter()
            .map(|&(x, y)| Vector2::new(x as f32, y as f32))
            .collect()
    }
}
