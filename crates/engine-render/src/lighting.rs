//! The per-frame lighting hand-off of the Phase 26 features (clusters, local light shadows,
//! ambient occlusion, probe ambient). One value per frame through
//! [`RenderBackend::set_lighting`](crate::RenderBackend::set_lighting); every part is `None` by
//! default, which is exactly the frame without the feature.

use crate::cluster::ClusterFrame;

/// What the backend needs for the Phase 26 lighting features of one frame.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LightingFrame {
    /// Clustered culling of point and spot lights.
    pub cluster: Option<ClusterFrame>,
}

impl LightingFrame {
    /// No feature is requested.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.cluster.is_none()
    }
}
