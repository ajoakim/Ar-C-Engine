//! The per-frame lighting hand-off of the Phase 26 features (clusters, local light shadows,
//! ambient occlusion, probe ambient). One value per frame through
//! [`RenderBackend::set_lighting`](crate::RenderBackend::set_lighting); every part is `None` by
//! default, which is exactly the frame without the feature.

use crate::cluster::ClusterFrame;
use crate::local_shadow::LocalShadowFrame;

/// What the backend needs for the Phase 26 lighting features of one frame.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LightingFrame {
    /// Clustered culling of point and spot lights.
    pub cluster: Option<ClusterFrame>,
    /// Shadowed point and spot lights (atlas tiles).
    pub local_shadows: Option<LocalShadowFrame>,
    /// Ambient occlusion of the lit colour.
    pub ao: Option<crate::ao::AoFrame>,
    /// Baked irradiance volume replacing the constant ambient.
    pub probes: Option<crate::probe::ProbeFrame>,
    /// Image-based lighting: the environment's irradiance and prefiltered specular.
    pub ibl: Option<crate::ibl::IblFrame>,
}

impl LightingFrame {
    /// No feature is requested.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.cluster.is_none()
            && self.local_shadows.is_none()
            && self.ao.is_none()
            && self.probes.is_none()
            && self.ibl.is_none()
    }
}
