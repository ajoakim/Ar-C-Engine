//! Replay traces (GAT-01; ADR-0079): the inputs of a pool scene (table, seed, layout, shots), the
//! rack order the seed produced, and the world state hash after every step.
//!
//! Replaying the inputs must reproduce every hash bit for bit; a changed parameter is reported at
//! the first step whose hash differs, so a golden trace file is a regression gate on the whole
//! deterministic step (the hash covers position, velocity, spin, orientation and sleep flag of
//! every body, static ones included).

use crate::pool::{PoolError, PoolGame, SceneDesc};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Format version of the file.
pub const REPLAY_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Replay {
    pub version: u32,
    /// Everything that was fed to the simulation.
    pub scene: SceneDesc,
    /// Ball numbers in the order their bodies were inserted (the order matters to the solver).
    pub order: Vec<u8>,
    /// `World::state_hash` after step 1, 2, ... until the last shot came to rest.
    pub hashes: Vec<u64>,
    /// `(ball number, pocket, step)` of every ball that went in.
    pub pocketed: Vec<(u8, usize, u64)>,
}

#[derive(Debug, Clone, PartialEq, Error)]
pub enum ReplayError {
    #[error(transparent)]
    Pool(#[from] PoolError),
    #[error("replay file: {0}")]
    Ron(String),
    #[error("unsupported replay version {0}")]
    Version(u32),
    #[error("rack order differs: recorded {recorded:?}, replayed {replayed:?}")]
    Order {
        recorded: Vec<u8>,
        replayed: Vec<u8>,
    },
    #[error("state differs at step {step}: recorded {recorded:#018x}, replayed {replayed:#018x}")]
    Diverged {
        step: u64,
        recorded: u64,
        replayed: u64,
    },
    #[error("the replay took {replayed} steps, the trace has {recorded}")]
    Length { recorded: usize, replayed: usize },
    #[error("pocketed balls differ: recorded {recorded:?}, replayed {replayed:?}")]
    Pocketed {
        recorded: Vec<(u8, usize, u64)>,
        replayed: Vec<(u8, usize, u64)>,
    },
}

fn pocketed_of(g: &PoolGame) -> Vec<(u8, usize, u64)> {
    g.balls
        .iter()
        .zip(&g.pocketed)
        .filter_map(|(b, p)| p.map(|p| (b.0, p.pocket, p.step)))
        .collect()
}

/// Play `scene` and record the trace.
pub fn record(scene: &SceneDesc) -> Result<Replay, PoolError> {
    let mut game = PoolGame::new(scene)?;
    let order = game.balls.iter().map(|b| b.0).collect();
    let mut hashes = Vec::new();
    game.play(&scene.shots, |g| hashes.push(g.world.state_hash()))?;
    Ok(Replay {
        version: REPLAY_VERSION,
        scene: scene.clone(),
        order,
        hashes,
        pocketed: pocketed_of(&game),
    })
}

impl Replay {
    pub fn to_ron(&self) -> String {
        let cfg = ron::ser::PrettyConfig::new().depth_limit(3);
        ron::ser::to_string_pretty(self, cfg).unwrap_or_default()
    }

    pub fn from_ron(text: &str) -> Result<Self, ReplayError> {
        let r: Self = ron::from_str(text).map_err(|e| ReplayError::Ron(e.to_string()))?;
        if r.version != REPLAY_VERSION {
            return Err(ReplayError::Version(r.version));
        }
        Ok(r)
    }

    /// Replay the inputs and compare with the trace.
    pub fn verify(&self) -> Result<(), ReplayError> {
        let mut game = PoolGame::new(&self.scene)?;
        let order: Vec<u8> = game.balls.iter().map(|b| b.0).collect();
        if order != self.order {
            return Err(ReplayError::Order {
                recorded: self.order.clone(),
                replayed: order,
            });
        }
        let mut step = 0usize;
        let mut bad = None;
        game.play(&self.scene.shots, |g| {
            let h = g.world.state_hash();
            if bad.is_none() && self.hashes.get(step) != Some(&h) {
                bad = Some((
                    step as u64 + 1,
                    self.hashes.get(step).copied().unwrap_or(0),
                    h,
                ));
            }
            step += 1;
        })?;
        if let Some((step, recorded, replayed)) = bad {
            return Err(ReplayError::Diverged {
                step,
                recorded,
                replayed,
            });
        }
        if step != self.hashes.len() {
            return Err(ReplayError::Length {
                recorded: self.hashes.len(),
                replayed: step,
            });
        }
        let pocketed = pocketed_of(&game);
        if pocketed != self.pocketed {
            return Err(ReplayError::Pocketed {
                recorded: self.pocketed.clone(),
                replayed: pocketed,
            });
        }
        Ok(())
    }
}
