//! The fixed tick loop, plugins and phases.

use bevy_ecs::prelude::*;
use bevy_ecs::schedule::{LogLevel, ScheduleBuildSettings, ScheduleLabel};
use std::marker::PhantomData;

use crate::command::{Body, Command, EngineCmd, GameCommand, Inbox, Source};
use crate::hash::StateHasher;
use crate::log::{CommandLog, LOG_FORMAT, LogHeader};
use crate::rng::{Dice, Rng, WorldSeed};
use crate::time::Tick;

/// The fixed, named phases of every tick, in this order. Nobody reorders them; a game's systems
/// go in `Game`, or before or after a named label inside a phase.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Phase {
    Input,
    World,
    Life,
    Minds,
    Society,
    Belief,
    Game,
    Chronicle,
    Snapshot,
}

impl Phase {
    pub const ALL: [Phase; 9] = [
        Phase::Input,
        Phase::World,
        Phase::Life,
        Phase::Minds,
        Phase::Society,
        Phase::Belief,
        Phase::Game,
        Phase::Chronicle,
        Phase::Snapshot,
    ];
}

/// The schedule that runs once per tick.
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct TickSchedule;

/// A seeded random stream owned by one plugin, keyed by a marker type so two plugins never share
/// (and never contend for) the same resource.
#[derive(Resource, Debug, Clone)]
pub struct Stream<P: Send + Sync + 'static> {
    pub rng: Rng,
    _owner: PhantomData<fn() -> P>,
}

impl<P: Send + Sync + 'static> Stream<P> {
    pub fn new(rng: Rng) -> Self {
        Self {
            rng,
            _owner: PhantomData,
        }
    }
}

/// A stable id for anything that must be found again across saves, replays and hashing. Bevy's
/// `Entity` is not stable across loads; this is.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StableId(pub u64);

#[derive(Resource, Debug, Default)]
pub struct IdAllocator {
    next: u64,
}

impl IdAllocator {
    pub fn alloc(&mut self) -> StableId {
        let id = StableId(self.next);
        self.next += 1;
        id
    }
    pub fn peek(&self) -> u64 {
        self.next
    }
}

/// A piece of the world, or of whatever is built on top of it. Every plugin uses the same trait.
pub trait Plugin: Send + Sync + 'static {
    /// Unique, stable name. Used to derive the plugin's random stream and to label its hash, so
    /// renaming a plugin changes every replay.
    fn name(&self) -> &'static str;

    /// Register resources, components and systems.
    fn build(&self, app: &mut SimApp);

    /// Feed every piece of this plugin's state into `h`, in a stable order (sort by `StableId`,
    /// never by `Entity` or query order). Include the plugin's random stream.
    fn hash_state(&self, _world: &mut World, _h: &mut StateHasher) {}
}

/// What a plugin sees while it builds.
pub struct SimApp {
    world: World,
    schedule: Schedule,
    plugins: Vec<Box<dyn Plugin>>,
}

impl SimApp {
    pub fn world_mut(&mut self) -> &mut World {
        &mut self.world
    }

    pub fn seed(&self) -> WorldSeed {
        *self.world.resource::<WorldSeed>()
    }

    /// The dice this world was built with (see [`Dice`]).
    pub fn dice(&self) -> Dice {
        *self.world.resource::<Dice>()
    }

    /// The random stream for plugin `name`, for chance that plays out over time (weather,
    /// plants, animals): derived from the world seed and the dice.
    pub fn stream(&self, name: &str) -> Rng {
        self.dice().mix(self.seed()).stream(name)
    }

    /// The random stream for plugin `name` that the dice never move: for what is set once when
    /// the world is made (the land). Same world seed, same land, whatever the dice.
    pub fn fixed_stream(&self, name: &str) -> Rng {
        self.seed().stream(name)
    }

    pub fn insert_resource<R: Resource>(&mut self, r: R) -> &mut Self {
        self.world.insert_resource(r);
        self
    }

    pub fn add_systems<M>(
        &mut self,
        phase: Phase,
        systems: impl IntoScheduleConfigs<bevy_ecs::system::ScheduleSystem, M>,
    ) -> &mut Self {
        self.schedule.add_systems(systems.in_set(phase));
        self
    }

    /// Direct access for ordering against labels inside a phase.
    pub fn schedule_mut(&mut self) -> &mut Schedule {
        &mut self.schedule
    }
}

/// Builds a [`Sim`] from a seed and a list of plugins.
pub struct SimBuilder {
    app: SimApp,
}

impl SimBuilder {
    pub fn new(seed: u64) -> Self {
        let mut world = World::new();
        world.insert_resource(WorldSeed(seed));
        world.insert_resource(Dice::default());
        world.insert_resource(Tick(0));
        world.insert_resource(IdAllocator::default());

        let mut schedule = Schedule::new(TickSchedule);
        schedule.configure_sets(
            (
                Phase::Input,
                Phase::World,
                Phase::Life,
                Phase::Minds,
                Phase::Society,
                Phase::Belief,
                Phase::Game,
                Phase::Chronicle,
                Phase::Snapshot,
            )
                .chain(),
        );
        // Determinism guard: two systems that touch the same data with no order between them
        // would run in whichever order the threads pick. Refuse to build instead.
        schedule.set_build_settings(ScheduleBuildSettings {
            ambiguity_detection: LogLevel::Error,
            ..Default::default()
        });

        Self {
            app: SimApp {
                world,
                schedule,
                plugins: Vec::new(),
            },
        }
    }

    /// Roll other dice on the same land: the weather, plants and animals take another course,
    /// the land stays as the world seed made it. Call before adding plugins.
    pub fn dice(mut self, dice: u64) -> Self {
        assert!(
            self.app.plugins.is_empty(),
            "set the dice before adding plugins"
        );
        self.app.world.insert_resource(Dice(dice));
        self
    }

    pub fn add_plugin(mut self, plugin: impl Plugin) -> Self {
        let name = plugin.name();
        assert!(
            !self.app.plugins.iter().any(|p| p.name() == name),
            "plugin {name:?} added twice"
        );
        plugin.build(&mut self.app);
        self.app.plugins.push(Box::new(plugin));
        self
    }

    pub fn build<G: GameCommand>(self) -> Sim<G> {
        let SimApp {
            mut world,
            mut schedule,
            plugins,
        } = self.app;
        world.insert_resource(Inbox::<G>::default());
        schedule
            .initialize(&mut world)
            .unwrap_or_else(|e| panic!("tick schedule does not build: {e}"));
        let header = LogHeader {
            format: LOG_FORMAT,
            engine_version: env!("CARGO_PKG_VERSION").to_string(),
            seed: world.resource::<WorldSeed>().0,
            dice: world.resource::<Dice>().0,
            plugins: plugins.iter().map(|p| p.name().to_string()).collect(),
        };
        Sim {
            world,
            schedule,
            plugins,
            pending: Vec::new(),
            log: CommandLog {
                header,
                commands: Vec::new(),
                end_tick: 0,
            },
            paused: false,
            speed: 1,
        }
    }
}

/// A running world: a bevy `World`, the tick schedule, and the command log.
///
/// The sim never reads the wall clock and never calls into Godot; a driver decides when to call
/// [`Sim::step`].
pub struct Sim<G: GameCommand> {
    world: World,
    schedule: Schedule,
    plugins: Vec<Box<dyn Plugin>>,
    pending: Vec<(Source, Body<G>)>,
    log: CommandLog<G>,
    paused: bool,
    speed: u32,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ReplayError {
    PluginsDiffer { log: Vec<String>, sim: Vec<String> },
    SeedDiffers { log: u64, sim: u64 },
    DiceDiffer { log: u64, sim: u64 },
    NotAtStart,
    Unsorted { index: usize },
}

impl std::fmt::Display for ReplayError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for ReplayError {}

impl<G: GameCommand> Sim<G> {
    /// Ticks completed so far. Commands submitted now are applied on tick `tick()`.
    pub fn tick(&self) -> Tick {
        *self.world.resource::<Tick>()
    }

    pub fn seed(&self) -> u64 {
        self.world.resource::<WorldSeed>().0
    }

    /// The dice the world was built with; 0 when none were rolled (see [`Dice`]).
    pub fn dice(&self) -> u64 {
        self.world.resource::<Dice>().0
    }

    /// Queue a command for the start of the next tick. The engine stamps the tick.
    pub fn submit(&mut self, from: Source, body: Body<G>) {
        self.pending.push((from, body));
    }

    pub fn submit_game(&mut self, from: Source, cmd: G) {
        self.submit(from, Body::Game(cmd));
    }

    /// Run exactly one tick.
    pub fn step(&mut self) {
        let tick = self.tick();
        let mut inbox = Vec::new();
        for (from, body) in self.pending.drain(..) {
            self.log.commands.push(Command {
                tick,
                from,
                body: body.clone(),
            });
            match body {
                Body::Game(g) => inbox.push((from, g)),
                Body::Engine(e) => match e {
                    EngineCmd::SetSpeed(s) => self.speed = s,
                    EngineCmd::Pause => self.paused = true,
                    EngineCmd::Resume => self.paused = false,
                },
            }
        }
        self.world.resource_mut::<Inbox<G>>().commands = inbox;
        self.schedule.run(&mut self.world);
        self.world.resource_mut::<Inbox<G>>().commands.clear();
        *self.world.resource_mut::<Tick>() = tick.next();
        self.log.end_tick = tick.next().0;
    }

    pub fn run(&mut self, ticks: u64) {
        for _ in 0..ticks {
            self.step();
        }
    }

    /// Driver hints from logged engine commands. Not world state.
    pub fn paused(&self) -> bool {
        self.paused
    }
    pub fn speed(&self) -> u32 {
        self.speed
    }

    pub fn world(&self) -> &World {
        &self.world
    }

    /// Mutable world access is for reading through queries only; writing to the world outside a
    /// command breaks replays.
    pub fn world_mut(&mut self) -> &mut World {
        &mut self.world
    }

    pub fn log(&self) -> &CommandLog<G> {
        &self.log
    }

    pub fn plugin_names(&self) -> Vec<String> {
        self.plugins.iter().map(|p| p.name().to_string()).collect()
    }

    /// One hash per plugin, so a desync names the plugin that drifted.
    pub fn plugin_hashes(&mut self) -> Vec<(&'static str, u64)> {
        let mut out = Vec::with_capacity(self.plugins.len());
        for p in &self.plugins {
            let mut h = StateHasher::new();
            h.str(p.name());
            p.hash_state(&mut self.world, &mut h);
            out.push((p.name(), h.finish()));
        }
        out
    }

    /// Hash of the whole world: seed, tick, id counter and every plugin's state.
    pub fn state_hash(&mut self) -> u64 {
        let mut h = StateHasher::new();
        h.u64(self.seed());
        // Only when rolled, so a world without dice hashes as it did before dice existed.
        if self.dice() != 0 {
            h.u64(self.dice());
        }
        h.u64(self.tick().0);
        h.u64(self.world.resource::<IdAllocator>().peek());
        for (_, ph) in self.plugin_hashes() {
            h.u64(ph);
        }
        h.finish()
    }

    /// Replay a log on this freshly built sim: same seed, same plugins, back at tick 0.
    pub fn replay(&mut self, log: &CommandLog<G>) -> Result<(), ReplayError> {
        if self.tick().0 != 0 || !self.log.commands.is_empty() {
            return Err(ReplayError::NotAtStart);
        }
        if log.header.seed != self.seed() {
            return Err(ReplayError::SeedDiffers {
                log: log.header.seed,
                sim: self.seed(),
            });
        }
        if log.header.dice != self.dice() {
            return Err(ReplayError::DiceDiffer {
                log: log.header.dice,
                sim: self.dice(),
            });
        }
        if log.header.plugins != self.plugin_names() {
            return Err(ReplayError::PluginsDiffer {
                log: log.header.plugins.clone(),
                sim: self.plugin_names(),
            });
        }
        if let Some(i) = log.commands.windows(2).position(|w| w[0].tick > w[1].tick) {
            return Err(ReplayError::Unsorted { index: i + 1 });
        }
        for t in 0..log.end_tick {
            for c in log.at(t) {
                self.submit(c.from, c.body.clone());
            }
            self.step();
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::NoGame;

    #[derive(Resource, Default)]
    struct Counter(u64);

    struct Racy;
    impl Plugin for Racy {
        fn name(&self) -> &'static str {
            "test.racy"
        }
        fn build(&self, app: &mut SimApp) {
            app.insert_resource(Counter::default())
                .add_systems(Phase::World, |mut c: ResMut<Counter>| c.0 += 1)
                .add_systems(Phase::World, |mut c: ResMut<Counter>| c.0 *= 2);
        }
    }

    #[test]
    #[should_panic(expected = "tick schedule does not build")]
    fn unordered_writers_are_refused() {
        let _ = SimBuilder::new(0).add_plugin(Racy).build::<NoGame>();
    }

    struct Ordered;
    impl Plugin for Ordered {
        fn name(&self) -> &'static str {
            "test.ordered"
        }
        fn build(&self, app: &mut SimApp) {
            app.insert_resource(Counter::default())
                .add_systems(Phase::Game, |mut c: ResMut<Counter>| c.0 *= 2)
                .add_systems(Phase::World, |mut c: ResMut<Counter>| c.0 += 1);
        }
        fn hash_state(&self, world: &mut World, h: &mut StateHasher) {
            h.u64(world.resource::<Counter>().0);
        }
    }

    #[test]
    fn phases_run_in_fixed_order() {
        let mut sim = SimBuilder::new(0).add_plugin(Ordered).build::<NoGame>();
        sim.run(3);
        // ((0+1)*2+1)*2+1)*2 = 14: World always before Game.
        assert_eq!(sim.world().resource::<Counter>().0, 14);
        assert_eq!(sim.tick(), Tick(3));
    }

    #[test]
    #[should_panic(expected = "added twice")]
    fn duplicate_plugin_names_are_refused() {
        let _ = SimBuilder::new(0).add_plugin(Ordered).add_plugin(Ordered);
    }
}
