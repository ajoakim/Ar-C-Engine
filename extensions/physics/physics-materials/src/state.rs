use crate::surface::Surface;
use engine_sdk::{Material, PbrSurface, Vec3};
use serde::{Deserialize, Serialize};

/// The per-body state of a surface. All fields are `0..=1` except `heat`.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct SurfaceState {
    pub wetness: f64,
    pub wear: f64,
    /// Kelvin above ambient.
    pub heat: f64,
    /// Permanent char (0 to 1), gained while the surface is hotter than its `char_at`.
    pub burnt: f64,
}

/// What acts on a body's surface during one step.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Environment {
    /// Water exposure rate (0 to 1; a puddle is 1).
    pub water: f64,
    /// Heating by the environment, K per second (a hot plate).
    pub heat_rate: f64,
    /// Energy the body dissipated in the step (J): friction, rolling resistance, impacts.
    pub dissipated: f64,
    /// Mass of the body (kg), to turn joules into kelvin.
    pub mass: f64,
    /// Step length (s).
    pub dt: f64,
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn smoothstep(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl SurfaceState {
    /// Advance the state of `surface` by one step under `env`. The rules use only `+ - * /`.
    pub fn step(&mut self, surface: &Surface, env: &Environment) {
        let dt = env.dt;
        let (w, h) = (&surface.wetting, &surface.heat);
        // Wetness fills towards 1 at `absorb * exposure` and dries at `dry_rate`.
        self.wetness +=
            (w.absorb * env.water * (1.0 - self.wetness) - w.dry_rate * self.wetness) * dt;
        self.wetness = self.wetness.clamp(0.0, 1.0);
        // Wear is the dissipated energy, scaled.
        self.wear = (self.wear + surface.wear.rate * env.dissipated).clamp(0.0, 1.0);
        // Heat: the environment, the dissipated energy and cooling (wet surfaces cool faster).
        let capacity = (env.mass * h.specific_heat).max(1.0e-9);
        let cool = h.cool_rate * (1.0 + self.wetness);
        self.heat += env.heat_rate * dt + h.friction_heating * env.dissipated / capacity
            - cool * self.heat * dt;
        self.heat = self.heat.max(0.0);
        if self.heat > h.char_at {
            self.burnt = (self.burnt + h.char_rate * (self.heat - h.char_at) * dt).clamp(0.0, 1.0);
        }
    }
}

/// The look of a surface in a state: what the PBR path is given.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    pub albedo: [f32; 3],
    pub roughness: f32,
    pub metallic: f32,
    pub emissive: [f32; 3],
}

impl Look {
    pub fn of(s: &Surface, st: &SurfaceState) -> Self {
        let (wet, wear, burnt) = (st.wetness as f32, st.wear as f32, st.burnt as f32);
        let glow = smoothstep(s.heat.glow_from, s.heat.glow_full, st.heat) as f32;
        let tint = lerp(1.0, s.wetting.darken, wet)
            * lerp(1.0, s.wear.darken, wear)
            * lerp(1.0, s.heat.char_albedo, burnt);
        let a = &s.appearance;
        Self {
            albedo: [a.albedo[0] * tint, a.albedo[1] * tint, a.albedo[2] * tint],
            roughness: (a.roughness * lerp(1.0, s.wetting.gloss, wet) + s.wear.rough * wear)
                .clamp(0.0, 1.0),
            metallic: a.metallic,
            emissive: [
                s.heat.glow[0] * glow,
                s.heat.glow[1] * glow,
                s.heat.glow[2] * glow,
            ],
        }
    }

    pub fn to_material(&self) -> Material {
        Material {
            base_color: [self.albedo[0], self.albedo[1], self.albedo[2], 1.0],
            roughness: self.roughness,
            metallic: self.metallic,
            emissive: self.emissive,
            ..Material::default()
        }
    }

    pub fn to_pbr(&self) -> PbrSurface {
        PbrSurface {
            albedo: Vec3::from_array(self.albedo),
            roughness: self.roughness,
            metallic: self.metallic,
            ..PbrSurface::default()
        }
    }
}
