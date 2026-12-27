//! Per-frame draw and upload counters for the profiler (`BackendTimings::draw_calls` and
//! friends). Process-wide relaxed atomics: the render path adds, `submit` takes and resets, so
//! the numbers cover everything recorded since the previous submit.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};

static DRAWS: AtomicU32 = AtomicU32::new(0);
static TRIANGLES: AtomicU64 = AtomicU64::new(0);
static UPLOADS: AtomicU32 = AtomicU32::new(0);
static UPLOAD_BYTES: AtomicU64 = AtomicU64::new(0);

/// One mesh draw of `indices` vertices (indices, or vertices when not indexed) and `instances`.
pub(crate) fn draw(indices: u32, instances: u32) {
    DRAWS.fetch_add(1, Relaxed);
    TRIANGLES.fetch_add(u64::from(indices / 3) * u64::from(instances), Relaxed);
}

/// One upload of `bytes` made without `write_buffer_counted` (`Queue::write_buffer_with`).
pub(crate) fn upload(bytes: u64) {
    UPLOADS.fetch_add(1, Relaxed);
    UPLOAD_BYTES.fetch_add(bytes, Relaxed);
}

/// Draws, triangles, uploads and upload bytes since the last call.
pub(crate) fn take() -> (u32, u64, u32, u64) {
    (
        DRAWS.swap(0, Relaxed),
        TRIANGLES.swap(0, Relaxed),
        UPLOADS.swap(0, Relaxed),
        UPLOAD_BYTES.swap(0, Relaxed),
    )
}

/// `Queue::write_buffer` that counts the call and its bytes.
pub(crate) trait QueueCounted {
    fn write_buffer_counted(&self, buffer: &wgpu::Buffer, offset: u64, data: &[u8]);
}

impl QueueCounted for wgpu::Queue {
    fn write_buffer_counted(&self, buffer: &wgpu::Buffer, offset: u64, data: &[u8]) {
        UPLOADS.fetch_add(1, Relaxed);
        UPLOAD_BYTES.fetch_add(data.len() as u64, Relaxed);
        self.write_buffer(buffer, offset, data);
    }
}
