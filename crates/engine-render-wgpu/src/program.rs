//! Runs application-supplied compute programs (Phase 30, ADR-0045) on the Phase 23 framework:
//! `engine_render::ComputeProgram` descriptions become cached `Kernel`s, scratch inputs come from
//! the `BufferPool`, and the outputs are either read back (blocking, tests, tools, benchmarks and
//! the CPU-parity gate) or kept resident on the GPU under a byte budget without any readback.
//! Nothing here knows what a program computes.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use engine_render::{
    ProgramBinding, ProgramBuffer, ProgramPass, ProgramRun, ProgramTiming, RenderError,
    ResidentStats,
};

use crate::compute::{Binding, BufferPool, KernelCache};
use crate::gpu_timing::ticks_ms;
use crate::tile_decode::CPU_TIMER_NOTICE;

/// Default byte budget of kept program outputs.
pub const DEFAULT_RESIDENT_BUDGET: u64 = 256 * 1024 * 1024;

pub(crate) fn err(e: impl std::fmt::Display) -> RenderError {
    RenderError::Backend(e.to_string())
}

struct Pending {
    read: wgpu::Buffer,
    state: Arc<AtomicU8>,
    passes: u32,
    cpu_ms: f64,
}

struct Resident {
    buffers: Vec<(usize, wgpu::Buffer)>,
    bytes: u64,
}

/// Kept outputs and the newest timing of the resident path.
pub(crate) struct ProgramState {
    budget: u64,
    sets: HashMap<u64, Resident>,
    /// One timestamp readback in flight per program name (Phase 32).
    pending: HashMap<&'static str, Pending>,
    /// Newest finished timing per program name.
    by_name: HashMap<&'static str, ProgramTiming>,
    /// Newest finished timing of any name.
    last: Option<ProgramTiming>,
}

impl Default for ProgramState {
    fn default() -> Self {
        Self {
            budget: DEFAULT_RESIDENT_BUDGET,
            sets: HashMap::new(),
            pending: HashMap::new(),
            by_name: HashMap::new(),
            last: None,
        }
    }
}

struct Submitted {
    buffers: Vec<wgpu::Buffer>,
    scratch: Vec<wgpu::Buffer>,
    ts: Option<(wgpu::Buffer, u32)>,
    cpu_ms: f64,
}

fn binding_of(b: ProgramBinding) -> Binding {
    match b {
        ProgramBinding::ReadOnly => Binding::StorageRead,
        ProgramBinding::ReadWrite => Binding::StorageReadWrite,
    }
}

fn validate(
    device: &wgpu::Device,
    bufs: &[ProgramBuffer<'_>],
    passes: &[ProgramPass],
) -> Result<(), RenderError> {
    let limits = device.limits();
    for b in bufs {
        let n = match b {
            ProgramBuffer::Input(d) => d.len() as u64,
            ProgramBuffer::Output(n) => *n,
        };
        if n == 0 || n % 4 != 0 || n > limits.max_storage_buffer_binding_size {
            return Err(err(format!(
                "program buffer of {n} bytes is empty, not a multiple of 4 or over the binding limit"
            )));
        }
    }
    for p in passes {
        if p.buffers.len() != p.program.bindings.len() {
            return Err(err("program pass binds the wrong number of buffers"));
        }
        if p.buffers.len() > limits.max_storage_buffers_per_shader_stage as usize {
            return Err(err(
                "program needs more storage buffers than the device offers",
            ));
        }
        if p.buffers.iter().any(|&i| i >= bufs.len()) {
            return Err(err("program pass names a buffer that does not exist"));
        }
        if p.groups
            .iter()
            .any(|&g| g > limits.max_compute_workgroups_per_dimension)
        {
            return Err(err("program dispatch exceeds the workgroup count limit"));
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn submit(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    pool: &mut BufferPool,
    kernels: &mut KernelCache,
    timed: bool,
    bufs: &[ProgramBuffer<'_>],
    passes: &[ProgramPass],
    read: &[usize],
    keep: &[usize],
) -> Result<Submitted, RenderError> {
    let started = std::time::Instant::now();
    validate(device, bufs, passes)?;
    if read.iter().chain(keep).any(|&i| i >= bufs.len()) {
        return Err(err(
            "program read or keep names a buffer that does not exist",
        ));
    }
    let mut buffers = Vec::with_capacity(bufs.len());
    let mut scratch = Vec::new();
    for (i, b) in bufs.iter().enumerate() {
        match b {
            ProgramBuffer::Input(data) if !keep.contains(&i) => {
                let buf = pool.acquire(
                    device,
                    "program-in",
                    data.len() as u64,
                    wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                );
                queue.write_buffer(&buf, 0, data);
                scratch.push(buf.clone());
                buffers.push(buf);
            }
            _ => {
                let size = match b {
                    ProgramBuffer::Input(d) => d.len() as u64,
                    ProgramBuffer::Output(n) => *n,
                };
                let buf = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("program-out"),
                    size,
                    usage: wgpu::BufferUsages::STORAGE
                        | wgpu::BufferUsages::VERTEX
                        | wgpu::BufferUsages::COPY_SRC
                        | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                if let ProgramBuffer::Input(d) = b {
                    queue.write_buffer(&buf, 0, d);
                }
                buffers.push(buf);
            }
        }
    }
    let n = passes.len() as u32;
    let set = (timed && n > 0).then(|| {
        device.create_query_set(&wgpu::QuerySetDescriptor {
            label: Some("program"),
            ty: wgpu::QueryType::Timestamp,
            count: n * 2,
        })
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("program"),
    });
    for (k, p) in passes.iter().enumerate() {
        let bindings: Vec<Binding> = p.program.bindings.iter().map(|b| binding_of(*b)).collect();
        let kernel = kernels.get_entry(
            device,
            p.program.name,
            p.program.wgsl,
            p.program.entry,
            &bindings,
        );
        let refs: Vec<&wgpu::Buffer> = p.buffers.iter().map(|&i| &buffers[i]).collect();
        let group = kernel.bind(device, &refs);
        let q = k as u32 * 2;
        kernel.dispatch(
            &mut encoder,
            &group,
            p.groups,
            set.as_ref().map(|s| (s, q, q + 1)),
        );
    }
    let ts = set.as_ref().map(|s| {
        let bytes = u64::from(n) * 16;
        let resolve = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("program-resolve"),
            size: bytes,
            usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let rd = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("program-ts"),
            size: bytes,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.resolve_query_set(s, 0..n * 2, &resolve, 0);
        encoder.copy_buffer_to_buffer(&resolve, 0, &rd, 0, bytes);
        (rd, n)
    });
    let _ = read; // copies for readback are recorded by the caller of `run`
    let cpu_ms = started.elapsed().as_secs_f64() * 1000.0;
    queue.submit(Some(encoder.finish()));
    Ok(Submitted {
        buffers,
        scratch,
        ts,
        cpu_ms,
    })
}

/// Blocking GPU waits made by tool and test APIs since the process started. The streaming
/// stage never calls them; a test asserts the count does not move across flown frames.
static BLOCKING_WAITS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// See [`BLOCKING_WAITS`].
pub(crate) fn blocking_waits() -> u64 {
    BLOCKING_WAITS.load(Ordering::Relaxed)
}

pub(crate) fn map_wait(device: &wgpu::Device, buf: &wgpu::Buffer) -> Result<Vec<u8>, RenderError> {
    BLOCKING_WAITS.fetch_add(1, Ordering::Relaxed);
    let (tx, rx) = std::sync::mpsc::channel();
    buf.slice(..).map_async(wgpu::MapMode::Read, move |r| {
        let _ = tx.send(r);
    });
    device
        .poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: Some(std::time::Duration::from_secs(30)),
        })
        .map_err(err)?;
    rx.recv().map_err(err)?.map_err(err)?;
    let out = buf.slice(..).get_mapped_range().map_err(err)?.to_vec();
    buf.unmap();
    Ok(out)
}

pub(crate) fn copy_out(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    src: &wgpu::Buffer,
) -> Result<Vec<u8>, RenderError> {
    let rd = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("program-read"),
        size: src.size(),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("program-read"),
    });
    enc.copy_buffer_to_buffer(src, 0, &rd, 0, src.size());
    queue.submit(Some(enc.finish()));
    map_wait(device, &rd)
}

fn gpu_ms(device: &wgpu::Device, queue: &wgpu::Queue, rd: &wgpu::Buffer, n: u32) -> Option<f64> {
    let raw = map_wait(device, rd).ok()?;
    let ticks: Vec<u64> = raw
        .as_chunks::<8>()
        .0
        .iter()
        .map(|c| u64::from_le_bytes(*c))
        .collect();
    let period = queue.get_timestamp_period();
    Some(
        (0..n as usize)
            .filter(|k| ticks.len() > k * 2 + 1)
            .map(|k| ticks_ms(&ticks, k * 2, k * 2 + 1, period))
            .sum(),
    )
}

/// Blocking run: executes the passes, waits and returns the buffers listed in `read`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn run(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    pool: &mut BufferPool,
    kernels: &mut KernelCache,
    timed: bool,
    bufs: &[ProgramBuffer<'_>],
    passes: &[ProgramPass],
    read: &[usize],
) -> Result<ProgramRun, RenderError> {
    let started = std::time::Instant::now();
    let sub = submit(device, queue, pool, kernels, timed, bufs, passes, read, &[])?;
    let mut out = Vec::with_capacity(read.len());
    for &i in read {
        out.push(copy_out(device, queue, &sub.buffers[i])?);
    }
    let timing = match &sub.ts {
        Some((rd, n)) => gpu_ms(device, queue, rd, *n).map(|ms| ProgramTiming {
            ms,
            gpu: true,
            notice: None,
        }),
        None => Some(ProgramTiming {
            ms: sub.cpu_ms,
            gpu: false,
            notice: Some(CPU_TIMER_NOTICE),
        }),
    };
    for b in sub.scratch {
        pool.release(b);
    }
    Ok(ProgramRun {
        read: out,
        timing,
        wall_ms: started.elapsed().as_secs_f64() * 1000.0,
    })
}

impl ProgramState {
    /// Sets the byte budget of kept outputs (existing sets are kept even if over it).
    pub(crate) fn set_budget(&mut self, bytes: u64) {
        self.budget = bytes;
    }

    pub(crate) fn stats(&self) -> ResidentStats {
        ResidentStats {
            sets: self.sets.len(),
            bytes: self.sets.values().map(|s| s.bytes).sum(),
            budget: self.budget,
        }
    }

    pub(crate) fn release(&mut self, key: u64) -> bool {
        self.sets.remove(&key).is_some()
    }

    /// Non-blocking run that keeps the buffers listed in `keep` under `key` and never reads back.
    /// Outputs are usable by later GPU work once this submission ran.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn run_resident(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        pool: &mut BufferPool,
        kernels: &mut KernelCache,
        timed: bool,
        name: &'static str,
        key: u64,
        bufs: &[ProgramBuffer<'_>],
        passes: &[ProgramPass],
        keep: &[usize],
    ) -> Result<(), RenderError> {
        let size_of = |i: usize| match bufs.get(i) {
            Some(ProgramBuffer::Input(d)) => d.len() as u64,
            Some(ProgramBuffer::Output(n)) => *n,
            None => 0,
        };
        let want: u64 = keep.iter().map(|&i| size_of(i)).sum();
        let others: u64 = self
            .sets
            .iter()
            .filter(|(k, _)| **k != key)
            .map(|(_, s)| s.bytes)
            .sum();
        if others + want > self.budget {
            return Err(err(format!(
                "program residency over budget: {} + {want} > {} bytes",
                others, self.budget
            )));
        }
        let sub = submit(device, queue, pool, kernels, timed, bufs, passes, &[], keep)?;
        let mut kept = Vec::with_capacity(keep.len());
        for &i in keep {
            kept.push((i, sub.buffers[i].clone()));
        }
        self.sets.insert(
            key,
            Resident {
                buffers: kept,
                bytes: want,
            },
        );
        for b in sub.scratch {
            pool.release(b);
        }
        match sub.ts {
            Some((rd, passes)) if !self.pending.contains_key(name) => {
                let state = Arc::new(AtomicU8::new(0));
                let s = state.clone();
                rd.slice(..).map_async(wgpu::MapMode::Read, move |r| {
                    s.store(if r.is_ok() { 2 } else { 3 }, Ordering::Release);
                });
                self.pending.insert(
                    name,
                    Pending {
                        read: rd,
                        state,
                        passes,
                        cpu_ms: sub.cpu_ms,
                    },
                );
            }
            Some(_) => {}
            None => {
                let t = ProgramTiming {
                    ms: sub.cpu_ms,
                    gpu: false,
                    notice: Some(CPU_TIMER_NOTICE),
                };
                self.by_name.insert(name, t.clone());
                self.last = Some(t);
            }
        }
        Ok(())
    }

    /// The newest finished timing of any program, collected without waiting.
    pub(crate) fn poll_timing(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> Option<ProgramTiming> {
        self.poll_all(device, queue);
        self.last.clone()
    }

    /// Collects every finished timestamp readback without waiting and returns the newest timing
    /// of each program name.
    pub(crate) fn poll_all(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> Vec<(&'static str, ProgramTiming)> {
        if !self.pending.is_empty() {
            let _ = device.poll(wgpu::PollType::Poll);
        }
        let names: Vec<&'static str> = self.pending.keys().copied().collect();
        for name in names {
            let Some(p) = self.pending.get(name) else {
                continue;
            };
            let t = match p.state.load(Ordering::Acquire) {
                2 => {
                    let ticks: Vec<u64> = p
                        .read
                        .slice(..)
                        .get_mapped_range()
                        .map(|v| {
                            v.as_chunks::<8>()
                                .0
                                .iter()
                                .map(|c| u64::from_le_bytes(*c))
                                .collect()
                        })
                        .unwrap_or_default();
                    p.read.unmap();
                    let period = queue.get_timestamp_period();
                    let ms = (0..p.passes as usize)
                        .filter(|k| ticks.len() > k * 2 + 1)
                        .map(|k| ticks_ms(&ticks, k * 2, k * 2 + 1, period))
                        .sum();
                    ProgramTiming {
                        ms,
                        gpu: true,
                        notice: None,
                    }
                }
                3 => ProgramTiming {
                    ms: p.cpu_ms,
                    gpu: false,
                    notice: Some(CPU_TIMER_NOTICE),
                },
                _ => continue,
            };
            self.pending.remove(name);
            self.by_name.insert(name, t.clone());
            self.last = Some(t);
        }
        self.by_name.iter().map(|(n, t)| (*n, t.clone())).collect()
    }

    /// A kept buffer (for GPU-side copies).
    pub(crate) fn buffer(&self, key: u64, index: usize) -> Option<&wgpu::Buffer> {
        self.sets
            .get(&key)?
            .buffers
            .iter()
            .find(|(i, _)| *i == index)
            .map(|(_, b)| b)
    }

    /// Blocking readback of a kept buffer (tests, dumps and benchmarks only).
    pub(crate) fn read(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        key: u64,
        index: usize,
    ) -> Result<Option<Vec<u8>>, RenderError> {
        let Some(set) = self.sets.get(&key) else {
            return Ok(None);
        };
        let Some((_, buf)) = set.buffers.iter().find(|(i, _)| *i == index) else {
            return Ok(None);
        };
        copy_out(device, queue, buf).map(Some)
    }
}

/// Whether the device can run programs with up to `storage_buffers` bindings.
pub(crate) fn supported(caps: &engine_render::GpuCapabilities, storage_buffers: u32) -> bool {
    caps.compute && caps.max_storage_buffers_per_stage >= storage_buffers
}
