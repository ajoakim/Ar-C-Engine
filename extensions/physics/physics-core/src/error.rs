use thiserror::Error;

/// Invalid input to the physics world.
#[derive(Debug, Clone, PartialEq, Error)]
pub enum PhysicsError {
    #[error("{0} must be finite")]
    NotFinite(&'static str),
    #[error("{0} must be positive")]
    NotPositive(&'static str),
    #[error("a plane must be static")]
    DynamicPlane,
    #[error("orientation must be a unit quaternion")]
    NotUnit,
    #[error("invalid material table: {0}")]
    Material(String),
}
