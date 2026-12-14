use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Error)]
pub enum MaterialError {
    #[error("surface file: {0}")]
    Ron(String),
    #[error("surface file: {0}")]
    Invalid(String),
    #[error(transparent)]
    Physics(#[from] physics_core::PhysicsError),
}
