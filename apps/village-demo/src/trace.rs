//! The windowed frame trace (`--trace <file>`, ADR-0158): one CSV line per presented frame of the
//! real window, with the wall time measured by our own clock (the runtime's `dt` is clamped by the
//! timeline), every CPU phase of the frame before it, the newest GPU time, the uploads and the
//! draw calls. A hitch is read from it by the phase that grew.

use std::fmt::Write as _;
use std::io::Write as _;
use std::time::Instant;

use engine_sdk::SceneState;

/// `m:ss.t` of a time in seconds.
#[must_use]
pub fn timer_text(s: f64) -> String {
    let t = (s * 10.0).floor() as u64;
    format!("{}:{:02}.{}", t / 600, (t / 10) % 60, t % 10)
}

/// The on-screen / title timer: `tour m:ss.t  [wall m:ss.t  ]frame N`. `tour_s` is the simulation
/// clock the camera follows (the trace `tour_t` column, `--time` offset included); `wall_s` is the
/// clearly labelled real time since start, shown only in the live window.
#[must_use]
pub fn timer_line(tour_s: f64, wall_s: Option<f64>, frame: u64) -> String {
    let wall = wall_s.map_or(String::new(), |w| format!("  wall {}", timer_text(w)));
    format!("tour {}{wall}  frame {frame}", timer_text(tour_s))
}

/// The trace file and its clocks.
pub struct Trace {
    file: std::io::BufWriter<std::fs::File>,
    start: Instant,
    last: Instant,
    frame: u64,
    /// Stop after this many seconds of wall time (`--trace-secs`).
    pub limit_s: Option<f64>,
    /// Oversleeps of the watchdog thread (seconds since start, ms late): a stall of the whole
    /// process or machine, as opposed to the render thread being stuck in a call.
    spikes: std::io::BufWriter<std::fs::File>,
    stalls: std::sync::Arc<std::sync::Mutex<Vec<(f64, f64)>>>,
}

impl Trace {
    /// Create `path` and write the header.
    pub fn create(path: &std::path::Path, limit_s: Option<f64>) -> std::io::Result<Self> {
        engine_sdk::enable_event_stats(true);
        let mut file = std::io::BufWriter::new(std::fs::File::create(path)?);
        writeln!(
            file,
            "frame,t_s,wall_ms,dt_ms,update,tick,gpu_frame,extract,packet,instances,submit,uniforms,scene_encode,post_encode,queue_submit,acquire_present,hdr_compile,draws,tris,uploads,upload_kib,inst_total,inst_visible,gpu_ms,eye_x,eye_z,gap_ms,pace_wait,poll,between,redraw,tour_t,ev_n,ev_ms,ev_worst_ms,wait_ms,ev_worst"
        )?;
        let now = Instant::now();
        let stalls = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let shared = std::sync::Arc::clone(&stalls);
        std::thread::Builder::new()
            .name("trace-watchdog".into())
            .spawn(move || {
                loop {
                    let t = Instant::now();
                    std::thread::sleep(std::time::Duration::from_millis(2));
                    let late = t.elapsed().as_secs_f64() * 1.0e3 - 2.0;
                    if late > 15.0 {
                        let at = now.elapsed().as_secs_f64();
                        match shared.lock() {
                            Ok(mut v) => v.push((at, late)),
                            Err(_) => return,
                        }
                    }
                    if std::sync::Arc::strong_count(&shared) < 2 {
                        return;
                    }
                }
            })?;
        let spikes =
            std::io::BufWriter::new(std::fs::File::create(path.with_extension("spikes.txt"))?);
        Ok(Self {
            spikes,
            stalls,
            file,
            start: now,
            last: now,
            frame: 0,
            limit_s,
        })
    }

    /// Frames recorded.
    #[must_use]
    pub fn frames(&self) -> u64 {
        self.frame
    }

    /// Seconds since the trace started.
    #[must_use]
    pub fn elapsed_s(&self) -> f64 {
        self.start.elapsed().as_secs_f64()
    }

    /// Log the adapter and present mode as a comment line.
    pub fn note(&mut self, text: &str) {
        let _ = writeln!(self.file, "# {text}");
    }

    /// One line for the frame that just ended; `dt` is the step the app was given.
    pub fn record(&mut self, dt: f64, scene: &SceneState, eye: [f64; 2], tour_t: f64) {
        let now = Instant::now();
        let wall = now.duration_since(self.last).as_secs_f64() * 1.0e3;
        self.last = now;
        self.frame += 1;
        let (t, b) = (&scene.timings, &scene.timings.backend);
        let gpu = b
            .gpu
            .map_or(0.0, |g| g.passes.as_slice().iter().map(|(_, ms)| ms).sum());
        // Time of the previous frame that no runtime phase accounts for (events, overlay, the
        // platform loop): the wall time less update, tick, gpu_frame, extract, packet, instances
        // and submit.
        let inside = t.update_ms
            + t.tick_ms
            + t.gpu_frame_ms
            + t.extract_ms
            + t.packet_ms
            + t.instances_ms
            + t.submit_ms;
        let mut s = String::new();
        let _ = write!(
            s,
            "{},{:.3},{wall:.2},{:.2},{:.2},{:.2},{:.2},{:.2},{:.2},{:.2},{:.2},{:.2},{:.2},{:.2},{:.2},{:.2},{:.2},{},{},{},{:.1},{},{},{gpu:.2},{:.2},{:.2},{:.2},{:.2},{:.2},{:.2},{:.2},{:.3},{},{:.2},{:.2},{:.2},{}",
            self.frame,
            self.elapsed_s(),
            dt * 1.0e3,
            t.update_ms,
            t.tick_ms,
            t.gpu_frame_ms,
            t.extract_ms,
            t.packet_ms,
            t.instances_ms,
            t.submit_ms,
            b.uniforms_ms,
            b.scene_encode_ms,
            b.post_encode_ms,
            b.queue_submit_ms,
            b.acquire_present_ms,
            b.hdr_compile_ms,
            b.draw_calls,
            b.triangles,
            b.uploads,
            b.upload_bytes as f64 / 1024.0,
            b.instances_total,
            b.instances_visible,
            eye[0],
            eye[1],
            wall - inside,
            b.pace_wait_ms,
            b.poll_ms,
            scene.host_between_ms,
            scene.host_redraw_ms,
            tour_t,
            scene.host_events.0,
            scene.host_events.1,
            scene.host_events.2,
            scene.host_events.4,
            scene.host_events.3.replace(',', ";"),
        );
        let _ = writeln!(self.file, "{s}");
        if wall > 2.0 * 1000.0 / 60.0 && self.frame > 100 {
            let _ = writeln!(
                self.spikes,
                "{} frame {} wall {wall:.1} ms (update {:.1}, submit {:.1}, queue.submit {:.1}, between redraws {:.1})",
                timer_text(self.elapsed_s()),
                self.frame,
                t.update_ms,
                t.submit_ms,
                b.queue_submit_ms,
                scene.host_between_ms
            );
            let _ = self.spikes.flush();
        }
        let stalls: Vec<(f64, f64)> = self
            .stalls
            .lock()
            .map(|mut v| std::mem::take(&mut *v))
            .unwrap_or_default();
        for (at, late) in stalls {
            let _ = writeln!(self.file, "# {at:.3} watchdog thread {late:.1} ms late");
        }
    }

    /// Write a marker line (`# t_s text`) for an event at this moment.
    pub fn marker(&mut self, text: &str) {
        let t = self.elapsed_s();
        let _ = writeln!(self.file, "# {t:.3} {text}");
    }

    /// Flush the file.
    pub fn flush(&mut self) {
        let _ = self.file.flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timer_text_formats_minutes_seconds_tenths() {
        assert_eq!(timer_text(0.0), "0:00.0");
        assert_eq!(timer_text(54.79), "0:54.7");
        assert_eq!(timer_text(62.3), "1:02.3");
    }

    /// The `tour` field is the simulation clock; a larger (injected) wall clock must not leak into it.
    #[test]
    fn timer_line_tracks_sim_clock_not_wall_clock() {
        assert_eq!(
            timer_line(54.7, Some(62.3), 2430),
            "tour 0:54.7  wall 1:02.3  frame 2430"
        );
        assert_eq!(timer_line(54.7, None, 7), "tour 0:54.7  frame 7");
        // Same sim time, different wall times: the tour field is identical.
        let a = timer_line(10.0, Some(10.0), 1);
        let b = timer_line(10.0, Some(99.0), 1);
        assert!(a.starts_with("tour 0:10.0") && b.starts_with("tour 0:10.0"));
    }
}
