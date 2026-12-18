//! Placeholder world plugin: walkers taking random integer steps on a bounded grid.
//!
//! It stands in for real people until the first sim slice lands, and is deliberately
//! integer-only so its state hash is identical on Apple silicon and x86.

use we_core::prelude::*;

/// Grid position in whole cells.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Cell {
    pub x: i32,
    pub y: i32,
}

/// Marks something that drifts.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct Drifter;

#[derive(Resource, Clone, Copy, Debug)]
pub struct DriftBounds {
    pub half_extent: i32,
}

/// Marker for the plugin's random stream.
pub struct DriftStream;

pub struct Drift {
    /// Walkers placed when the world is built.
    pub initial: u32,
    pub half_extent: i32,
}

impl Default for Drift {
    fn default() -> Self {
        Self {
            initial: 64,
            half_extent: 64,
        }
    }
}

impl Drift {
    pub const NAME: &'static str = "we.drift";
}

/// Spawn one walker. Public so other plugins (and games, inside their command systems) can place
/// walkers through the same path.
pub fn spawn_drifter(world_ids: &mut IdAllocator, commands: &mut Commands, at: Cell) {
    commands.spawn((world_ids.alloc(), Drifter, at));
}

fn step_drifters(
    mut stream: ResMut<Stream<DriftStream>>,
    bounds: Res<DriftBounds>,
    mut q: Query<(&StableId, &mut Cell), With<Drifter>>,
) {
    // Draw in StableId order so the dice land on the same walker every run, whatever order the
    // ECS stores them in.
    let mut walkers: Vec<_> = q.iter_mut().collect();
    walkers.sort_unstable_by_key(|(id, _)| **id);
    let h = bounds.half_extent;
    for (_, mut cell) in walkers {
        match stream.rng.below(5) {
            0 => cell.x = (cell.x + 1).min(h),
            1 => cell.x = (cell.x - 1).max(-h),
            2 => cell.y = (cell.y + 1).min(h),
            3 => cell.y = (cell.y - 1).max(-h),
            _ => {} // rest
        }
    }
}

impl Plugin for Drift {
    fn name(&self) -> &'static str {
        Self::NAME
    }

    fn build(&self, app: &mut SimApp) {
        let mut rng = app.stream(Self::NAME);
        let h = self.half_extent;
        let world = app.world_mut();
        for _ in 0..self.initial {
            let at = Cell {
                x: rng.range_i32(-h, h),
                y: rng.range_i32(-h, h),
            };
            let id = world.resource_mut::<IdAllocator>().alloc();
            world.spawn((id, Drifter, at));
        }
        app.insert_resource(Stream::<DriftStream>::new(rng))
            .insert_resource(DriftBounds { half_extent: h })
            .add_systems(Phase::World, step_drifters);
    }

    fn hash_state(&self, world: &mut World, h: &mut StateHasher) {
        for s in world.resource::<Stream<DriftStream>>().rng.state() {
            h.u64(s);
        }
        let mut q = world.query_filtered::<(&StableId, &Cell), With<Drifter>>();
        let mut rows: Vec<_> = q.iter(world).map(|(id, c)| (*id, *c)).collect();
        rows.sort_unstable_by_key(|(id, _)| *id);
        h.u64(rows.len() as u64);
        for (id, c) in rows {
            h.u64(id.0);
            h.i32(c.x);
            h.i32(c.y);
        }
    }
}
