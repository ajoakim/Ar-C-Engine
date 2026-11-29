//! Offline bake tool for dataset-backed planets (ADR-0021, plan 14-01).
//!
//! Reads geographic (latitude/longitude) rasters, reprojects them onto the cube-face tile pyramid
//! of `planetary-dataset` and writes the pyramid. Latitude and longitude, and therefore
//! trigonometry, exist only in this crate: its output is quantised int16 data pinned by checksums,
//! and the runtime never recomputes it (ADR-0008, ADR-0021 decision 1).
//!
//! Downloads are never started implicitly: [`fetch`] needs an explicit `--download` and shells out
//! to the system `curl`; tests only build the command line.

pub mod bake;
pub mod catalog;
pub mod colour_bake;
pub mod error;
pub mod fetch;
pub mod hash;
pub mod raster;
pub mod reproject;
pub mod sparsify;
pub mod verify;
pub mod water_bake;

pub use error::BakeError;
