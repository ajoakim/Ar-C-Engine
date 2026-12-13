#![allow(dead_code)]
//! Seeded generator for property-style tests (no extra dependency; splitmix64).

use physics_core::{DQuat, DVec3, Pose, Shape};

pub struct Rng(pub u64);

impl Rng {
    pub fn u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    pub fn f(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (self.u64() >> 11) as f64 / (1u64 << 53) as f64 * (hi - lo)
    }
    pub fn vec(&mut self, lo: f64, hi: f64) -> DVec3 {
        DVec3::new(self.f(lo, hi), self.f(lo, hi), self.f(lo, hi))
    }
    pub fn unit(&mut self) -> DVec3 {
        loop {
            let v = self.vec(-1.0, 1.0);
            if v.length_squared() > 1e-3 && v.length_squared() <= 1.0 {
                return v.normalize();
            }
        }
    }
    pub fn quat(&mut self) -> DQuat {
        loop {
            let q = DQuat::from_xyzw(
                self.f(-1.0, 1.0),
                self.f(-1.0, 1.0),
                self.f(-1.0, 1.0),
                self.f(-1.0, 1.0),
            );
            if q.length_squared() > 1e-3 {
                return q.normalize();
            }
        }
    }
    pub fn shape(&mut self) -> Shape {
        match self.u64() % 3 {
            0 => Shape::Sphere {
                radius: self.f(0.2, 1.0),
            },
            1 => Shape::Box {
                half_extents: self.vec(0.2, 1.0),
            },
            _ => Shape::Plane,
        }
    }
    pub fn pose(&mut self, spread: f64) -> Pose {
        Pose::new(self.vec(-spread, spread), self.quat())
    }
}
