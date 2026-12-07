//! GPU-free description of a compute program supplied by an application or extension (Phase 30,
//! ADR-0045): the WGSL source, the access of each storage binding and the passes that run it.
//! Nothing here names a GPU type; `engine-render-wgpu` compiles and runs it on the Phase 23
//! framework. The engine knows nothing about what the program computes.

/// How a program reads or writes one storage binding (all bindings are in group 0, compute stage).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProgramBinding {
    /// `var<storage, read>`.
    ReadOnly,
    /// `var<storage, read_write>`.
    ReadWrite,
}

/// One compute entry point with its binding layout. Built once as a `static`; the backend caches
/// the compiled pipeline by `name`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ComputeProgram {
    /// Unique pipeline name (also the label and the timing name).
    pub name: &'static str,
    /// WGSL source of the module.
    pub wgsl: &'static str,
    /// Entry point function.
    pub entry: &'static str,
    /// Binding `i` of group 0 has access `bindings[i]`.
    pub bindings: &'static [ProgramBinding],
}

/// A buffer of a program run.
#[derive(Debug, Clone, Copy)]
pub enum ProgramBuffer<'a> {
    /// Initial contents (bytes, a multiple of 4).
    Input(&'a [u8]),
    /// Zero-initialised output of this many bytes (a multiple of 4).
    Output(u64),
}

/// One dispatch: program, the run buffers bound to its bindings in order, workgroup counts. Passes
/// are separate compute passes, so a later pass sees every write of an earlier one.
#[derive(Debug, Clone)]
pub struct ProgramPass {
    /// The program.
    pub program: &'static ComputeProgram,
    /// `buffers[i]` is the index of the run buffer bound to binding `i`.
    pub buffers: Vec<usize>,
    /// Workgroup counts.
    pub groups: [u32; 3],
}

/// Time of one program run (all its passes), never blocking to obtain on the resident path.
#[derive(Debug, Clone, PartialEq)]
pub struct ProgramTiming {
    /// Milliseconds.
    pub ms: f64,
    /// True for GPU timestamps; false for CPU encode time.
    pub gpu: bool,
    /// Set when `gpu` is false: the visible notice that the number is a CPU timer.
    pub notice: Option<&'static str>,
}

/// Outcome of a blocking program run.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProgramRun {
    /// Contents of the buffers listed in `read`, in that order.
    pub read: Vec<Vec<u8>>,
    /// Dispatch time.
    pub timing: Option<ProgramTiming>,
    /// Wall time of record, submit, wait and readback in milliseconds.
    pub wall_ms: f64,
}

/// Residency numbers of kept program outputs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ResidentStats {
    /// Keys resident.
    pub sets: usize,
    /// Bytes they hold (never above `budget`).
    pub bytes: u64,
    /// The byte budget.
    pub budget: u64,
}
