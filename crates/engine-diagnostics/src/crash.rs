//! Panic hook that writes a crash report file, plus the recent-log ring it reads.
//!
//! The hook chains the previous hook first (the default stderr message is kept), then writes
//! the report. Everything it touches is read with `try_lock` and every file error is ignored, so
//! a crash report cannot hang, recurse or turn into a second failure.

use std::backtrace::{Backtrace, BacktraceStatus};
use std::cell::Cell;
use std::collections::VecDeque;
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

use tracing::field::{Field, Visit};
use tracing::{Event, Subscriber};
use tracing_subscriber::Layer;
use tracing_subscriber::layer::Context;

const LOG_LINES: usize = 64;
const LINE_MAX: usize = 512;
/// Reports written per process: job workers catch panics, so a loop of failing jobs would
/// otherwise write one file each.
const MAX_REPORTS: u64 = 16;
/// Longest panic message kept in a report.
const MESSAGE_MAX: usize = 8192;

static LOG: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());
static ADAPTER: Mutex<String> = Mutex::new(String::new());
static FRAME: AtomicU64 = AtomicU64::new(0);
static FRAME_DT_BITS: AtomicU64 = AtomicU64::new(0);
static REPORTS: AtomicU64 = AtomicU64::new(0);
static CONFIG: OnceLock<CrashConfig> = OnceLock::new();
static LAST: Mutex<Option<PathBuf>> = Mutex::new(None);

thread_local! {
    static IN_HOOK: Cell<bool> = const { Cell::new(false) };
}

/// Where and as whom crash reports are written.
#[derive(Clone, Debug)]
pub struct CrashConfig {
    /// Application name shown in the report.
    pub app: String,
    /// Application version shown in the report.
    pub version: String,
    /// Directory the report files go to (created on demand).
    pub dir: PathBuf,
}

/// Record the frame being run and its raw delta time (seconds). Two relaxed stores.
pub fn set_frame(index: u64, dt: f64) {
    FRAME.store(index, Ordering::Relaxed);
    FRAME_DT_BITS.store(dt.to_bits(), Ordering::Relaxed);
}

/// Record the GPU adapter summary for the report.
pub fn set_adapter(summary: &str) {
    if let Ok(mut a) = ADAPTER.lock() {
        summary.clone_into(&mut a);
    }
}

/// Path of the most recent report written by this process.
#[must_use]
pub fn last_report_path() -> Option<PathBuf> {
    LAST.lock().ok().and_then(|g| g.clone())
}

/// The recent log lines, oldest first.
#[must_use]
pub fn recent_log() -> Vec<String> {
    LOG.lock()
        .map(|g| g.iter().cloned().collect())
        .unwrap_or_default()
}

/// Keeps the last 64 formatted events for the crash report.
#[derive(Clone, Copy, Debug, Default)]
pub struct RecentLogLayer;

struct Line(String);

impl Visit for Line {
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        let _ = if field.name() == "message" {
            write!(self.0, "{value:?}")
        } else {
            write!(self.0, " {}={value:?}", field.name())
        };
    }
}

impl<S: Subscriber> Layer<S> for RecentLogLayer {
    fn on_event(&self, event: &Event<'_>, _ctx: Context<'_, S>) {
        let meta = event.metadata();
        let mut line = Line(format!("{} {}: ", meta.level(), meta.target()));
        event.record(&mut line);
        let mut s = line.0;
        if s.len() > LINE_MAX {
            let mut end = LINE_MAX;
            while !s.is_char_boundary(end) {
                end -= 1;
            }
            s.truncate(end);
        }
        if let Ok(mut ring) = LOG.lock() {
            if ring.len() == LOG_LINES {
                ring.pop_front();
            }
            ring.push_back(s);
        }
    }
}

/// Everything the report needs, so it can be rendered (and tested) without a panic.
fn truncate(s: &str, max: usize) -> &str {
    let mut end = max.min(s.len());
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

fn render_report(
    cfg: &CrashConfig,
    thread: &str,
    message: &str,
    location: &str,
    backtrace: &str,
) -> String {
    let mut r = String::new();
    let _ = writeln!(r, "engine crash report");
    let _ = writeln!(r, "app: {} {}", cfg.app, cfg.version);
    let _ = writeln!(r, "engine-diagnostics: {}", env!("CARGO_PKG_VERSION"));
    let _ = writeln!(r, "thread: {thread}");
    let _ = writeln!(r, "message: {}", truncate(message, MESSAGE_MAX));
    let _ = writeln!(r, "location: {location}");
    let dt = f64::from_bits(FRAME_DT_BITS.load(Ordering::Relaxed));
    let _ = writeln!(
        r,
        "frame: {} (last dt {:.3} ms)",
        FRAME.load(Ordering::Relaxed),
        dt * 1000.0
    );
    let adapter = ADAPTER.try_lock().map_or_else(
        |_| "unavailable (locked)".to_owned(),
        |a| {
            if a.is_empty() {
                "unknown".to_owned()
            } else {
                a.clone()
            }
        },
    );
    let _ = writeln!(r, "adapter: {adapter}");
    match crate::memory::try_all() {
        Some(m) if !m.is_empty() => {
            let _ = writeln!(r, "cpu memory:");
            for (name, bytes) in m {
                let _ = writeln!(r, "  {name}: {bytes} bytes");
            }
        }
        Some(_) => {
            let _ = writeln!(r, "cpu memory: no counters");
        }
        None => {
            let _ = writeln!(r, "cpu memory: unavailable (locked)");
        }
    }
    let _ = writeln!(r, "backtrace:\n{backtrace}");
    match LOG.try_lock() {
        Ok(ring) => {
            let _ = writeln!(r, "recent log ({} lines):", ring.len());
            for l in ring.iter() {
                let _ = writeln!(r, "  {l}");
            }
        }
        Err(_) => {
            let _ = writeln!(r, "recent log: unavailable (locked)");
        }
    }
    r
}

fn write_report(info: &std::panic::PanicHookInfo<'_>, cfg: &CrashConfig) {
    let thread = std::thread::current();
    let message = info
        .payload_as_str()
        .unwrap_or("(non-string panic payload)");
    let location = info.location().map_or_else(
        || "unknown".to_owned(),
        |l| format!("{}:{}:{}", l.file(), l.line(), l.column()),
    );
    let n = REPORTS.fetch_add(1, Ordering::Relaxed);
    if n >= MAX_REPORTS {
        return;
    }
    let bt = Backtrace::capture();
    let bt = if bt.status() == BacktraceStatus::Captured {
        bt.to_string()
    } else {
        "disabled (set RUST_BACKTRACE=1 to include one)".to_owned()
    };
    let text = render_report(
        cfg,
        thread.name().unwrap_or("<unnamed>"),
        message,
        &location,
        &bt,
    );
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let path = cfg
        .dir
        .join(format!("crash-{secs}-{}-{n}.txt", std::process::id()));
    if std::fs::create_dir_all(&cfg.dir).is_ok() && std::fs::write(&path, text).is_ok() {
        let _ = writeln!(
            std::io::stderr(),
            "crash report written to {}",
            path.display()
        );
        if let Ok(mut last) = LAST.lock() {
            *last = Some(path);
        }
    }
}

/// Install the crash-report panic hook. Idempotent: returns `true` the first time and `false`
/// when a hook was already installed by an earlier call (the first configuration stays).
pub fn install_crash_hook(config: CrashConfig) -> bool {
    if CONFIG.set(config).is_err() {
        return false;
    }
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        prev(info);
        if IN_HOOK.with(|f| f.replace(true)) {
            return;
        }
        if let Some(cfg) = CONFIG.get() {
            write_report(info, cfg);
        }
        IN_HOOK.with(|f| f.set(false));
    }));
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> CrashConfig {
        CrashConfig {
            app: "t".into(),
            version: "1".into(),
            dir: PathBuf::new(),
        }
    }

    #[test]
    fn report_renders_while_log_and_adapter_are_locked() {
        let _log = LOG.lock().unwrap();
        let _ad = ADAPTER.lock().unwrap();
        let r = render_report(&cfg(), "main", "boom", "a.rs:1:2", "none");
        assert!(r.contains("message: boom") && r.contains("location: a.rs:1:2"));
        assert!(r.contains("recent log: unavailable (locked)"));
        assert!(r.contains("adapter: unavailable (locked)"));
    }

    #[test]
    fn huge_panic_message_is_truncated_on_a_char_boundary() {
        let msg = "é".repeat(MESSAGE_MAX);
        let r = render_report(&cfg(), "main", &msg, "a.rs:1:2", "none");
        assert!(r.len() < MESSAGE_MAX + 2048);
        assert!(r.contains("message: éé"));
    }

    #[test]
    fn long_log_lines_are_truncated_on_a_char_boundary() {
        use tracing_subscriber::layer::SubscriberExt;
        let sub = tracing_subscriber::registry().with(RecentLogLayer);
        let long = "é".repeat(2000);
        tracing::subscriber::with_default(sub, || tracing::warn!("{long}"));
        let lines = recent_log();
        let last = lines.last().expect("a line");
        assert!(last.len() <= LINE_MAX && last.starts_with("WARN"));
    }
}
