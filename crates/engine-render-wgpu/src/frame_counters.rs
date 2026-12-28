//! Per-frame draw and upload counters for the profiler (`BackendTimings::draw_calls` and
//! friends). Thread-local: a frame is recorded and submitted on one thread, and tests run many
//! backends on parallel threads of one process, so a process-wide counter would take another
//! backend's draws into this frame's count. The render path adds, `submit` takes and resets, so
//! the numbers cover everything recorded since the previous submit on this thread.

use std::cell::Cell;

thread_local! {
    /// Draws, triangles, uploads, upload bytes, compute bind groups created.
    static COUNTS: Cell<Counts> = const { Cell::new((0, 0, 0, 0, 0)) };
}

type Counts = (u32, u64, u32, u64, u32);

fn add(f: impl FnOnce(&mut Counts)) {
    COUNTS.with(|c| {
        let mut v = c.get();
        f(&mut v);
        c.set(v);
    });
}

/// One mesh draw of `indices` vertices (indices, or vertices when not indexed) and `instances`.
pub(crate) fn draw(indices: u32, instances: u32) {
    add(|v| {
        v.0 += 1;
        v.1 += u64::from(indices / 3) * u64::from(instances);
    });
}

/// One upload of `bytes` made without `write_buffer_counted` (`Queue::write_buffer_with`).
pub(crate) fn upload(bytes: u64) {
    add(|v| {
        v.2 += 1;
        v.3 += bytes;
    });
}

/// One bind group made by a compute kernel (`Kernel::bind`, `bind_resources`).
pub(crate) fn bind_group() {
    add(|v| v.4 += 1);
}

/// Draws, triangles, uploads, upload bytes and bind groups since the last call on this thread.
pub(crate) fn take() -> Counts {
    COUNTS.with(|c| c.replace((0, 0, 0, 0, 0)))
}

/// `Queue::write_buffer` that counts the call and its bytes.
pub(crate) trait QueueCounted {
    fn write_buffer_counted(&self, buffer: &wgpu::Buffer, offset: u64, data: &[u8]);
}

impl QueueCounted for wgpu::Queue {
    fn write_buffer_counted(&self, buffer: &wgpu::Buffer, offset: u64, data: &[u8]) {
        upload(data.len() as u64);
        self.write_buffer(buffer, offset, data);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Another thread's draws are not this thread's frame (parallel tests, one backend each).
    #[test]
    fn counts_are_per_thread() {
        take();
        draw(300, 2);
        std::thread::spawn(|| {
            draw(30, 1);
            assert_eq!(take(), (1, 10, 0, 0, 0));
        })
        .join()
        .expect("thread");
        assert_eq!(take(), (1, 200, 0, 0, 0));
        assert_eq!(take(), (0, 0, 0, 0, 0));
    }
}
