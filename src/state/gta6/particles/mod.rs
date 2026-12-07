pub(crate) mod list;
pub(crate) mod particle_models;
pub(crate) mod particles_save;

/// Per-instance particle caches owned by [`crate::state::gta6::session::Gta6Session`].
#[derive(Clone, Default)]
pub struct ParticlesSession {
    models: particle_models::ParticleModelsCache,
    scanned: list::ScannedParticlesCache,
    spawners: list::spawners::SpawnersCache,
    sprites: list::sprites::SpritesCache,
}
