//! The command log: seed + log = the same world, every time.

use serde::{Deserialize, Serialize};

use crate::command::{Command, GameCommand};

const MAGIC: &[u8; 6] = b"WELOG\0";
/// Bump when the on-disk layout changes.
pub const LOG_FORMAT: u32 = 2;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LogHeader {
    pub format: u32,
    pub engine_version: String,
    pub seed: u64,
    /// The dice the world was rolled with (see [`crate::rng::Dice`]); 0 for none.
    pub dice: u64,
    /// Plugin names in build order. A replay must load the same plugins in the same order.
    pub plugins: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(bound = "G: GameCommand")]
pub struct CommandLog<G: GameCommand> {
    pub header: LogHeader,
    /// Sorted by tick, then by submission order within a tick.
    pub commands: Vec<Command<G>>,
    /// Number of ticks the recorded run completed. A replay runs exactly this many.
    pub end_tick: u64,
}

#[derive(Debug)]
pub enum LogError {
    BadMagic,
    UnsupportedFormat(u32),
    Decode(postcard::Error),
    Encode(postcard::Error),
    Io(std::io::Error),
}

impl std::fmt::Display for LogError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LogError::BadMagic => write!(f, "not a world-engine command log"),
            LogError::UnsupportedFormat(v) => {
                write!(
                    f,
                    "log format {v} is not supported (this build reads {LOG_FORMAT})"
                )
            }
            LogError::Decode(e) => write!(f, "could not decode log: {e}"),
            LogError::Encode(e) => write!(f, "could not encode log: {e}"),
            LogError::Io(e) => write!(f, "{e}"),
        }
    }
}
impl std::error::Error for LogError {}
impl From<std::io::Error> for LogError {
    fn from(e: std::io::Error) -> Self {
        LogError::Io(e)
    }
}

impl<G: GameCommand> CommandLog<G> {
    pub fn to_bytes(&self) -> Result<Vec<u8>, LogError> {
        let mut out = MAGIC.to_vec();
        out.extend_from_slice(&LOG_FORMAT.to_le_bytes());
        let body = postcard::to_stdvec(self).map_err(LogError::Encode)?;
        out.extend_from_slice(&body);
        Ok(out)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, LogError> {
        let rest = bytes.strip_prefix(MAGIC).ok_or(LogError::BadMagic)?;
        if rest.len() < 4 {
            return Err(LogError::BadMagic);
        }
        let format = u32::from_le_bytes(rest[..4].try_into().unwrap());
        if format != LOG_FORMAT {
            return Err(LogError::UnsupportedFormat(format));
        }
        postcard::from_bytes(&rest[4..]).map_err(LogError::Decode)
    }

    pub fn save(&self, path: impl AsRef<std::path::Path>) -> Result<(), LogError> {
        std::fs::write(path, self.to_bytes()?)?;
        Ok(())
    }

    pub fn load(path: impl AsRef<std::path::Path>) -> Result<Self, LogError> {
        Self::from_bytes(&std::fs::read(path)?)
    }

    /// Commands stamped for one tick, in order. Assumes the log is sorted (it always is when
    /// written by `Sim`).
    pub fn at(&self, tick: u64) -> impl Iterator<Item = &Command<G>> {
        let start = self.commands.partition_point(|c| c.tick.0 < tick);
        self.commands[start..]
            .iter()
            .take_while(move |c| c.tick.0 == tick)
    }
}
