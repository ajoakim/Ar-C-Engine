//! Flight path record and replay (quick task 261127-upl).
//!
//! A recorded path is a plain-text file (no dependencies): a versioned first line, `key=value`
//! header lines (generator, relief, topology, sun), the line `samples`, then one
//! `t,x,y,z,qx,qy,qz,qw` row per frame (sim time in seconds, camera position in metres, camera
//! orientation quaternion). Numbers are written with Rust's shortest round-trip formatting, so
//! reading a written file gives bit-identical samples.
//!
//! Replay advances a fixed step per frame (never the real frame time) and samples the path at
//! that sim time (linear position, spherical orientation), so two replays produce the same
//! camera sequence on any machine.

use std::fmt::Write as _;

use engine_sdk::{DQuat, DVec3, Vec3};

use crate::TopologyKind;

/// First line of every path file.
pub const MAGIC: &str = "arc-flight-path v1";
/// Default replay step (seconds of sim time per frame), the same step as `--bench-stream`.
pub const DEFAULT_REPLAY_STEP: f64 = 1.0 / 30.0;

/// How the sun was set while recording.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SunMode {
    /// Headlight-style sun that follows the camera (free flight).
    Follow,
    /// Fixed light travel direction (scripted flights, `--sun fixed` and `subsolar`).
    Fixed(Vec3),
    /// Day and night cycle (`--sun cycle`): minutes per day; the sun is a function of sim time.
    Cycle { day_minutes: f64 },
    /// Real-time sky (`--sun utc`): UTC start instant (Unix seconds) and sky seconds per sim
    /// second; the sun and the moon are a function of sim time, so replays reproduce them.
    Utc { start_unix: f64, scale: f64 },
}

/// Settings the path was recorded with; the replay uses them as defaults.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PathHeader {
    pub generator: u32,
    pub relief: f64,
    pub topology: TopologyKind,
    pub sun: SunMode,
}

/// One recorded frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PathSample {
    pub t: f64,
    pub pos: DVec3,
    pub rot: DQuat,
}

/// A recorded flight.
#[derive(Clone, Debug, PartialEq)]
pub struct FlightPath {
    pub header: PathHeader,
    pub samples: Vec<PathSample>,
}

/// A path plus the fixed step it is replayed with.
#[derive(Clone, Debug, PartialEq)]
pub struct Replay {
    pub path: FlightPath,
    pub step: f64,
}

impl FlightPath {
    /// Text form of the path.
    #[must_use]
    pub fn to_text(&self) -> String {
        let h = &self.header;
        let mut s = String::new();
        let _ = writeln!(s, "{MAGIC}");
        let _ = writeln!(s, "generator={}", h.generator);
        let _ = writeln!(s, "relief={}", h.relief);
        let _ = writeln!(s, "topology={}", h.topology.name());
        match h.sun {
            SunMode::Follow => {
                let _ = writeln!(s, "sun=follow");
            }
            SunMode::Fixed(v) => {
                let _ = writeln!(s, "sun={},{},{}", v.x, v.y, v.z);
            }
            SunMode::Cycle { day_minutes } => {
                let _ = writeln!(s, "sun=cycle:{day_minutes}");
            }
            SunMode::Utc { start_unix, scale } => {
                let _ = writeln!(s, "sun=utc:{start_unix},{scale}");
            }
        }
        let _ = writeln!(s, "samples");
        for p in &self.samples {
            let _ = writeln!(
                s,
                "{},{},{},{},{},{},{},{}",
                p.t, p.pos.x, p.pos.y, p.pos.z, p.rot.x, p.rot.y, p.rot.z, p.rot.w
            );
        }
        s
    }

    /// Parses the text form.
    ///
    /// # Errors
    /// A message naming the line for a wrong or unsupported version, a missing or malformed
    /// header key, a malformed or non-finite sample, a non-unit quaternion, non-increasing
    /// times, or an empty sample list.
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut lines = text.lines().enumerate();
        match lines.next() {
            Some((_, l)) if l.trim() == MAGIC => {}
            Some((_, l)) if l.trim().starts_with("arc-flight-path") => {
                return Err(format!(
                    "unsupported flight path version `{}` (this build reads `{MAGIC}`)",
                    l.trim()
                ));
            }
            _ => {
                return Err(format!(
                    "not a flight path file (first line must be `{MAGIC}`)"
                ));
            }
        }
        let (mut generator, mut relief, mut topology, mut sun) = (None, None, None, None);
        let mut in_samples = false;
        let mut samples: Vec<PathSample> = Vec::new();
        for (i, raw) in lines {
            let n = i + 1;
            let l = raw.trim();
            if l.is_empty() {
                continue;
            }
            if !in_samples {
                if l == "samples" {
                    in_samples = true;
                    continue;
                }
                let (k, v) = l
                    .split_once('=')
                    .ok_or_else(|| format!("line {n}: expected `key=value`, got `{l}`"))?;
                match k {
                    "generator" => {
                        generator = Some(
                            v.parse::<u32>()
                                .map_err(|_| format!("line {n}: bad generator `{v}`"))?,
                        );
                    }
                    "relief" => {
                        relief = Some(
                            v.parse::<f64>()
                                .ok()
                                .filter(|x| x.is_finite())
                                .ok_or_else(|| format!("line {n}: bad relief `{v}`"))?,
                        );
                    }
                    "topology" => {
                        topology = Some(
                            TopologyKind::parse(v)
                                .ok_or_else(|| format!("line {n}: bad topology `{v}`"))?,
                        );
                    }
                    "sun" => {
                        sun = Some(if v == "follow" {
                            SunMode::Follow
                        } else if let Some(m) = v.strip_prefix("cycle:") {
                            let m = m
                                .parse::<f64>()
                                .ok()
                                .filter(|m| m.is_finite() && *m > 0.0)
                                .ok_or_else(|| format!("line {n}: bad sun `{v}`"))?;
                            SunMode::Cycle { day_minutes: m }
                        } else if let Some(u) = v.strip_prefix("utc:") {
                            let f = floats::<2>(u)
                                .filter(|f| f[1] >= 0.0)
                                .ok_or_else(|| format!("line {n}: bad sun `{v}`"))?;
                            SunMode::Utc {
                                start_unix: f[0],
                                scale: f[1],
                            }
                        } else {
                            let f =
                                floats::<3>(v).ok_or_else(|| format!("line {n}: bad sun `{v}`"))?;
                            SunMode::Fixed(Vec3::new(f[0] as f32, f[1] as f32, f[2] as f32))
                        });
                    }
                    _ => return Err(format!("line {n}: unknown header key `{k}`")),
                }
                continue;
            }
            let f = floats::<8>(l)
                .ok_or_else(|| format!("line {n}: expected 8 finite numbers, got `{l}`"))?;
            let rot = DQuat::from_xyzw(f[4], f[5], f[6], f[7]);
            if (rot.length() - 1.0).abs() > 1e-6 {
                return Err(format!("line {n}: orientation is not a unit quaternion"));
            }
            if samples.last().is_some_and(|p| f[0] <= p.t) {
                return Err(format!("line {n}: sample times must increase"));
            }
            samples.push(PathSample {
                t: f[0],
                pos: DVec3::new(f[1], f[2], f[3]),
                rot,
            });
        }
        if !in_samples {
            return Err("missing `samples` line".into());
        }
        if samples.is_empty() {
            return Err("flight path has no samples".into());
        }
        let missing = |k: &str| format!("missing header key `{k}`");
        Ok(Self {
            header: PathHeader {
                generator: generator.ok_or_else(|| missing("generator"))?,
                relief: relief.ok_or_else(|| missing("relief"))?,
                topology: topology.ok_or_else(|| missing("topology"))?,
                sun: sun.ok_or_else(|| missing("sun"))?,
            },
            samples,
        })
    }

    /// Sim time of the first and last sample.
    #[must_use]
    pub fn time_span(&self) -> (f64, f64) {
        match (self.samples.first(), self.samples.last()) {
            (Some(a), Some(b)) => (a.t, b.t),
            _ => (0.0, 0.0),
        }
    }

    /// Frames a replay with `step` seconds per frame needs to reach the last sample.
    #[must_use]
    pub fn frame_count(&self, step: f64) -> u64 {
        let (a, b) = self.time_span();
        if step > 0.0 && step.is_finite() {
            ((b - a) / step).ceil() as u64 + 1
        } else {
            1
        }
    }

    /// Camera pose at sim time `t`: linear position and slerped orientation between the
    /// neighbouring samples; held at the first and last sample outside the recorded span.
    #[must_use]
    pub fn pose_at(&self, t: f64) -> Option<(DVec3, DQuat)> {
        let first = self.samples.first()?;
        let last = self.samples.last()?;
        if t <= first.t {
            return Some((first.pos, first.rot));
        }
        if t >= last.t {
            return Some((last.pos, last.rot));
        }
        let hi = self.samples.partition_point(|p| p.t <= t);
        let (a, b) = (self.samples[hi - 1], self.samples[hi]);
        let u = (t - a.t) / (b.t - a.t);
        Some((a.pos.lerp(b.pos, u), a.rot.slerp(b.rot, u).normalize()))
    }
}

impl Replay {
    /// Sim time of the 0-based replay `frame` (the sample time it reproduces).
    #[must_use]
    pub fn frame_time(&self, frame: u64) -> f64 {
        self.path.time_span().0 + self.step * frame as f64
    }

    /// Pose for the 0-based replay `frame` and whether it is the last one.
    #[must_use]
    pub fn frame_pose(&self, frame: u64) -> Option<((DVec3, DQuat), bool)> {
        let (t0, t1) = self.path.time_span();
        let t = t0 + self.step * frame as f64;
        Some((self.path.pose_at(t)?, t >= t1))
    }
}

fn floats<const N: usize>(s: &str) -> Option<[f64; N]> {
    let mut out = [0.0; N];
    let mut it = s.split(',');
    for slot in &mut out {
        let v: f64 = it.next()?.trim().parse().ok()?;
        if !v.is_finite() {
            return None;
        }
        *slot = v;
    }
    it.next().is_none().then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path() -> FlightPath {
        let mut samples = Vec::new();
        for i in 0..40 {
            let t = 0.016_666_666_666_666_666 * f64::from(i + 1);
            let a = 0.01 * f64::from(i);
            samples.push(PathSample {
                t,
                pos: DVec3::new(7.0e6 - 1_234.567_891 * f64::from(i), 0.1 * t, -3.3e-7 * t),
                rot: DQuat::from_rotation_y(a) * DQuat::from_rotation_x(0.3 * a),
            });
        }
        FlightPath {
            header: PathHeader {
                generator: 3,
                relief: 2.5,
                topology: TopologyKind::Cube,
                sun: SunMode::Fixed(Vec3::new(-0.3, -0.5, -0.8)),
            },
            samples,
        }
    }

    #[test]
    fn round_trip_is_identical() {
        let p = path();
        assert_eq!(FlightPath::parse(&p.to_text()).expect("parse"), p);
        let mut q = path();
        q.header.sun = SunMode::Follow;
        assert_eq!(FlightPath::parse(&q.to_text()).expect("parse"), q);
        for sun in [
            SunMode::Cycle { day_minutes: 7.5 },
            SunMode::Utc {
                start_unix: 1_795_953_600.25,
                scale: 3600.0,
            },
            SunMode::Utc {
                start_unix: 946_728_000.0,
                scale: 0.0,
            },
        ] {
            q.header.sun = sun;
            assert_eq!(FlightPath::parse(&q.to_text()).expect("parse"), q);
        }
        // Files written before the sky modes existed (`sun=follow`, `sun=x,y,z`) still read.
        let old = path().to_text().replace("sun=-0.3,-0.5,-0.8", "sun=follow");
        assert!(FlightPath::parse(&old).is_ok());
        for bad in ["sun=utc:1,-2", "sun=utc:1", "sun=cycle:0", "sun=cycle:x"] {
            let t = path().to_text().replace("sun=-0.3,-0.5,-0.8", bad);
            assert!(FlightPath::parse(&t).is_err(), "{bad}");
        }
    }

    #[test]
    fn replay_is_deterministic_and_hits_the_samples() {
        let r = Replay {
            path: path(),
            step: DEFAULT_REPLAY_STEP,
        };
        let seq = |r: &Replay| -> Vec<(DVec3, DQuat)> {
            (0..r.path.frame_count(r.step))
                .map(|f| r.frame_pose(f).expect("pose").0)
                .collect()
        };
        assert_eq!(seq(&r), seq(&r.clone()));
        let (p0, q0) = r.frame_pose(0).expect("pose").0;
        assert_eq!((p0, q0), (r.path.samples[0].pos, r.path.samples[0].rot));
        let n = r.path.frame_count(r.step) - 1;
        let (last, done) = r.frame_pose(n).expect("pose");
        assert!(done);
        assert_eq!(last.0, r.path.samples.last().expect("last").pos);
        assert!(!r.frame_pose(0).expect("pose").1);
    }

    #[test]
    fn interpolates_between_samples() {
        let p = path();
        let (a, b) = (p.samples[3], p.samples[4]);
        let (pos, rot) = p.pose_at(0.5 * (a.t + b.t)).expect("pose");
        assert!((pos - 0.5 * (a.pos + b.pos)).length() < 1e-6);
        assert!((rot.length() - 1.0).abs() < 1e-12);
    }

    #[test]
    fn malformed_files_are_rejected_with_a_clear_error() {
        let good = path().to_text();
        let cases: [(String, &str); 8] = [
            (String::new(), "not a flight path"),
            ("hello\n".into(), "not a flight path"),
            (
                good.replacen("v1", "v2", 1),
                "unsupported flight path version",
            ),
            (
                good.replacen("generator=3\n", "", 1),
                "missing header key `generator`",
            ),
            (
                good.replacen("topology=cube", "topology=blob", 1),
                "bad topology",
            ),
            (format!("{good}1,2,3\n"), "expected 8 finite numbers"),
            (
                format!("{good}99,NaN,0,0,0,0,0,1\n"),
                "expected 8 finite numbers",
            ),
            (format!("{good}99,0,0,0,0,0,0,2\n"), "unit quaternion"),
        ];
        for (text, want) in cases {
            let e = FlightPath::parse(&text).expect_err(want);
            assert!(e.contains(want), "`{e}` should contain `{want}`");
        }
        let header_only = good.split("samples").next().expect("header").to_string();
        assert!(FlightPath::parse(&format!("{header_only}samples\n")).is_err());
        let dup = format!("{good}0.01,0,0,0,0,0,0,1\n");
        assert!(
            FlightPath::parse(&dup)
                .expect_err("order")
                .contains("increase")
        );
    }
}
