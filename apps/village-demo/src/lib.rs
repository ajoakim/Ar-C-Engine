//! A small German village at dusk, the demonstration scene of the general-purpose engine
//! (ADR-0105 to ADR-0111): a building kit that emits meshes, a layout, a dusk sky with lights from
//! windows and a hearth, material states (wet, snow, char), tavern physics driven by scripts,
//! animated props and a scripted camera tour.
#![allow(clippy::result_large_err)]

pub mod anim;
pub mod bench;
pub mod bounce;
pub mod build;
pub mod flicker;
pub mod headless;
pub mod look;
pub mod modelview;
pub mod physics;
pub mod qa;
pub mod scene;
pub mod sky;
pub mod tour;
pub mod trace;
pub mod world;

pub use scene::{Options, Village};
