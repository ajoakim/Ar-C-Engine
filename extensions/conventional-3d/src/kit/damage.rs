//! Plaster loss (R18, village redesign WP2): where a wall has lost its render and what shows
//! beneath. WP2 owns this file; WP1 reads [`Patch`] to bake the small ones as a height step, WP2 cuts
//! the large ones as holes of a two-layer wall (`MeshBuilder::extrude_with_holes`). Both read the
//! same patches, so the geometry and the texture agree.

/// What shows where the plaster is gone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Substrate {
    /// Lath and daub (`Surface::Daub` with `Surface::Lath`).
    LathDaub,
    /// Fired brick (`Surface::Brick`).
    Brick,
    /// Rubble stone (`Surface::RubbleFill`).
    Rubble,
}

/// One patch of lost plaster.
#[derive(Debug, Clone, PartialEq)]
pub struct Patch {
    /// Ragged outline in wall metres (x along the wall from its left edge, y up from the ground),
    /// counter-clockwise, 12 to 30 vertices.
    pub outline: Vec<[f32; 2]>,
    /// What is exposed.
    pub substrate: Substrate,
}

/// The patches of a wall `wall_w` by `wall_h` metres, deterministic in `seed`: at most one big patch
/// per 5 m of frontage (R21). No patches until WP2.
#[must_use]
pub fn patches(_seed: u32, _wall_w: f32, _wall_h: f32) -> Vec<Patch> {
    Vec::new()
}
