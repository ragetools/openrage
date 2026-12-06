use std::sync::{Arc, Mutex};

use or_simulation::sinks::{
    AudioEvent, AudioSink, FogVolumeInfo, FogVolumeSink, LightInfo, LightSink,
};

use crate::state::jobs::lock;

#[derive(Debug, Default)]
pub struct EditorAudioSink;

impl AudioSink for EditorAudioSink {
    fn on_event(&self, event: AudioEvent<'_>) {
        match event {
            AudioEvent::Start { name, pos } => {
                tracing::info!(target: "ptfx-audio", "spawn-effect-start name={name} pos={pos:?}");
            }
            AudioEvent::Stop { name, pos } => {
                tracing::info!(target: "ptfx-audio", "spawn-effect-stop  name={name} pos={pos:?}");
            }
            AudioEvent::Recycle { name, pos } => {
                tracing::info!(target: "ptfx-audio", "spawn-effect-recycle name={name} pos={pos:?}");
            }
        }
    }
}

/// The lights the effects gave in the last update that ran: a paused effect keeps them.
#[derive(Debug, Default)]
pub struct EditorLightSink(Mutex<Vec<LightInfo>>);

impl EditorLightSink {
    /// What the last update lit with.
    pub fn lights(&self) -> Vec<LightInfo> {
        lock(&self.0).clone()
    }
}

impl LightSink for EditorLightSink {
    fn begin(&self) {
        lock(&self.0).clear();
    }

    fn add_light(&self, info: LightInfo) {
        lock(&self.0).push(info);
    }
}

/// The fog volumes the effects gave in the last update that ran: a paused effect keeps them.
#[derive(Debug, Default)]
pub struct EditorFogSink(Mutex<Vec<FogVolumeInfo>>);

impl EditorFogSink {
    /// What the last update filled the air with.
    pub fn volumes(&self) -> Vec<FogVolumeInfo> {
        lock(&self.0).clone()
    }
}

impl FogVolumeSink for EditorFogSink {
    fn begin(&self) {
        lock(&self.0).clear();
    }

    fn add_fog_volume(&self, info: FogVolumeInfo) {
        lock(&self.0).push(info);
    }
}

#[derive(Debug, Default)]
pub struct EditorSinks {
    pub audio: Arc<EditorAudioSink>,
    pub lights: Arc<EditorLightSink>,
    pub fog: Arc<EditorFogSink>,
}

impl EditorSinks {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn install(&self, manager: &mut or_simulation::PtfxManager) {
        manager.sink_audio = Some(self.audio.clone());
        manager.sink_light = Some(self.lights.clone());
        manager.sink_fog_volume = Some(self.fog.clone());
    }
}
