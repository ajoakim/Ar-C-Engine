use crate::{HostFn, Limits, Script, ScriptError, SharedHost};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// What `ScriptWatcher::poll` did.
#[derive(Debug, Clone, PartialEq)]
pub enum Reload {
    /// Nothing changed (or it is not time to look yet).
    Unchanged,
    /// The file changed and compiled: the script was replaced, its state carried over.
    Reloaded,
    /// The file changed but does not compile (or cannot be read): the old script keeps running.
    Failed(ScriptError),
}

/// A script file, loaded and polled for edits every `every` calls to `poll` (frames, not
/// seconds: no wall clock is read, only the file's modified time and size).
pub struct ScriptWatcher {
    path: PathBuf,
    name: String,
    stamp: Option<(SystemTime, u64)>,
    text: String,
    every: u32,
    calls: u32,
    limits: Limits,
    host_fns: Vec<HostFn>,
    host: SharedHost,
    script: Script,
    last_error: Option<ScriptError>,
}

fn read(path: &Path) -> Result<(String, Option<(SystemTime, u64)>), ScriptError> {
    let io = |e: std::io::Error| ScriptError::Io {
        path: path.display().to_string(),
        message: e.to_string(),
    };
    let text = std::fs::read_to_string(path).map_err(io)?;
    let meta = std::fs::metadata(path).map_err(io)?;
    Ok((text, meta.modified().ok().map(|m| (m, meta.len()))))
}

impl ScriptWatcher {
    /// Load `path`.
    ///
    /// # Errors
    /// The file cannot be read or does not compile.
    pub fn open(
        path: &Path,
        every: u32,
        limits: Limits,
        host_fns: &[HostFn],
        host: SharedHost,
    ) -> Result<Self, ScriptError> {
        let (text, stamp) = read(path)?;
        let name = path.file_name().map_or_else(
            || path.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        );
        let script = Script::compile(&name, &text, limits, host_fns, host.clone())?;
        Ok(Self {
            path: path.to_owned(),
            name,
            stamp,
            text,
            every: every.max(1),
            calls: 0,
            limits,
            host_fns: host_fns.to_vec(),
            host,
            script,
            last_error: None,
        })
    }

    pub fn script(&mut self) -> &mut Script {
        &mut self.script
    }

    /// The error of the last failed reload, until a reload succeeds.
    pub fn last_error(&self) -> Option<&ScriptError> {
        self.last_error.as_ref()
    }

    /// Call once per frame (or tick): every `every`th call looks at the file, and a changed one is
    /// recompiled. A rewrite with identical text is not a change.
    pub fn poll(&mut self) -> Reload {
        self.calls += 1;
        if !self.calls.is_multiple_of(self.every) {
            return Reload::Unchanged;
        }
        self.check()
    }

    /// Look at the file now.
    pub fn check(&mut self) -> Reload {
        let (text, stamp) = match read(&self.path) {
            Ok(x) => x,
            Err(e) => return self.fail(e),
        };
        if stamp == self.stamp && text == self.text {
            return Reload::Unchanged;
        }
        self.stamp = stamp;
        if text == self.text {
            return Reload::Unchanged;
        }
        match Script::compile(
            &self.name,
            &text,
            self.limits,
            &self.host_fns,
            self.host.clone(),
        ) {
            Ok(mut s) => {
                s.set_state(&self.script.state());
                self.script = s;
                self.text = text;
                self.last_error = None;
                Reload::Reloaded
            }
            Err(e) => {
                // Remember the bad text so the same broken file is reported once, not every poll.
                self.text = text;
                self.fail(e)
            }
        }
    }

    fn fail(&mut self, e: ScriptError) -> Reload {
        self.last_error = Some(e.clone());
        Reload::Failed(e)
    }
}
