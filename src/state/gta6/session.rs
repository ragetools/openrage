//! Per-`AppState` owned session state for GTA VI subsystems.
//!
//! Each domain holds `Arc`-backed interior-mutable stores so background worker threads and
//! `&AppState` callers operate on the owning `AppState`'s isolated session rather than
//! process-global mutable statics.

use std::ops::Deref;
use std::sync::{Arc, Mutex, MutexGuard};

#[derive(Default)]
pub(crate) struct Gta6SessionInner {
    pub(crate) anim: super::anim::AnimSession,
    pub(crate) audio: super::audio::AudioSession,
    pub(crate) bodies: super::bodies::BodiesSession,
    pub(crate) drawable: super::drawable::DrawableSession,
    pub(crate) particles: super::particles::ParticlesSession,
    pub(crate) physics: super::physics::PhysicsSession,
    pub(crate) textures: super::textures::TexturesSession,
    pub(crate) modding: super::modding::ModdingSession,
    pub(crate) install: super::install::InstallSession,
    pub(crate) world: super::world::WorldSession,
    pub(crate) rpf9: crate::state::rpf::Rpf9Session,
    pub(crate) ttpf: crate::state::ttpf_document::TtpfSession,
    pub(crate) script: crate::state::document::gta6_script::ScriptSession,
    pub(crate) reads: crate::ui::panels::gta6_reads::Gta6Reads,
}

#[derive(Clone, Default)]
pub(crate) struct Gta6Session(Arc<Gta6SessionInner>);

impl Deref for Gta6Session {
    type Target = Gta6SessionInner;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

/// A cell of a session: a clone shares it with a worker, and a lock outlives a thread that panicked holding it.
pub(crate) struct Shared<T>(Arc<Mutex<T>>);

impl<T> Shared<T> {
    pub(crate) fn new(value: T) -> Self {
        Self(Arc::new(Mutex::new(value)))
    }

    pub(crate) fn lock(&self) -> MutexGuard<'_, T> {
        crate::state::jobs::lock(&self.0)
    }
}

impl<T> Clone for Shared<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T: Default> Default for Shared<T> {
    fn default() -> Self {
        Self(Arc::default())
    }
}
