//! Host layer (ADR-0088): binds the script layer (`script-core`) to the engine (`Vars`, the scene
//! `World`, input events), the physics world and, in `pool`, the pool game. This is the one place
//! where two extension families meet; nothing may depend on this crate (rule R7).
//!
//! Host calls that change something are buffered as [`Cmd`]s and applied when the script call
//! returned `Ok` (ADR-0087), so a failed call changes nothing. The physical ones are also recorded
//! with the step they happened at: a [`SceneTrace`] replays them without the script and must give
//! the same state hash at every step.

mod draw;
mod host;
mod live;
mod pool;
mod sim;
mod trace;

pub use draw::{default_color, draw_world, surface_color};
pub use host::{Cmd, HOST_FNS, SimHost};
pub use live::ScriptedLive;
pub use pool::{POOL_FNS, PoolCmd, PoolHost, PoolScripting, Report};
pub use sim::{ScriptedSim, SimError};
pub use trace::{SceneTrace, TRACE_VERSION, TraceError};
