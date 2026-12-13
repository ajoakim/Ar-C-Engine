//! Embedded script layer (ADR-0087): Rhai, sandboxed, with a per-call operation budget.
//!
//! A [`Script`] is a data file compiled once and called by name (`on_tick(step)` and so on). The
//! sandbox has no file, network, clock, random or `eval`; transcendental functions (libm) are
//! removed so a script's results are the same on every platform (only `+ - * /`, `sqrt` and
//! exact rounding remain). Every call has an operation budget counted by the interpreter (no wall
//! clock) and size limits; going over any of them is a typed [`ScriptError`] naming file and line.
//!
//! The script reaches the application only through the [`Host`] trait. Calls that change the
//! host are buffered by the host and applied by [`Host::commit`] after the script call returned
//! `Ok`; on any error [`Host::rollback`] discards them, so an aborted tick leaves nothing half done.
//! The crate knows no engine or physics type; the binding lives in the host crate.

mod error;
mod script;
mod value;
mod watch;

pub use error::ScriptError;
pub use script::{Host, HostFn, Limits, Script, SharedHost};
pub use value::Value;
pub use watch::{Reload, ScriptWatcher};
