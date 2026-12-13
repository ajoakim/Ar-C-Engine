//! Per-material-pair surface properties (friction, restitution, rolling and spin resistance).
//!
//! A `MaterialTable` names the materials and lists the pairs that differ from `default`; it loads
//! from RON (`MaterialTable::from_ron`). Lookup is symmetric and a linear scan (tables are small).

use crate::PhysicsError;
use serde::{Deserialize, Serialize};

/// Index of a material in its `MaterialTable`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct MaterialId(pub u16);

/// Contact properties of one material pair.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PairProps {
    /// Coulomb coefficient while the contact point sticks.
    pub static_friction: f64,
    /// Coulomb coefficient while it slips.
    pub kinetic_friction: f64,
    /// Restitution at zero impact speed.
    pub restitution: f64,
    /// Restitution at very high impact speed (equal to `restitution` for a constant one).
    pub restitution_fast: f64,
    /// Impact speed (m/s) at which restitution is half way between the two.
    pub restitution_speed: f64,
    /// Rolling resistance: offset of the normal force as a fraction of the sphere radius.
    pub rolling_resistance: f64,
    /// Torsional resistance (spin about the contact normal): lever as a fraction of the radius.
    pub spin_friction: f64,
}

impl Default for PairProps {
    fn default() -> Self {
        Self {
            static_friction: 0.6,
            kinetic_friction: 0.5,
            restitution: 0.3,
            restitution_fast: 0.3,
            restitution_speed: 1.0,
            rolling_resistance: 0.0,
            spin_friction: 0.0,
        }
    }
}

impl PairProps {
    /// Restitution for an approach speed `speed >= 0`: `e_fast + (e0 - e_fast) s / (s + speed)`.
    pub fn restitution_at(&self, speed: f64) -> f64 {
        let s = self.restitution_speed;
        self.restitution_fast + (self.restitution - self.restitution_fast) * s / (s + speed)
    }

    fn validate(&self, what: &str) -> Result<(), PhysicsError> {
        let ok = |x: f64| x.is_finite() && x >= 0.0;
        let unit = |x: f64| x.is_finite() && (0.0..=1.0).contains(&x);
        let good = ok(self.kinetic_friction)
            && ok(self.static_friction)
            && self.static_friction >= self.kinetic_friction
            && unit(self.restitution)
            && unit(self.restitution_fast)
            && self.restitution_speed.is_finite()
            && self.restitution_speed > 0.0
            && ok(self.rolling_resistance)
            && ok(self.spin_friction);
        if good {
            Ok(())
        } else {
            Err(PhysicsError::Material(format!(
                "{what}: friction >= 0 with static >= kinetic, restitution in [0, 1], speed > 0"
            )))
        }
    }
}

/// Properties of the pair `(a, b)`; order does not matter.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PairEntry {
    pub a: String,
    pub b: String,
    pub props: PairProps,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MaterialTable {
    /// Material names; the index is the `MaterialId`.
    pub materials: Vec<String>,
    /// Used for every pair that has no entry.
    pub default: PairProps,
    pub pairs: Vec<PairEntry>,
}

impl Default for MaterialTable {
    fn default() -> Self {
        Self {
            materials: vec!["default".to_owned()],
            default: PairProps::default(),
            pairs: Vec::new(),
        }
    }
}

/// A validated table with ids resolved: `(low id, high id, props)`.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct ResolvedPairs(Vec<(u16, u16, PairProps)>, PairProps);

impl ResolvedPairs {
    pub(crate) fn get(&self, a: MaterialId, b: MaterialId) -> PairProps {
        let (lo, hi) = (a.0.min(b.0), a.0.max(b.0));
        self.0
            .iter()
            .find(|e| e.0 == lo && e.1 == hi)
            .map_or(self.1, |e| e.2)
    }
}

impl MaterialTable {
    pub fn from_ron(text: &str) -> Result<Self, PhysicsError> {
        let t: Self = ron::from_str(text).map_err(|e| PhysicsError::Material(e.to_string()))?;
        t.resolve()?;
        Ok(t)
    }

    pub fn id(&self, name: &str) -> Option<MaterialId> {
        let i = self.materials.iter().position(|m| m == name)?;
        u16::try_from(i).ok().map(MaterialId)
    }

    pub fn len(&self) -> usize {
        self.materials.len()
    }

    pub fn is_empty(&self) -> bool {
        self.materials.is_empty()
    }

    /// Properties of a pair (the default for pairs without an entry).
    pub fn pair(&self, a: MaterialId, b: MaterialId) -> PairProps {
        self.resolve().map_or(self.default, |r| r.get(a, b))
    }

    pub(crate) fn resolve(&self) -> Result<ResolvedPairs, PhysicsError> {
        let bad = |m: String| Err(PhysicsError::Material(m));
        if self.materials.is_empty() || self.materials.len() > usize::from(u16::MAX) {
            return bad("between 1 and 65535 materials".to_owned());
        }
        for (i, m) in self.materials.iter().enumerate() {
            if m.is_empty() || self.materials[..i].contains(m) {
                return bad(format!("material name `{m}` is empty or repeated"));
            }
        }
        self.default.validate("default")?;
        let mut out: Vec<(u16, u16, PairProps)> = Vec::new();
        for e in &self.pairs {
            let (Some(a), Some(b)) = (self.id(&e.a), self.id(&e.b)) else {
                return bad(format!("pair ({}, {}) names an unknown material", e.a, e.b));
            };
            let (lo, hi) = (a.0.min(b.0), a.0.max(b.0));
            if out.iter().any(|o| o.0 == lo && o.1 == hi) {
                return bad(format!("pair ({}, {}) is listed twice", e.a, e.b));
            }
            e.props.validate(&format!("pair ({}, {})", e.a, e.b))?;
            out.push((lo, hi, e.props));
        }
        Ok(ResolvedPairs(out, self.default))
    }
}
