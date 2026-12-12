# 43-01 Summary

Shipped: `engine_world::{save_scene, load_scene, EntityMeta, Prop, SceneError, SCENE_VERSION, MAX_SCENE_BYTES}`, `FrameId::index`, `FrameRegistry::frame_at`, ADR-0058, docs.

Partial by design: no file helpers, no asset resolution on load, frames by registration index, no component data beyond plain properties, no format migration (version 1 only).
