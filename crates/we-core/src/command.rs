//! Commands: the only way anything outside the sim changes the world.
//!
//! The engine owns the envelope, the queue, the tick stamp and the log. A game only defines its
//! own command type `G` and the systems that read it. Camera moves, hovering and reading never
//! become commands; only things that change the world do.

use bevy_ecs::prelude::Resource;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::fmt::Debug;

use crate::time::Tick;

/// Anything a game wants to send into the world. Must serialize, so it can be logged and replayed.
pub trait GameCommand:
    Clone + Debug + PartialEq + Serialize + DeserializeOwned + Send + Sync + 'static
{
}
impl<T> GameCommand for T where
    T: Clone + Debug + PartialEq + Serialize + DeserializeOwned + Send + Sync + 'static
{
}

/// The engine's own "no game" command type, for zero-player runs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum NoGame {}

/// Who sent a command.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Source {
    Player(u32),
    /// An async model reply (the Dreamer), keyed by its request, so replays reuse the logged text.
    Dreamer(u64),
    Engine,
}

/// Commands about running the sim, not about the world. They are logged so a replay can show the
/// same pacing, but they never change world state or its hash.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum EngineCmd {
    SetSpeed(u32),
    Pause,
    Resume,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(bound = "G: GameCommand")]
pub enum Body<G: GameCommand> {
    Engine(EngineCmd),
    Game(G),
}

/// The envelope every input travels in.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(bound = "G: GameCommand")]
pub struct Command<G: GameCommand> {
    /// Stamped by the engine, not the sender: the tick this command is applied at the start of.
    pub tick: Tick,
    pub from: Source,
    pub body: Body<G>,
}

/// The game commands to apply this tick, in the order they were submitted. Systems in the
/// `Phase::Input` set read it; it is emptied after every tick.
#[derive(Resource, Debug)]
pub struct Inbox<G: GameCommand> {
    pub commands: Vec<(Source, G)>,
}

impl<G: GameCommand> Default for Inbox<G> {
    fn default() -> Self {
        Self {
            commands: Vec::new(),
        }
    }
}

impl<G: GameCommand> Inbox<G> {
    pub fn iter(&self) -> impl Iterator<Item = &(Source, G)> {
        self.commands.iter()
    }
}
