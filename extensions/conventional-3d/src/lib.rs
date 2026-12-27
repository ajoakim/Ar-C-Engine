//! Conventional 3D scene extension (meshes, lights, materials, camera controllers).
//!
//! Extension crate (tier 6). Allowed dependencies and layering rules are documented in
//! `docs/architecture/dependency-direction.md`.
//! Engine crates under crates/ must never depend on this crate.

// SdkError conversions are cold-path (consistent with engine-sdk).
#![allow(clippy::result_large_err)]

pub mod asset_sidecar;
mod error;
pub mod fly_camera;
pub mod foliage;
pub mod import;
pub mod instances;
pub mod kit;
pub mod lab;
pub mod lab_assets;
mod lab_bvh;
mod lab_dfg;
pub mod lab_env;
pub mod lab_gpu;
pub mod lab_label;
pub mod lab_live;
pub mod lab_mesh;
pub mod lab_mips;
pub mod lab_sheets;
pub mod loader;
pub mod material_file;
pub mod material_import;
pub mod material_pbr;
pub mod mesh_lod;
pub mod photo_pack;
pub mod procedural;
pub mod scatter;
pub mod scene_builder;
pub mod starter;
pub mod texgen;

pub use error::ImportError;
pub use fly_camera::FlyCamera;
pub use import::{
    AlphaMode, ImportLimits, ImportedMaterial, ImportedMesh, ImportedModel, ImportedNode,
    ImportedTexture, decode_image, import_gltf_path, import_gltf_path_with, import_gltf_slice,
    import_gltf_slice_with,
};
pub use loader::{LoadResult, LoadTicket, ModelAssets, ModelLoader, RegisteredModel};
pub use material_file::{
    MaterialData, MaterialError, MaterialFile, load_material, load_material_named,
};
pub use scene_builder::{SceneBuilder, UploadedModel, upload_model, upload_registered};
