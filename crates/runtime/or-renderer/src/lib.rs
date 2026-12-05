//! The wgpu viewport: models, particle effects and the GTA V and GTA VI worlds, drawn with the game's own shaders.

// wgpu's auto-trait chain (`BindGroupLayout: Send`) is deeper than the default 128 on this nightly.
#![recursion_limit = "256"]
pub mod context;
pub mod error;
pub mod fly;
pub mod game_shaders;
pub mod gpu_timer;
pub mod gta6;
pub mod instance;
pub mod particles;
mod plain;
pub mod recorder;
pub mod surface;
pub mod viewport;
pub mod world;
pub use context::{RenderContext, CLEAR_COLOR};
pub use error::RenderError;
pub use fly::{FlyCamera, Frustum};
pub use game_shaders::capsule_lights::CapsuleLight;
pub use game_shaders::coronas::{Corona, CoronaLook};
pub use game_shaders::distant_lights::DistantLight;
pub use game_shaders::fog_volumes::{FogLight, FogVolume};
pub use game_shaders::point_lights::PointLight;
pub use game_shaders::spot_lights::SpotLight;
pub use particles::meshes::layout::{ModelBatch, ModelGeometry, ModelInstance, ModelVertex};
pub use particles::trails::layout::{TrailBatch, TrailVertex, MAX_TRAIL_CONTROL_POINTS};
pub use particles::{ParticleAlignment, ParticleBatch, ParticleBlendMode, ParticleInstance};
pub use surface::{FrameStats, Renderer};
pub use viewport::{LineVertex, MeshDraw, MeshVertex, OrbitCamera, ShadingMode, ViewportRenderer};
pub use world::{WorldBucket, WorldDraw, WorldInstance, WorldMaterial, WorldMesh};
