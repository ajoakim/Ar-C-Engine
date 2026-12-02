//! Deterministic clock and timeline (ADR-0030).
//!
//! A [`Timeline`] turns the raw per-frame real-time delta into the quantities a simulation needs:
//! a clamped delta, a scaled and pausable game time, an optional fixed-step accumulator with a
//! render interpolation alpha, and monotonic counters. All accounting is in integer nanoseconds so
//! long runs never drift; the `f64` seconds handed to apps are derived from the same clamped
//! delta. The timeline never reads a clock: the caller supplies deltas (a platform loop, a replay,
//! or a [`ScriptedClock`] in tests), so the same input sequence always yields the same output.

use serde::{Deserialize, Serialize};

/// Nanoseconds per second.
pub const NANOS_PER_SEC: u64 = 1_000_000_000;

/// Largest accepted time scale (a guard against overflow, not a design limit).
const MAX_TIME_SCALE: f64 = 1.0e6;

/// Default maximum frame delta: 0.25 s.
pub const DEFAULT_MAX_DT_NS: u64 = 250_000_000;

/// Default length of a single step while paused: one 60 Hz frame.
pub const DEFAULT_STEP_NS: u64 = 16_666_667;

/// Default cap on fixed updates in one frame.
pub const DEFAULT_MAX_FIXED_PER_FRAME: u32 = 16;

/// Timeline settings. The default passes frame deltas through unchanged except for the 0.25 s clamp.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TimelineConfig {
    /// Largest real delta accepted for one frame, in nanoseconds (spiral-of-death and
    /// breakpoint-resume protection). Longer frames are clamped, not dropped.
    pub max_dt_ns: u64,
    /// Game seconds per real second: 1 is real time, 0.5 slow motion, 0 frozen. Finite and in
    /// `0..=1e6`; anything else is treated as 0.
    pub time_scale: f64,
    /// Fixed update length in nanoseconds, or `None` for no fixed updates.
    pub fixed_step_ns: Option<u64>,
    /// Most fixed updates produced in one frame; excess game time is dropped (and counted).
    pub max_fixed_per_frame: u32,
    /// Game time advanced by one single-step while paused when no fixed step is set.
    pub single_step_ns: u64,
}

impl Default for TimelineConfig {
    fn default() -> Self {
        Self {
            max_dt_ns: DEFAULT_MAX_DT_NS,
            time_scale: 1.0,
            fixed_step_ns: None,
            max_fixed_per_frame: DEFAULT_MAX_FIXED_PER_FRAME,
            single_step_ns: DEFAULT_STEP_NS,
        }
    }
}

/// What one [`Timeline::advance`] produced. `Copy`; apps read it from `SceneState::timeline`.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct FrameTime {
    /// Clamped real delta in seconds.
    pub real_dt: f64,
    /// Game delta in seconds: `real_dt * time_scale`, 0 while paused, one step on a single-step.
    pub game_dt: f64,
    /// Clamped real delta in nanoseconds.
    pub real_dt_ns: u64,
    /// Game delta in nanoseconds.
    pub game_dt_ns: u64,
    /// Fixed updates due this frame.
    pub fixed_ticks: u32,
    /// Fraction of a fixed step left over after the due updates, in `[0, 1)`; 0 without a fixed step.
    pub alpha: f64,
    /// The timeline is paused and this frame was not a single-step.
    pub paused: bool,
    /// This frame was a single-step taken while paused.
    pub stepped: bool,
    /// The raw delta exceeded the maximum and was clamped.
    pub clamped: bool,
}

/// The clock state. Serialisable, so a replay can restore or re-drive it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Timeline {
    config: TimelineConfig,
    paused: bool,
    step_requested: bool,
    real_time_ns: u64,
    game_time_ns: u64,
    frame_index: u64,
    fixed_tick_index: u64,
    accumulator_ns: u64,
    dropped_ns: u64,
    last: FrameTime,
}

impl Default for Timeline {
    fn default() -> Self {
        Self::new(TimelineConfig::default())
    }
}

fn sanitize_scale(scale: f64) -> f64 {
    if scale.is_finite() {
        scale.clamp(0.0, MAX_TIME_SCALE)
    } else {
        0.0
    }
}

fn secs_to_ns(s: f64) -> u64 {
    // Saturating float-to-int cast; the input is finite and non-negative here.
    (s * NANOS_PER_SEC as f64).round() as u64
}

impl Timeline {
    /// A timeline at time zero.
    pub fn new(mut config: TimelineConfig) -> Self {
        config.time_scale = sanitize_scale(config.time_scale);
        if config.fixed_step_ns == Some(0) {
            config.fixed_step_ns = None;
        }
        Self {
            config,
            paused: false,
            step_requested: false,
            real_time_ns: 0,
            game_time_ns: 0,
            frame_index: 0,
            fixed_tick_index: 0,
            accumulator_ns: 0,
            dropped_ns: 0,
            last: FrameTime::default(),
        }
    }

    /// Advance by a raw real delta in seconds. Non-finite and negative deltas count as 0.
    ///
    /// With the default configuration (scale 1, not paused, delta at most the clamp) the
    /// returned `game_dt` is bit-identical to the input.
    pub fn advance(&mut self, raw_dt_s: f64) -> FrameTime {
        let max_s = self.config.max_dt_ns as f64 / NANOS_PER_SEC as f64;
        let raw = if raw_dt_s.is_finite() && raw_dt_s > 0.0 {
            raw_dt_s
        } else {
            0.0
        };
        let clamped = raw > max_s;
        let real_dt = if clamped { max_s } else { raw };
        let real_ns = if clamped {
            self.config.max_dt_ns
        } else {
            secs_to_ns(real_dt)
        };
        self.step(real_dt, real_ns, clamped)
    }

    /// Advance by a raw real delta in nanoseconds (the exact, replayable form).
    pub fn advance_ns(&mut self, raw_dt_ns: u64) -> FrameTime {
        let clamped = raw_dt_ns > self.config.max_dt_ns;
        let real_ns = raw_dt_ns.min(self.config.max_dt_ns);
        self.step(real_ns as f64 / NANOS_PER_SEC as f64, real_ns, clamped)
    }

    /// Advance by the next delta of a time source.
    pub fn advance_from(&mut self, source: &mut dyn TimeSource) -> FrameTime {
        self.advance_ns(source.next_dt_ns())
    }

    fn step(&mut self, real_dt: f64, real_ns: u64, clamped: bool) -> FrameTime {
        let scale = self.config.time_scale;
        let stepped = self.paused && self.step_requested;
        self.step_requested = false;
        let frozen = self.paused && !stepped;
        let (game_dt, game_ns) = if frozen {
            (0.0, 0)
        } else if stepped {
            let ns = self
                .config
                .fixed_step_ns
                .unwrap_or(self.config.single_step_ns);
            (ns as f64 / NANOS_PER_SEC as f64, ns)
        } else if scale == 1.0 {
            (real_dt, real_ns)
        } else {
            (real_dt * scale, secs_to_ns(real_dt * scale))
        };
        self.real_time_ns = self.real_time_ns.saturating_add(real_ns);
        self.game_time_ns = self.game_time_ns.saturating_add(game_ns);
        self.frame_index += 1;
        let mut ticks = 0u32;
        if let Some(step) = self.config.fixed_step_ns {
            if stepped {
                ticks = 1;
            } else {
                let acc = self.accumulator_ns.saturating_add(game_ns);
                let due = acc / step;
                self.accumulator_ns = acc % step;
                let cap = u64::from(self.config.max_fixed_per_frame);
                if due > cap {
                    self.dropped_ns = self.dropped_ns.saturating_add((due - cap) * step);
                    ticks = self.config.max_fixed_per_frame;
                } else {
                    ticks = due as u32;
                }
            }
            self.fixed_tick_index += u64::from(ticks);
        }
        let alpha = self
            .config
            .fixed_step_ns
            .map_or(0.0, |s| self.accumulator_ns as f64 / s as f64);
        self.last = FrameTime {
            real_dt,
            game_dt,
            real_dt_ns: real_ns,
            game_dt_ns: game_ns,
            fixed_ticks: ticks,
            alpha,
            paused: frozen,
            stepped,
            clamped,
        };
        self.last
    }

    /// Pause or resume. Resuming also cancels a pending single-step.
    pub fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
        if !paused {
            self.step_requested = false;
        }
    }

    /// Flip the paused flag; returns the new value.
    pub fn toggle_pause(&mut self) -> bool {
        self.set_paused(!self.paused);
        self.paused
    }

    /// While paused, make the next frame advance game time by exactly one step (the fixed step if
    /// set, else `single_step_ns`). Ignored when not paused.
    pub fn request_step(&mut self) {
        if self.paused {
            self.step_requested = true;
        }
    }

    /// Set the time scale (see [`TimelineConfig::time_scale`]).
    pub fn set_time_scale(&mut self, scale: f64) {
        self.config.time_scale = sanitize_scale(scale);
    }

    /// Set the maximum accepted frame delta in seconds (non-finite or non-positive means 0).
    pub fn set_max_dt(&mut self, seconds: f64) {
        self.config.max_dt_ns = if seconds.is_finite() && seconds > 0.0 {
            secs_to_ns(seconds)
        } else {
            0
        };
    }

    /// Enable fixed updates of `step_ns` (0 disables them). Resets the accumulator.
    pub fn set_fixed_step_ns(&mut self, step_ns: u64) {
        self.config.fixed_step_ns = (step_ns > 0).then_some(step_ns);
        self.accumulator_ns = 0;
    }

    /// The configuration.
    pub fn config(&self) -> &TimelineConfig {
        &self.config
    }

    /// The most recent [`FrameTime`] (all zero before the first advance).
    pub fn last(&self) -> FrameTime {
        self.last
    }

    /// Paused flag (a pending single-step still counts as paused).
    pub fn is_paused(&self) -> bool {
        self.paused
    }

    /// Monotonic real time in nanoseconds (sum of clamped real deltas).
    pub fn real_time_ns(&self) -> u64 {
        self.real_time_ns
    }

    /// Game time in nanoseconds (scaled, pausable).
    pub fn game_time_ns(&self) -> u64 {
        self.game_time_ns
    }

    /// Monotonic real time in seconds.
    pub fn real_time(&self) -> f64 {
        self.real_time_ns as f64 / NANOS_PER_SEC as f64
    }

    /// Game time in seconds.
    pub fn game_time(&self) -> f64 {
        self.game_time_ns as f64 / NANOS_PER_SEC as f64
    }

    /// Frames advanced so far.
    pub fn frame_index(&self) -> u64 {
        self.frame_index
    }

    /// Fixed updates produced so far.
    pub fn fixed_tick_index(&self) -> u64 {
        self.fixed_tick_index
    }

    /// Game time not yet consumed by a fixed update, in nanoseconds (less than one step).
    pub fn accumulator_ns(&self) -> u64 {
        self.accumulator_ns
    }

    /// Game time discarded by the per-frame fixed-update cap, in nanoseconds.
    pub fn dropped_ns(&self) -> u64 {
        self.dropped_ns
    }
}

/// A supplier of real frame deltas, so tests and replays never need a wall clock.
pub trait TimeSource {
    /// The next real frame delta in nanoseconds.
    fn next_dt_ns(&mut self) -> u64;
}

/// A scripted [`TimeSource`]: plays back a list of deltas, then repeats the last one (0 if empty).
#[derive(Debug, Clone, Default)]
pub struct ScriptedClock {
    dts_ns: Vec<u64>,
    next: usize,
}

impl ScriptedClock {
    /// Script from nanosecond deltas.
    pub fn new(dts_ns: Vec<u64>) -> Self {
        Self { dts_ns, next: 0 }
    }

    /// `n` frames of a constant delta.
    pub fn constant(dt_ns: u64, n: usize) -> Self {
        Self::new(vec![dt_ns; n])
    }
}

impl TimeSource for ScriptedClock {
    fn next_dt_ns(&mut self) -> u64 {
        let v = self
            .dts_ns
            .get(self.next)
            .or_else(|| self.dts_ns.last())
            .copied()
            .unwrap_or(0);
        self.next = self.next.saturating_add(1);
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: u64 = 1_000_000;

    fn fixed(step_ns: u64) -> Timeline {
        Timeline::new(TimelineConfig {
            fixed_step_ns: Some(step_ns),
            ..TimelineConfig::default()
        })
    }

    #[test]
    fn default_passes_dt_through_bit_for_bit() {
        let mut t = Timeline::default();
        for dt in [
            1.0 / 60.0,
            0.1,
            0.249_999,
            1e-9,
            0.0,
            0.016_666_666_666_666_666,
        ] {
            let f = t.advance(dt);
            assert_eq!(f.game_dt.to_bits(), dt.to_bits());
            assert_eq!(f.real_dt.to_bits(), dt.to_bits());
            assert!(!f.clamped && !f.paused && !f.stepped);
        }
    }

    #[test]
    fn clamps_long_frames_and_bad_input() {
        let mut t = Timeline::default();
        let f = t.advance(30.0);
        assert!(f.clamped);
        assert_eq!(f.real_dt_ns, DEFAULT_MAX_DT_NS);
        assert_eq!(f.game_dt, 0.25);
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1.0] {
            let f = t.advance(bad);
            assert_eq!(f.game_dt, 0.0);
            assert_eq!(f.real_dt_ns, 0);
        }
        assert_eq!(t.advance_ns(u64::MAX).real_dt_ns, DEFAULT_MAX_DT_NS);
        assert_eq!(t.advance(f64::MAX).real_dt_ns, DEFAULT_MAX_DT_NS);
    }

    #[test]
    fn time_scale_slow_fast_and_zero() {
        let mut t = Timeline::default();
        t.set_time_scale(0.5);
        let f = t.advance(0.1);
        assert_eq!(f.game_dt, 0.05);
        assert_eq!(f.real_dt, 0.1);
        t.set_time_scale(4.0);
        assert_eq!(t.advance(0.1).game_dt, 0.4);
        t.set_time_scale(0.0);
        let f = t.advance(0.1);
        assert_eq!(f.game_dt, 0.0);
        assert!(
            !f.paused,
            "scale 0 freezes game time without the paused flag"
        );
        assert_eq!(t.real_time_ns(), 300 * MS);
        assert_eq!(t.game_time_ns(), 450 * MS);
        t.set_time_scale(f64::NAN);
        assert_eq!(t.config().time_scale, 0.0);
        t.set_time_scale(1e300);
        assert!(t.advance(0.25).game_dt.is_finite());
    }

    #[test]
    fn pause_and_single_step() {
        let mut t = Timeline::default();
        t.advance(0.1);
        t.request_step();
        assert_eq!(t.advance(0.1).game_dt, 0.1, "step ignored while running");
        t.set_paused(true);
        let f = t.advance(0.1);
        assert!(f.paused && !f.stepped);
        assert_eq!((f.game_dt, f.game_dt_ns), (0.0, 0));
        assert_eq!(t.real_time_ns(), 300 * MS, "real time keeps running");
        assert_eq!(t.game_time_ns(), 200 * MS);
        t.request_step();
        let f = t.advance(0.5);
        assert!(f.stepped && !f.paused);
        assert_eq!(f.game_dt_ns, DEFAULT_STEP_NS);
        assert!(t.advance(0.1).paused, "one step per request");
        t.request_step();
        t.set_paused(false);
        assert_eq!(t.advance(0.1).game_dt, 0.1);
        assert!(t.toggle_pause());
        assert!(!t.toggle_pause());
    }

    #[test]
    fn single_step_uses_fixed_step_and_yields_one_tick() {
        let mut t = fixed(10 * MS);
        t.advance(0.025);
        assert_eq!((t.fixed_tick_index(), t.accumulator_ns()), (2, 5 * MS));
        t.set_paused(true);
        t.request_step();
        let f = t.advance(0.001);
        assert_eq!((f.fixed_ticks, f.game_dt_ns), (1, 10 * MS));
        assert_eq!(t.accumulator_ns(), 5 * MS);
        assert_eq!(t.advance(0.1).fixed_ticks, 0);
        assert_eq!(t.fixed_tick_index(), 3);
    }

    #[test]
    fn accumulator_exact_over_long_run_without_drift() {
        // 60 Hz fixed step driven by 144 Hz frames for an hour of game time.
        let step = NANOS_PER_SEC / 60;
        let frame = NANOS_PER_SEC / 144;
        let mut t = fixed(step);
        let frames = 144 * 3600;
        let mut ticks = 0u64;
        for _ in 0..frames {
            let f = t.advance_ns(frame);
            assert!((0.0..1.0).contains(&f.alpha));
            ticks += u64::from(f.fixed_ticks);
        }
        let total = frame * frames;
        assert_eq!(t.game_time_ns(), total);
        assert_eq!(ticks, total / step);
        assert_eq!(t.fixed_tick_index(), ticks);
        assert_eq!(t.accumulator_ns(), total % step);
        assert_eq!(t.dropped_ns(), 0);
    }

    #[test]
    fn fixed_cap_drops_excess_and_conserves() {
        let mut t = Timeline::new(TimelineConfig {
            max_dt_ns: u64::MAX,
            fixed_step_ns: Some(MS),
            max_fixed_per_frame: 5,
            ..TimelineConfig::default()
        });
        let f = t.advance_ns(100 * MS + 400_000);
        assert_eq!(f.fixed_ticks, 5);
        assert_eq!(t.dropped_ns(), 95 * MS);
        assert_eq!(t.accumulator_ns(), 400_000);
        assert_eq!(
            t.game_time_ns(),
            t.fixed_tick_index() * MS + t.accumulator_ns() + t.dropped_ns()
        );
    }

    #[test]
    fn alpha_is_leftover_fraction() {
        let mut t = fixed(10 * MS);
        let f = t.advance_ns(15 * MS);
        assert_eq!(f.fixed_ticks, 1);
        assert_eq!(f.alpha, 0.5);
        assert_eq!(Timeline::default().advance(0.1).alpha, 0.0);
    }

    #[test]
    fn deterministic_and_serialisable() {
        let script: Vec<u64> = (0..500u64).map(|i| (i * 7_919 % 40 + 1) * MS).collect();
        let run = |dts: &[u64]| {
            let mut t = fixed(16 * MS);
            t.set_time_scale(1.5);
            let mut out = Vec::new();
            for (i, d) in dts.iter().enumerate() {
                if i == 100 {
                    t.set_paused(true);
                }
                if i == 120 {
                    t.request_step();
                }
                if i == 140 {
                    t.set_paused(false);
                }
                out.push(t.advance_ns(*d));
            }
            (out, t)
        };
        let (a, ta) = run(&script);
        let (b, tb) = run(&script);
        assert_eq!(a, b);
        assert_eq!(ta, tb);

        // Restore mid-run from the serialised state and finish: identical to the straight run.
        let (_, mut half) = run(&script[..250]);
        let text = ron::to_string(&half).expect("serialise");
        let mut restored: Timeline = ron::from_str(&text).expect("deserialise");
        assert_eq!(restored, half);
        for d in &script[250..] {
            assert_eq!(restored.advance_ns(*d), half.advance_ns(*d));
        }
        assert_eq!(restored.game_time_ns(), half.game_time_ns());
    }

    #[test]
    fn scripted_clock_drives_timeline() {
        let mut src = ScriptedClock::new(vec![10 * MS, 20 * MS]);
        let mut t = Timeline::default();
        assert_eq!(t.advance_from(&mut src).real_dt_ns, 10 * MS);
        assert_eq!(t.advance_from(&mut src).real_dt_ns, 20 * MS);
        assert_eq!(
            t.advance_from(&mut src).real_dt_ns,
            20 * MS,
            "repeats the last"
        );
        assert_eq!(ScriptedClock::default().next_dt_ns(), 0);
        assert_eq!(ScriptedClock::constant(MS, 2).next_dt_ns(), MS);
    }

    #[test]
    fn extreme_values_do_not_overflow() {
        let mut t = Timeline::new(TimelineConfig {
            max_dt_ns: u64::MAX,
            time_scale: 1e6,
            fixed_step_ns: Some(1),
            ..TimelineConfig::default()
        });
        for _ in 0..4 {
            let f = t.advance_ns(u64::MAX);
            assert!(f.game_dt.is_finite() && (0.0..1.0).contains(&f.alpha));
            let f = t.advance(f64::MAX);
            assert!(f.game_dt.is_finite());
        }
        assert_eq!(t.real_time_ns(), u64::MAX);
        let mut z = Timeline::new(TimelineConfig {
            fixed_step_ns: Some(0),
            ..TimelineConfig::default()
        });
        assert_eq!(z.advance(0.1).fixed_ticks, 0);
    }

    /// Conservation property over many pseudo-random runs (a fixed-seed generator keeps it
    /// deterministic without a property-testing dependency): game time always equals ticks times
    /// the step plus the leftover plus the dropped time, and alpha stays in `[0, 1)`.
    #[test]
    fn accumulator_conservation_property() {
        let mut seed = 0x9E37_79B9_7F4A_7C15_u64;
        let mut rnd = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for _ in 0..200 {
            let step = rnd() % 50_000_000 + 1;
            let mut t = Timeline::new(TimelineConfig {
                max_dt_ns: rnd() % 1_000_000_000 + 1,
                time_scale: (rnd() % 800) as f64 / 100.0,
                fixed_step_ns: Some(step),
                max_fixed_per_frame: (rnd() % 20) as u32 + 1,
                ..TimelineConfig::default()
            });
            for i in 0..300 {
                match rnd() % 17 {
                    0 => t.set_paused(true),
                    1 => t.set_paused(false),
                    2 => t.request_step(),
                    _ => {}
                }
                let f = t.advance_ns(rnd() % 600_000_000);
                assert!((0.0..1.0).contains(&f.alpha), "frame {i}");
            }
            // A single-step adds one tick and exactly one step of game time, so it conserves too.
            assert_eq!(
                t.game_time_ns(),
                t.fixed_tick_index() * step + t.accumulator_ns() + t.dropped_ns()
            );
        }
    }
}
