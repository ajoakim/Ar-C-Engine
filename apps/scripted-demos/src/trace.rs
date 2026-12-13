use crate::host::{Cmd, SimHost};
use engine_sdk::Vars;
use physics_core::{MaterialTable, PhysicsError, World, WorldConfig};
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const TRACE_VERSION: u32 = 1;

/// A scripted scene as data: the physical commands the script issued (with the step each was
/// applied before) and the world state hash after every step. Replaying the commands without the
/// script must give every hash again, bit for bit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SceneTrace {
    pub version: u32,
    pub materials: MaterialTable,
    pub commands: Vec<(u64, Cmd)>,
    /// `World::state_hash` after step 1, 2, ...
    pub hashes: Vec<u64>,
}

#[derive(Debug, Clone, PartialEq, Error)]
pub enum TraceError {
    #[error("trace file: {0}")]
    Ron(String),
    #[error("unsupported trace version {0}")]
    Version(u32),
    #[error("command at step {step} failed: {message}")]
    Command { step: u64, message: String },
    #[error("state differs at step {step}: recorded {recorded:#018x}, replayed {replayed:#018x}")]
    Diverged {
        step: u64,
        recorded: u64,
        replayed: u64,
    },
    #[error(transparent)]
    Physics(#[from] PhysicsError),
}

impl SceneTrace {
    pub fn to_ron(&self) -> String {
        ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default()).unwrap_or_default()
    }

    /// # Errors
    /// Text that is not a trace of this version.
    pub fn from_ron(text: &str) -> Result<Self, TraceError> {
        let t: Self = ron::from_str(text).map_err(|e| TraceError::Ron(e.to_string()))?;
        if t.version == TRACE_VERSION {
            Ok(t)
        } else {
            Err(TraceError::Version(t.version))
        }
    }

    /// Replay the commands on a fresh world and compare every step's hash.
    ///
    /// # Errors
    /// The first command that fails or the first step whose hash differs.
    pub fn verify(&self) -> Result<(), TraceError> {
        let mut world = World::new(WorldConfig::default());
        world.set_materials(self.materials.clone())?;
        let mut host = SimHost::new(world, Vars::new());
        let mut next = 0;
        for (i, recorded) in self.hashes.iter().enumerate() {
            let step = i as u64;
            while let Some((s, c)) = self.commands.get(next).filter(|c| c.0 <= step) {
                host.apply(c)
                    .map_err(|message| TraceError::Command { step: *s, message })?;
                next += 1;
            }
            host.world.step();
            let replayed = host.world.state_hash();
            if replayed != *recorded {
                return Err(TraceError::Diverged {
                    step: step + 1,
                    recorded: *recorded,
                    replayed,
                });
            }
        }
        Ok(())
    }
}
