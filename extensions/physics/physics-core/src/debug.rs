use engine_math::{DQuat, DVec3};
use serde::{Deserialize, Serialize};

/// 8-bit sRGB colour.
pub type Rgb = [u8; 3];

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DebugLine {
    pub a: DVec3,
    pub b: DVec3,
    pub color: Rgb,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DebugSphere {
    pub center: DVec3,
    pub radius: f64,
    pub color: Rgb,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DebugBox {
    pub center: DVec3,
    pub orientation: DQuat,
    pub half_extents: DVec3,
    pub color: Rgb,
}

/// An infinite plane; solid below it (`-normal` side).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DebugPlane {
    pub point: DVec3,
    pub normal: DVec3,
    pub color: Rgb,
}

/// A contact point with its normal (a short line from `position` along `normal` is drawn).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DebugPoint {
    pub position: DVec3,
    pub normal: DVec3,
    pub color: Rgb,
}

/// What a world looks like, as data: the only output of `physics-core` for a renderer.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DebugDraw {
    pub lines: Vec<DebugLine>,
    pub spheres: Vec<DebugSphere>,
    pub boxes: Vec<DebugBox>,
    pub planes: Vec<DebugPlane>,
    pub points: Vec<DebugPoint>,
}

pub const DYNAMIC_COLOR: Rgb = [230, 80, 60];
pub const CONTACT_COLOR: Rgb = [250, 220, 40];
pub const STATIC_COLOR: Rgb = [95, 105, 160];
