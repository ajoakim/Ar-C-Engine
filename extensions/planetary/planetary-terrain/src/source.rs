//! Worker-side cell producer (v4 cell payloads), generic over the topology.

use std::sync::Arc;

use engine_sdk::CancelToken;
use engine_sdk::streaming::StreamSource;
use planetary_core::lod::LodModel;
use planetary_core::{
    CELL_HEADER_LEN, CELL_VERTEX_BYTES, PlanetTerrain, Topology, encode_cell_payload,
};

use crate::key::CellKey;

/// Estimated payload size for a cell with `max_vertex_count` vertices.
#[must_use]
pub fn cell_payload_estimate(max_vertex_count: u32) -> u64 {
    (CELL_HEADER_LEN + max_vertex_count as usize * CELL_VERTEX_BYTES) as u64
}

/// Like [`cell_payload_estimate`] for a terrain with per-vertex colour (v6 payload, 16 more bytes
/// per vertex: colours, geomorph colours and the relief character).
#[must_use]
pub fn cell_payload_estimate_coloured(max_vertex_count: u32) -> u64 {
    cell_payload_estimate(max_vertex_count) + u64::from(max_vertex_count) * 16
}

/// Builds cell meshes on worker threads and encodes them as validated v4 (palette) or v5 (colour)
/// payloads.
pub struct CellSource<T: Topology> {
    topo: Arc<T>,
    terrain: Arc<PlanetTerrain>,
    model: LodModel,
    debug_cells: bool,
    estimate: u64,
}

impl<T: Topology> CellSource<T> {
    /// `max_vertex_count` is the largest vertex count over the topology's vertex classes.
    #[must_use]
    pub fn new(
        topo: Arc<T>,
        terrain: Arc<PlanetTerrain>,
        model: LodModel,
        debug_cells: bool,
        max_vertex_count: u32,
    ) -> Self {
        let estimate = if terrain.has_colour() {
            cell_payload_estimate_coloured(max_vertex_count)
        } else {
            cell_payload_estimate(max_vertex_count)
        };
        Self {
            topo,
            terrain,
            model,
            debug_cells,
            estimate,
        }
    }
}

impl<T: Topology> StreamSource<CellKey<T>> for CellSource<T> {
    fn estimate_bytes(&self, _key: &CellKey<T>) -> u64 {
        self.estimate
    }

    fn produce(&self, key: &CellKey<T>, cancel: &CancelToken) -> Option<Vec<u8>> {
        if cancel.is_cancelled() {
            return None;
        }
        self.topo
            .build_mesh(
                key.cell,
                &self.terrain,
                &self.model,
                self.debug_cells,
                &|| cancel.is_cancelled(),
            )
            .map(|m| encode_cell_payload(&m))
    }
}
