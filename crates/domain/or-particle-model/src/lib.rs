//! The particle editor's model: the effect, emitter and particle rule hierarchy, with its keyframes and evolutions.

pub mod behaviour;
pub mod domain;
mod evolution;
pub mod keyframe;
pub mod list;
pub mod rage;
pub mod rules;
pub mod sample;
pub use behaviour::Behaviour;
pub use domain::Domain;
pub use keyframe::{KeyframeData, KeyframePropData};
