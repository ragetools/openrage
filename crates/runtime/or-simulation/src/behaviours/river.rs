use crate::behaviour::{order, BehaviourImpl};
use or_particle_model::behaviour::RiverBehaviour;

/// `ptxu_River`, read so the rule parses; it moves nothing, since no host supplies a river's flow.
#[derive(Debug, Clone)]
pub struct River {
    pub data: RiverBehaviour,
}

impl River {
    pub fn from_data(data: RiverBehaviour) -> Self {
        Self { data }
    }
}

impl BehaviourImpl for River {
    fn order(&self) -> f32 {
        order::RIVER
    }
    fn name(&self) -> &'static str {
        "ptxu_River"
    }
}
