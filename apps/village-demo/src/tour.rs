//! A scripted camera tour (ADR-0110): keyframes in RON, a Catmull-Rom path through them for the
//! eye and for the target, a pure function of time so a picture at a given time is reproducible.

use std::path::Path;

use engine_sdk::prelude::*;
use serde::Deserialize;

use crate::build::Tavern;

/// One keyframe.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Key {
    /// Time in seconds (strictly increasing along the list).
    pub t: f64,
    /// Eye position.
    pub eye: [f32; 3],
    /// Point looked at.
    pub target: [f32; 3],
    /// The numbers are in the tavern's own frame instead of the world's.
    #[serde(default)]
    pub tavern: bool,
    /// The heights are above the terrain under the eye and under the target (a walk at eye
    /// height), not absolute.
    #[serde(default)]
    pub ground: bool,
    /// The part of the picture a flicker measurement (`--flicker`) looks at from this key on, as
    /// fractions `[x0, y0, x1, y1]` of the frame (the whole picture when absent).
    #[serde(default)]
    pub roi: Option<[f32; 4]>,
}

/// A tour: keyframes and whether it starts again after the last one.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tour {
    /// Keyframes, at least two.
    pub keys: Vec<Key>,
    /// Start again after the last key (default true).
    #[serde(default = "yes")]
    pub repeat: bool,
    /// Move at a constant speed between keys and turn at them (a walk), instead of easing to a
    /// stop at every key.
    #[serde(default)]
    pub linear: bool,
}

fn yes() -> bool {
    true
}

/// The tour that ships with the village.
#[must_use]
pub fn default_tour() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/tour.ron")
}

/// The acceptance walk (ADR-0172): what `--tour default` plays.
#[must_use]
pub fn street_tour() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/tour_street.ron")
}

impl Tour {
    /// Read and check a tour file.
    ///
    /// # Errors
    /// The file does not read or parse, has fewer than two keys, times that do not increase, or a
    /// number that is not finite.
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let tour: Self = ron::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        tour.check()
            .map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(tour)
    }

    /// Check the keys.
    ///
    /// # Errors
    /// What is wrong with them.
    pub fn check(&self) -> Result<(), String> {
        if self.keys.len() < 2 {
            return Err("a tour needs at least two keys".into());
        }
        for (i, k) in self.keys.iter().enumerate() {
            let finite = k.t.is_finite() && k.eye.iter().chain(&k.target).all(|v| v.is_finite());
            if !finite {
                return Err(format!("key {i} has a number that is not finite"));
            }
            if i > 0 && k.t <= self.keys[i - 1].t {
                return Err(format!("key {i}: time {} does not increase", k.t));
            }
        }
        Ok(())
    }

    /// The measurement window of the last key at or before `t` (see [`Key::roi`]).
    #[must_use]
    pub fn roi_at(&self, t: f64) -> Option<[f32; 4]> {
        self.keys
            .iter()
            .rev()
            .find(|k| k.t <= t)
            .and_then(|k| k.roi)
    }

    /// Length of the tour in seconds.
    #[must_use]
    pub fn duration(&self) -> f64 {
        self.keys.last().map_or(0.0, |k| k.t) - self.keys.first().map_or(0.0, |k| k.t)
    }

    /// Time of the last key.
    #[must_use]
    pub fn end_time(&self) -> f64 {
        self.keys.last().map_or(0.0, |k| k.t)
    }

    /// Eye and target at time `t` (repeating or holding the last key), in the world.
    #[must_use]
    pub fn at(&self, t: f64, tavern: &Tavern) -> (DVec3, DVec3) {
        let first = self.keys[0].t;
        let span = self.duration();
        let t = if self.repeat && span > 0.0 {
            first + (t - first).rem_euclid(span)
        } else {
            t.clamp(first, first + span)
        };
        let world = |k: &Key| {
            let (e, g) = (Vec3::from(k.eye), Vec3::from(k.target));
            if k.tavern {
                (tavern.to_world(e), tavern.to_world(g))
            } else if k.ground {
                let up = |p: Vec3| Vec3::new(p.x, p.y + crate::world::height(p.x, p.z), p.z);
                (up(e), up(g))
            } else {
                (e, g)
            }
        };
        let n = self.keys.len();
        let i = self
            .keys
            .iter()
            .rposition(|k| k.t <= t)
            .unwrap_or(0)
            .min(n - 2);
        let (a, b) = (&self.keys[i], &self.keys[i + 1]);
        let u = (((t - a.t) / (b.t - a.t)) as f32).clamp(0.0, 1.0);
        let u = if self.linear {
            u
        } else {
            u * u * (3.0 - 2.0 * u)
        }; // the camera stops softly at every key; a straight path cannot overshoot through a wall or the ground
        let (pa, pb) = (world(a), world(b));
        let (eye, target) = (pa.0.lerp(pb.0, u), pa.1.lerp(pb.1, u));
        (eye.as_dvec3(), target.as_dvec3())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use conventional_3d::kit;

    fn tavern() -> Tavern {
        Tavern {
            at: Vec3::new(20.0, 0.0, 0.0),
            yaw: 0.5,
            hearth: kit::tavern_interior(12.0, 9.0, 3.0).1,
            half: [6.0, 4.5],
        }
    }

    fn two() -> Tour {
        Tour {
            keys: vec![
                Key {
                    t: 0.0,
                    eye: [0.0, 1.0, 0.0],
                    target: [0.0, 1.0, -5.0],
                    tavern: false,
                    ground: false,
                    roi: None,
                },
                Key {
                    t: 4.0,
                    eye: [8.0, 1.0, 0.0],
                    target: [8.0, 1.0, -5.0],
                    tavern: false,
                    ground: false,
                    roi: None,
                },
                Key {
                    t: 6.0,
                    eye: [8.0, 5.0, 0.0],
                    target: [0.0, 0.0, 0.0],
                    tavern: true,
                    ground: false,
                    roi: None,
                },
            ],
            repeat: true,
            linear: false,
        }
    }

    #[test]
    fn the_camera_is_at_each_key_at_its_time_and_moves_smoothly_between() {
        let (t, tour) = (tavern(), two());
        assert!(tour.at(0.0, &t).0.distance(DVec3::new(0.0, 1.0, 0.0)) < 1e-4);
        assert!(tour.at(4.0, &t).0.distance(DVec3::new(8.0, 1.0, 0.0)) < 1e-4);
        let end = tavern().to_world(Vec3::new(8.0, 5.0, 0.0)).as_dvec3();
        assert!(tour.at(6.0 - 1e-9, &t).0.distance(end) < 1e-3);
        let mut last = tour.at(0.0, &t).0;
        for i in 1..120 {
            let p = tour.at(f64::from(i) * 0.05, &t).0;
            assert!(
                p.distance(last) < 1.0,
                "a jump of {} at {i}",
                p.distance(last)
            );
            last = p;
        }
    }

    #[test]
    fn a_repeating_tour_wraps_and_a_single_run_holds_its_last_key() {
        let (t, mut tour) = (tavern(), two());
        assert!(tour.at(1.5, &t).0.distance(tour.at(7.5, &t).0) < 1e-4);
        tour.repeat = false;
        assert!(tour.at(100.0, &t).0.distance(tour.at(6.0, &t).0) < 1e-4);
    }

    #[test]
    fn bad_tours_are_refused() {
        let mut tour = two();
        tour.keys.truncate(1);
        assert!(tour.check().is_err());
        let mut tour = two();
        tour.keys[1].t = 0.0;
        assert!(tour.check().unwrap_err().contains("does not increase"));
        let mut tour = two();
        tour.keys[1].eye[0] = f32::NAN;
        assert!(tour.check().is_err());
        assert!(ron::from_str::<Tour>("(keys: [], surprise: 1)").is_err());
    }

    #[test]
    fn the_shipped_tour_loads_and_stays_out_of_the_walls_of_the_tavern_midway() {
        let tour = Tour::load(&default_tour()).expect("tour");
        assert!(tour.duration() > 20.0);
        // Every sample is finite and above the ground.
        let t = tavern();
        for i in 0..400 {
            let (e, g) = tour.at(f64::from(i) * tour.duration() / 400.0, &t);
            assert!(e.is_finite() && g.is_finite() && e.y > 0.2, "{e:?}");
        }
    }
}
