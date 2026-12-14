use crate::MaterialError;
use crate::state::{Look, SurfaceState};
use engine_sdk::Material;
use physics_core::{MaterialTable, PairEntry, PairProps};
use serde::{Deserialize, Serialize};

/// What a surface looks like when clean, dry and cold (linear colour).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Appearance {
    pub albedo: [f32; 3],
    pub roughness: f32,
    #[serde(default)]
    pub metallic: f32,
}

/// Contact behaviour of the surface (one side of a pair).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Contact {
    /// Kinetic friction coefficient.
    pub friction: f64,
    pub static_friction: f64,
    pub restitution: f64,
    /// Restitution at high speed; the same as `restitution` when absent.
    pub restitution_fast: Option<f64>,
    pub restitution_speed: f64,
    /// Rolling resistance (a soft surface has a larger one; the pair takes the larger).
    pub rolling_resistance: f64,
    pub spin_friction: f64,
}

impl Default for Contact {
    fn default() -> Self {
        Self {
            friction: 0.5,
            static_friction: 0.6,
            restitution: 0.3,
            restitution_fast: None,
            restitution_speed: 1.0,
            rolling_resistance: 0.0,
            spin_friction: 0.0,
        }
    }
}

/// How the surface takes up and loses water, and what that does.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Wetting {
    /// 1 per second times the exposure fills a dry surface at that rate; 0 is waterproof.
    pub absorb: f64,
    /// Fraction of the wetness lost per second.
    pub dry_rate: f64,
    /// Friction multiplier when fully wet.
    pub grip: f64,
    /// Albedo multiplier when fully wet (wet things are darker).
    pub darken: f32,
    /// Roughness multiplier when fully wet (wet things are glossier).
    pub gloss: f32,
}

impl Default for Wetting {
    fn default() -> Self {
        Self {
            absorb: 0.0,
            dry_rate: 0.1,
            grip: 1.0,
            darken: 1.0,
            gloss: 1.0,
        }
    }
}

/// Wear from sliding and impact: energy the body lost while it touched things.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Wear {
    /// Wear (0 to 1) gained per joule dissipated.
    pub rate: f64,
    /// Friction multiplier when fully worn (polish makes it lower, roughening higher).
    pub grip: f64,
    /// Roughness added when fully worn.
    pub rough: f32,
    /// Albedo multiplier when fully worn.
    pub darken: f32,
}

impl Default for Wear {
    fn default() -> Self {
        Self {
            rate: 0.0,
            grip: 1.0,
            rough: 0.0,
            darken: 1.0,
        }
    }
}

/// Heat: temperature above ambient (K), glow and permanent char.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Heat {
    /// J / (kg K).
    pub specific_heat: f64,
    /// Fraction of the dissipated energy that heats this body, times a game scale (a pool ball
    /// loses well under a joule, a visible glow needs the scale; ADR-0091).
    pub friction_heating: f64,
    /// Fraction of the temperature lost per second.
    pub cool_rate: f64,
    /// Above this the surface chars (K above ambient).
    pub char_at: f64,
    /// Char gained per second per kelvin above `char_at`, up to 1.
    pub char_rate: f64,
    /// Albedo multiplier when fully charred.
    pub char_albedo: f32,
    /// Friction multiplier when fully charred.
    pub char_grip: f64,
    /// Glow starts and is full at these temperatures (K above ambient).
    pub glow_from: f64,
    pub glow_full: f64,
    /// Linear emitted colour at full glow.
    pub glow: [f32; 3],
}

impl Default for Heat {
    fn default() -> Self {
        Self {
            specific_heat: 1000.0,
            friction_heating: 0.5,
            cool_rate: 0.05,
            char_at: 1.0e9,
            char_rate: 0.0,
            char_albedo: 1.0,
            char_grip: 1.0,
            glow_from: 1.0e9,
            glow_full: 2.0e9,
            glow: [0.0; 3],
        }
    }
}

/// A surface that splits into shards under an impact (ADR-0092).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Breakable {
    /// Impact impulse (N s) that breaks a body of this surface.
    pub threshold: f64,
    /// Boxes split into this grid of equal boxes (a sphere always into its eight octants).
    #[serde(default = "grid")]
    pub grid: [u32; 3],
    /// Bodies whose smallest half size is below this (m) do not break again.
    #[serde(default = "min_size")]
    pub min_size: f64,
    /// Outward speed given to the shards per unit of impact impulse per kilogram (m/s per N s/kg).
    #[serde(default = "kick")]
    pub kick: f64,
    /// Largest outward speed (m/s).
    #[serde(default = "kick_max")]
    pub kick_max: f64,
}

fn grid() -> [u32; 3] {
    [2, 2, 2]
}
fn min_size() -> f64 {
    0.02
}
fn kick() -> f64 {
    0.1
}
fn kick_max() -> f64 {
    3.0
}

/// One material: its contact table row, look, density and behaviours.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Surface {
    pub name: String,
    /// kg / m^3.
    #[serde(default = "density")]
    pub density: f64,
    pub appearance: Appearance,
    #[serde(default)]
    pub contact: Contact,
    #[serde(default)]
    pub wetting: Wetting,
    #[serde(default)]
    pub wear: Wear,
    #[serde(default)]
    pub heat: Heat,
    #[serde(default)]
    pub breakable: Option<Breakable>,
}

fn density() -> f64 {
    1000.0
}

/// An explicit pair that replaces the combination rule.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PairOverride {
    pub a: String,
    pub b: String,
    pub props: PairProps,
}

/// The surface library of a scene: what the physics table and the render materials come from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SurfaceLibrary {
    pub surfaces: Vec<Surface>,
    #[serde(default)]
    pub pairs: Vec<PairOverride>,
}

impl Surface {
    /// Appearance of this surface in `state`: the same state that sets `grip`.
    pub fn look(&self, st: &SurfaceState) -> Look {
        Look::of(self, st)
    }

    /// Friction multiplier of this surface in `state` (`World::set_grip`).
    pub fn grip(&self, st: &SurfaceState) -> f64 {
        let lerp = |a: f64, b: f64, t: f64| a + (b - a) * t;
        lerp(1.0, self.wetting.grip, st.wetness)
            * lerp(1.0, self.wear.grip, st.wear)
            * lerp(1.0, self.heat.char_grip, st.burnt)
    }

    /// The render material of this surface in `state`.
    pub fn material(&self, st: &SurfaceState) -> Material {
        self.look(st).to_material()
    }
}

/// Combination of two surfaces' contact rows: geometric mean of the frictions, the smaller
/// restitution, the larger rolling and spin resistance (the softer surface rules).
fn combine(a: &Contact, b: &Contact) -> PairProps {
    let kin = (a.friction * b.friction).sqrt();
    let stat = (a.static_friction * b.static_friction).sqrt().max(kin);
    let (ea, eb) = (a.restitution, b.restitution);
    let (fa, fb) = (
        a.restitution_fast.unwrap_or(ea),
        b.restitution_fast.unwrap_or(eb),
    );
    PairProps {
        static_friction: stat,
        kinetic_friction: kin,
        restitution: ea.min(eb),
        restitution_fast: fa.min(fb),
        restitution_speed: a.restitution_speed.min(b.restitution_speed),
        rolling_resistance: a.rolling_resistance.max(b.rolling_resistance),
        spin_friction: a.spin_friction.max(b.spin_friction),
    }
}

impl SurfaceLibrary {
    /// # Errors
    /// Text that is not a library, a repeated or empty name, an unknown name in a pair, or a
    /// number outside its range.
    pub fn from_ron(text: &str) -> Result<Self, MaterialError> {
        let lib: Self = ron::from_str(text).map_err(|e| MaterialError::Ron(e.to_string()))?;
        lib.validate()?;
        Ok(lib)
    }

    pub fn to_ron(&self) -> String {
        ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default()).unwrap_or_default()
    }

    pub fn index(&self, name: &str) -> Option<usize> {
        self.surfaces.iter().position(|s| s.name == name)
    }

    fn validate(&self) -> Result<(), MaterialError> {
        let bad = |m: String| Err(MaterialError::Invalid(m));
        if self.surfaces.is_empty() {
            return bad("no surfaces".into());
        }
        for (i, s) in self.surfaces.iter().enumerate() {
            if s.name.is_empty() || self.surfaces[..i].iter().any(|o| o.name == s.name) {
                return bad(format!("surface name `{}` is empty or repeated", s.name));
            }
            let unit = |x: f64| (0.0..=1.0).contains(&x);
            let c = &s.contact;
            let ok = s.density.is_finite()
                && s.density > 0.0
                && c.friction >= 0.0
                && c.static_friction >= 0.0
                && unit(c.restitution)
                && c.restitution_fast.is_none_or(unit)
                && c.restitution_speed > 0.0
                && c.rolling_resistance >= 0.0
                && c.spin_friction >= 0.0
                && s.appearance.albedo.iter().all(|v| (0.0..=1.0).contains(v))
                && (0.0..=1.0).contains(&s.appearance.roughness)
                && (0.0..=1.0).contains(&s.appearance.metallic)
                && s.wetting.grip >= 0.0
                && s.wear.grip >= 0.0
                && s.heat.specific_heat > 0.0
                && s.heat.char_grip >= 0.0;
            if !ok {
                return bad(format!("surface `{}` has a value out of range", s.name));
            }
            if let Some(b) = &s.breakable
                && !(b.threshold > 0.0
                    && b.grid.iter().all(|g| (1..=4).contains(g))
                    && b.min_size > 0.0
                    && b.kick >= 0.0
                    && b.kick_max >= 0.0)
            {
                return bad(format!(
                    "surface `{}` has an invalid breakable block",
                    s.name
                ));
            }
        }
        for p in &self.pairs {
            if self.index(&p.a).is_none() || self.index(&p.b).is_none() {
                return bad(format!("pair ({}, {}) names an unknown surface", p.a, p.b));
            }
        }
        Ok(())
    }

    /// The physics table: every pair combined from the two surfaces' rows, replaced by an
    /// explicit pair where the file lists one. The surface index is the `MaterialId`.
    pub fn physics_table(&self) -> MaterialTable {
        let mut t = MaterialTable {
            materials: self.surfaces.iter().map(|s| s.name.clone()).collect(),
            ..MaterialTable::default()
        };
        for (i, a) in self.surfaces.iter().enumerate() {
            for b in &self.surfaces[i..] {
                let explicit = self
                    .pairs
                    .iter()
                    .find(|p| (p.a == a.name && p.b == b.name) || (p.a == b.name && p.b == a.name));
                t.pairs.push(PairEntry {
                    a: a.name.clone(),
                    b: b.name.clone(),
                    props: explicit.map_or_else(|| combine(&a.contact, &b.contact), |p| p.props),
                });
            }
        }
        t
    }

    /// Mass (kg) of a body of `shape` made of surface `i`: density times volume.
    pub fn mass(&self, i: usize, shape: &physics_core::Shape) -> Option<f64> {
        let volume = match shape {
            physics_core::Shape::Sphere { radius } => {
                4.0 / 3.0 * std::f64::consts::PI * radius * radius * radius
            }
            physics_core::Shape::Box { half_extents: h } => 8.0 * h.x * h.y * h.z,
            physics_core::Shape::Plane => return None,
        };
        self.surfaces.get(i).map(|s| s.density * volume)
    }

    /// The render material of surface `i` in `state`.
    pub fn material(&self, i: usize, st: &SurfaceState) -> Option<Material> {
        self.surfaces.get(i).map(|s| s.material(st))
    }

    /// The starter library: felt, rubber, wood, steel, ice, mud, glass and ceramic.
    pub fn starter() -> Self {
        Self::from_ron(include_str!("../assets/surfaces.ron"))
            .expect("the bundled surface file is valid (a test loads it)")
    }
}
