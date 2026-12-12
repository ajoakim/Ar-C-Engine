//! Shader hot reload (ADR-0057, ADR-0065): naga validation and an opt-in file watcher.
//!
//! Off unless `ARC_SHADER_RELOAD` is set; nothing here touches the filesystem otherwise.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::SystemTime;

use crate::compute::KernelCache;

/// Environment variable that turns the watcher on: `1` watches the engine's own shader
/// directory (relative to the working directory), any other value is a directory or a list of
/// directories separated like `PATH` (`;` on Windows, `:` elsewhere).
pub(crate) const ENV: &str = "ARC_SHADER_RELOAD";
const DEFAULT_DIR: &str = "crates/engine-render-wgpu/src/shaders";
/// Submitted frames between two directory scans.
const POLL_EVERY: u32 = 30;

/// Parses and validates WGSL with naga, without a device. The error is naga's rendered text with
/// the line and column of the problem.
///
/// # Errors
/// The rendered naga message when the source does not parse or validate.
pub(crate) fn validate_wgsl(src: &str) -> Result<(), String> {
    let module = naga::front::wgsl::parse_str(src).map_err(|e| e.emit_to_string(src))?;
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    )
    .validate(&module)
    .map(|_| ())
    .map_err(|e| e.emit_to_string(src))
}

/// An edited shader file: its text before and after the edit.
#[derive(Debug, PartialEq)]
pub(crate) struct Changed {
    pub(crate) file: String,
    pub(crate) old: String,
    pub(crate) new: String,
}

/// Polls `*.wgsl` files of one directory by modified time and length.
pub(crate) struct ShaderWatcher {
    dirs: Vec<PathBuf>,
    files: BTreeMap<PathBuf, ((SystemTime, u64), String)>,
    every: u32,
    frames: u32,
}

impl ShaderWatcher {
    /// The watcher selected by [`ENV`], or `None` when it is unset or empty.
    pub(crate) fn from_env() -> Option<Self> {
        let v = std::env::var(ENV).ok().filter(|v| !v.is_empty())?;
        let dirs = if v == "1" {
            vec![PathBuf::from(DEFAULT_DIR)]
        } else {
            std::env::split_paths(&v).collect()
        };
        Some(Self::with_dirs(dirs, POLL_EVERY))
    }

    /// Watches `dir`, taking the current files as the baseline.
    #[cfg(test)]
    pub(crate) fn new(dir: &std::path::Path, every: u32) -> Self {
        Self::with_dirs(vec![dir.to_path_buf()], every)
    }

    /// Watches several directories (a file name is the key, so names must be unique across them).
    pub(crate) fn with_dirs(dirs: Vec<PathBuf>, every: u32) -> Self {
        let mut w = Self {
            dirs,
            files: BTreeMap::new(),
            every: every.max(1),
            frames: 0,
        };
        w.scan_into_baseline();
        w
    }

    fn entries(&self) -> Vec<(PathBuf, (SystemTime, u64))> {
        self.dirs
            .iter()
            .filter_map(|d| std::fs::read_dir(d).ok())
            .flat_map(|rd| rd.filter_map(Result::ok))
            .filter(|e| e.path().extension().is_some_and(|x| x == "wgsl"))
            .filter_map(|e| {
                let m = e.metadata().ok()?;
                Some((e.path(), (m.modified().ok()?, m.len())))
            })
            .collect()
    }

    fn scan_into_baseline(&mut self) {
        for (p, stamp) in self.entries() {
            if let Ok(text) = std::fs::read_to_string(&p) {
                self.files.insert(p, (stamp, text));
            }
        }
    }

    fn scan(&mut self) -> Vec<Changed> {
        let mut out = Vec::new();
        for (p, stamp) in self.entries() {
            let known = self.files.get(&p).map(|f| f.0);
            if known == Some(stamp) {
                continue;
            }
            let Ok(new) = std::fs::read_to_string(&p) else {
                continue;
            };
            let old = self.files.insert(p.clone(), (stamp, new.clone()));
            // A new file has no previous text to match a kernel against; an identical rewrite is no change.
            if let Some((_, old)) = old.filter(|(_, o)| *o != new) {
                let file = p
                    .file_name()
                    .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                out.push(Changed { file, old, new });
            }
        }
        out
    }

    /// Counts one submitted frame; scans the directory every `every` frames.
    pub(crate) fn poll(&mut self) -> Vec<Changed> {
        self.frames += 1;
        if self.frames < self.every {
            return Vec::new();
        }
        self.frames = 0;
        self.scan()
    }
}

/// Watcher plus the outcome of reloads: the last good text per file and the latest error per file.
pub(crate) struct ShaderReload {
    watcher: ShaderWatcher,
    applied: BTreeMap<String, String>,
    errors: BTreeMap<String, String>,
}

impl ShaderReload {
    pub(crate) fn from_env() -> Option<Self> {
        ShaderWatcher::from_env().map(Self::new)
    }

    pub(crate) fn new(watcher: ShaderWatcher) -> Self {
        Self {
            watcher,
            applied: BTreeMap::new(),
            errors: BTreeMap::new(),
        }
    }

    /// Counts a frame and applies edits found: a valid edit swaps every kernel and render
    /// pipeline built from the file (`render` rebuilds the render pipelines of a file text and
    /// returns how many it swapped), an invalid one keeps the old pipelines and records the error.
    /// Returns how many edited files were processed.
    pub(crate) fn step(
        &mut self,
        device: &wgpu::Device,
        kernels: &KernelCache,
        render: &mut dyn FnMut(&str, &str) -> Result<usize, String>,
    ) -> usize {
        let changes = self.watcher.poll();
        let processed = changes.len();
        for c in changes {
            let key = self.match_key(&c);
            let result = match kernels.reload_matching(device, &key, &c.new) {
                Ok(0) => render(&key, &c.new),
                other => other,
            };
            self.record(c, result);
        }
        processed
    }

    /// The text the pipelines currently hold for `c`'s file: the last good edit, or the text
    /// before the first failed one (the watcher's `old` is the previous, possibly bad, text).
    fn match_key(&self, c: &Changed) -> String {
        self.applied.get(&c.file).unwrap_or(&c.old).clone()
    }

    fn record(&mut self, c: Changed, result: Result<usize, String>) {
        match result {
            Ok(n) => {
                tracing::info!(file = %c.file, pipelines = n, "shader reloaded");
                self.applied.insert(c.file.clone(), c.new);
                self.errors.remove(&c.file);
            }
            Err(e) => {
                tracing::error!(file = %c.file, error = %e, "shader reload failed, keeping the previous pipeline");
                // Without this the next edit would be matched against the bad text and miss.
                self.applied.entry(c.file.clone()).or_insert(c.old);
                self.errors.insert(c.file, e);
            }
        }
    }

    /// Overlay lines for the files whose latest edit failed (at most 6 lines per file).
    pub(crate) fn notes(&self) -> Vec<String> {
        let mut out = Vec::new();
        for (file, e) in &self.errors {
            out.extend(
                e.lines()
                    .filter(|l| !l.trim().is_empty())
                    .take(6)
                    .map(|l| format!("shader {file}: {l}")),
            );
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    const GOOD: &str = "@compute @workgroup_size(1) fn main() {}\n";

    #[test]
    fn fix_after_a_bad_first_edit_is_matched_against_the_last_good_text() {
        let dir = std::env::temp_dir();
        let mut r = ShaderReload::new(ShaderWatcher::new(&dir, 1));
        let first = Changed {
            file: "a.wgsl".into(),
            old: GOOD.into(),
            new: "bad".into(),
        };
        assert_eq!(r.match_key(&first), GOOD);
        r.record(first, Err("boom".into()));
        let fix = Changed {
            file: "a.wgsl".into(),
            old: "bad".into(),
            new: "fixed".into(),
        };
        assert_eq!(r.match_key(&fix), GOOD, "not the bad text");
        r.record(fix, Ok(1));
        assert!(r.notes().is_empty());
    }

    #[test]
    fn valid_source_passes_without_a_device() {
        assert!(validate_wgsl(GOOD).is_ok());
    }

    #[test]
    fn syntax_error_names_the_line() {
        let e = validate_wgsl("\n\nfn main( {\n").unwrap_err();
        assert!(e.contains(":3:"), "{e}");
    }

    #[test]
    fn type_error_is_a_validation_error() {
        let e = validate_wgsl("fn f() -> i32 { return 1.0; }\n").unwrap_err();
        assert!(!e.is_empty());
    }

    fn set_mtime(p: &Path, secs: u64) {
        let f = std::fs::OpenOptions::new().write(true).open(p).unwrap();
        f.set_modified(SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(secs))
            .unwrap();
    }

    #[test]
    fn edit_is_reported_once_and_identical_rewrite_is_not() {
        let dir = std::env::temp_dir().join(format!("arc_shd_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("a.wgsl");
        std::fs::write(&f, GOOD).unwrap();
        set_mtime(&f, 1000);
        let mut w = ShaderWatcher::new(&dir, 2);
        assert!(w.poll().is_empty(), "interval not reached");
        assert!(w.poll().is_empty(), "no change");
        std::fs::write(&f, "// edit\n").unwrap();
        set_mtime(&f, 2000);
        w.poll();
        let c = w.poll();
        assert_eq!(c.len(), 1);
        assert_eq!(
            (c[0].file.as_str(), c[0].old.as_str(), c[0].new.as_str()),
            ("a.wgsl", GOOD, "// edit\n")
        );
        w.poll();
        assert!(w.poll().is_empty(), "reported once");
        std::fs::write(&f, "// edit\n").unwrap();
        set_mtime(&f, 3000);
        w.poll();
        assert!(w.poll().is_empty(), "same text is no change");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    fn shader(v: u32) -> String {
        format!(
            "@group(0) @binding(0) var<storage, read_write> o: array<u32>;
             @compute @workgroup_size(1) fn main() {{ o[0] = {v}u; }}
"
        )
    }

    fn run(device: &wgpu::Device, queue: &wgpu::Queue, k: &crate::compute::Kernel) -> u32 {
        let usage = wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC;
        let buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 4,
            usage,
            mapped_at_creation: false,
        });
        let rb = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 4,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let group = k.bind(device, &[&buf]);
        let mut enc = device.create_command_encoder(&Default::default());
        k.dispatch(&mut enc, &group, [1, 1, 1], None);
        enc.copy_buffer_to_buffer(&buf, 0, &rb, 0, 4);
        queue.submit([enc.finish()]);
        rb.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        u32::from_le_bytes(
            rb.slice(..).get_mapped_range().unwrap()[..4]
                .try_into()
                .unwrap(),
        )
    }

    /// Kernels sharing an include are reloaded all or nothing: when one fails, none is swapped.
    #[test]
    fn shared_include_reload_is_all_or_nothing() {
        let instance = wgpu::Instance::new(crate::backend::instance_descriptor(false));
        let Ok(adapter) =
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
        else {
            println!("SKIP shader reload test: no adapter");
            return;
        };
        let (device, queue) =
            pollster::block_on(adapter.request_device(&Default::default())).expect("device");
        let inc = |v: u32| {
            format!(
                "const BASE: u32 = {v}u;
"
            )
        };
        let head = "@group(0) @binding(0) var<storage, read_write> o: array<u32>;
";
        let good = format!(
            "{head}@compute @workgroup_size(1) fn main() {{ o[0] = BASE; }}
"
        );
        // Divides by zero at shader-creation time once BASE becomes 5.
        let bad = format!(
            "const CHK: u32 = 1u / (BASE - 5u);
{head}@compute @workgroup_size(1) fn main() {{ o[0] = BASE + CHK; }}
"
        );
        let names = ["g0", "g1", "g2", "g3", "g4", "g5", "g6", "g7", "bad"];
        let mut cache = KernelCache::default();
        let kernels: Vec<_> = names
            .iter()
            .map(|n| {
                let body = if *n == "bad" { &bad } else { &good };
                cache.get(
                    &device,
                    n,
                    &format!("{}{body}", inc(6)),
                    &[crate::compute::Binding::StorageReadWrite],
                )
            })
            .collect();
        let r = cache.reload_matching(&device, &inc(6), &inc(5));
        assert!(r.is_err(), "the bad kernel rejects the edit");
        for k in &kernels[..8] {
            assert_eq!(
                run(&device, &queue, k),
                6,
                "no kernel moved to the new source"
            );
        }
        assert_eq!(
            cache.reload_matching(&device, &inc(6), &inc(7)).ok(),
            Some(9)
        );
        assert_eq!(run(&device, &queue, &kernels[0]), 7);
    }

    #[test]
    fn reload_swaps_on_success_and_keeps_the_old_pipeline_on_failure() {
        let instance = wgpu::Instance::new(crate::backend::instance_descriptor(false));
        let Ok(adapter) =
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
        else {
            println!("SKIP shader reload test: no adapter");
            return;
        };
        let (device, queue) =
            pollster::block_on(adapter.request_device(&Default::default())).expect("device");
        let dir = std::env::temp_dir().join(format!("arc_shd_gpu_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("k.wgsl");
        let write = |text: &str, secs: u64| {
            std::fs::write(&f, text).unwrap();
            set_mtime(&f, secs);
        };
        write(&shader(1), 1000);
        let mut cache = KernelCache::default();
        let k = cache.get(
            &device,
            "k",
            &shader(1),
            &[crate::compute::Binding::StorageReadWrite],
        );
        // A kernel built from two concatenated files: an edit of the include file reloads it.
        let inc = dir.join("inc.wgsl");
        let inc_text = |v: u32| {
            format!(
                "const BASE: u32 = {v}u;
"
            )
        };
        std::fs::write(&inc, inc_text(5)).unwrap();
        set_mtime(&inc, 1000);
        let body = "@group(0) @binding(0) var<storage, read_write> o: array<u32>;
                    @compute @workgroup_size(1) fn main() { o[0] = BASE; }
";
        let k2 = cache.get(
            &device,
            "k2",
            &format!("{}{body}", inc_text(5)),
            &[crate::compute::Binding::StorageReadWrite],
        );
        let mut r = ShaderReload::new(ShaderWatcher::new(&dir, 1));
        assert_eq!(run(&device, &queue, &k), 1);
        assert_eq!(run(&device, &queue, &k2), 5);
        std::fs::write(&inc, inc_text(6)).unwrap();
        set_mtime(&inc, 1500);
        r.step(&device, &cache, &mut |_, _| Ok(0));
        assert_eq!(
            run(&device, &queue, &k2),
            6,
            "include edit reloaded the kernel"
        );
        assert_eq!(run(&device, &queue, &k), 1, "unrelated kernel untouched");

        write(&shader(2), 2000);
        r.step(&device, &cache, &mut |_, _| Ok(0));
        assert!(r.notes().is_empty());
        assert_eq!(run(&device, &queue, &k), 2, "valid edit swapped");

        write(
            "fn main( {
",
            3000,
        );
        r.step(&device, &cache, &mut |_, _| Ok(0));
        assert!(
            r.notes().iter().any(|n| n.starts_with("shader k.wgsl:")),
            "{:?}",
            r.notes()
        );
        assert_eq!(
            run(&device, &queue, &k),
            2,
            "syntax error kept the old pipeline"
        );

        // Valid WGSL, but wgpu rejects the pipeline (entry point `main` is missing): error scope.
        write(&shader(9).replace("fn main", "fn other"), 4000);
        r.step(&device, &cache, &mut |_, _| Ok(0));
        assert!(!r.notes().is_empty());
        assert_eq!(
            run(&device, &queue, &k),
            2,
            "wgpu validation error kept the old pipeline"
        );

        write(&shader(3), 5000);
        r.step(&device, &cache, &mut |_, _| Ok(0));
        assert!(r.notes().is_empty(), "a good edit clears the error");
        assert_eq!(run(&device, &queue, &k), 3, "recovered after failed edits");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn unset_env_gives_no_watcher() {
        // The variable is never set by the test suite.
        if std::env::var_os(ENV).is_none() {
            assert!(ShaderWatcher::from_env().is_none());
        }
    }
}
