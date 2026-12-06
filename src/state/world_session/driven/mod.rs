//! A world session driven through the world contract: a title of the registry opens the install,
//! the core's `Driver` streams and selects on the session's own thread, and maps, models and
//! textures are read in the core's reader pools.
//!
//! ⚠ Nothing is read on the thread that draws: a frame takes what arrived and the last selection,
//! and never waits for either.
//!
//! ⚠ A model the device was handed and has not answered for is asked for by no one: the thread
//! counts it as on its way until the frame tells where it stands.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};

use glam::Vec3;
use or_job::{Cancel, Progress};
use or_renderer::FlyCamera;
use or_world::caps::WorldCaps;
use or_world::contract::{Keys, WorldSpec, WorldTitle};
use or_world::model::{AssetKey, MapId, Texture, TextureAsk};
use or_world::pick::Ray;
use or_world::sentence;
use or_world::sentence::Sentence;
use or_world::slots::{OptionKind, WeatherKind};
use or_world::streaming::{NodeId, NodeState};

mod building;
mod counted;
mod laid;
mod opening;
mod streaming;

use streaming::run;

use super::mesh::ArrivedModel;
use super::{
    DrivenWorldSession, LaidMap, Opened, Picking, Probed, Reason, Selection, Standing, Undrawn,
    Unread, Waiting, WorldFeed, WorldKey, WorldSession,
};
use crate::state::prefs::Prefs;

/// The weather a session streams under where its title names none.
const NO_WEATHER: u64 = 0;
/// The keys a session opens its install with, owned so that its thread can hold them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OwnedKeys {
    None,
    Snapshot(PathBuf),
    Executable(PathBuf),
}

impl OwnedKeys {
    fn lent(&self) -> Keys<'_> {
        match self {
            Self::None => Keys::None,
            Self::Snapshot(file) => Keys::Snapshot(file),
            Self::Executable(exe) => Keys::Executable(exe),
        }
    }
}

/// What a frame asks of the pick.
#[derive(Debug, Clone, Copy)]
enum PickAsk {
    /// What stands first along the ray.
    Along(Ray),
    /// To let go of what was picked.
    Clear,
    /// What is picked said again, once a selection draws it.
    Again,
    /// The node picked, once a selection draws it.
    Node(NodeId),
}

/// What the frames and the thread hand each other.
struct State {
    stop: bool,
    /// The last thing a frame asked of the pick, not yet taken by the thread.
    pick_ask: Option<PickAsk>,
    /// A click was asked and is not answered yet.
    pick_open: bool,
    picking: Picking,
    /// The last probe a frame asked, with how far ahead it falls back to, not yet taken by the thread.
    probe_ask: Option<(Ray, f32)>,
    /// The answer to the last probe, until a frame takes it.
    probed: Option<Probed>,
    /// The world and its index, once open.
    opened: Option<Opened>,
    /// The bodies an edit made since the thread last took them, `None` for a map the install's body stands for again.
    laid: Vec<(MapId, Option<LaidMap>)>,
    /// Where the camera stands and its vertical field of view; `None` until a frame was drawn.
    eye: Option<(Vec3, f32)>,
    hour: f32,
    /// The weather a person chose; `None` for the first the title names.
    weather: Option<u64>,
    weathers: Vec<WeatherKind>,
    undrawn: Undrawn,
    /// Where each model stands on the device, not yet taken by the thread.
    told: Vec<(AssetKey, NodeState)>,
    /// The textures the last frame waits for, where it asked since the thread last took them.
    asks: Option<Vec<(f32, TextureAsk)>>,
    standing: Standing,
    /// Why it did not open, where it did not.
    failed: Option<Reason>,
    caps: WorldCaps,
    selection: Option<Arc<Selection>>,
    models: VecDeque<(AssetKey, Option<ArrivedModel>)>,
    textures: VecDeque<(TextureAsk, Option<Texture>)>,
    waiting: Waiting,
    unread: Vec<Unread>,
}

struct Shared {
    state: Mutex<State>,
    woken: Condvar,
    cancel: Cancel,
    progress: Progress,
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|p| p.into_inner())
    }
}

impl State {
    /// Stand as a world that did not open, for the reason `why`.
    fn fail(&mut self, why: Reason) {
        self.standing = Standing::Failed(why.shown());
        self.failed = Some(why);
    }

    /// Hand the frames what a turn met for the ask it took.
    // ⚠ Never where a frame asked again or let go while the turn ran: the answer is then of a click
    // no longer wanted, and after a let go and a second click it would show for a turn.
    fn answer_pick(&mut self, answer: Picking) {
        if self.pick_ask.is_none() {
            (self.picking, self.pick_open) = (answer, false);
        }
    }
}

/// A session whose world a title of the registry opened.
pub struct DrivenSession {
    key: WorldKey,
    id: u64,
    option_kinds: Vec<OptionKind>,
    camera: FlyCamera,
    hour: f32,
    weather: Option<u64>,
    weathers: Vec<WeatherKind>,
    undrawn: Undrawn,
    shared: Arc<Shared>,
    /// What the last poll took from the thread.
    standing: Standing,
    failed: Option<Reason>,
    caps: WorldCaps,
    waiting: Waiting,
    unread: Vec<Unread>,
    selection: Option<Arc<Selection>>,
    picking: Picking,
    pick_open: bool,
    opened: Option<Opened>,
    /// What the picked node is drawn through while a drag of it is not applied.
    shift: Option<glam::Mat4>,
    layers: super::layers::Layers,
}

/// A number no other session of the process bears.
fn next_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

impl DrivenSession {
    /// The session of `key`, its world opened on a thread of its own by `title` as `spec` with `keys`, its index kept under `config`.
    pub fn open(
        key: WorldKey,
        title: &'static dyn WorldTitle,
        spec: WorldSpec,
        keys: OwnedKeys,
        config: PathBuf,
    ) -> Self {
        let session = Self::idle(key, title.options());
        let thread = Arc::clone(&session.shared);
        let spawned = std::thread::Builder::new()
            .name("world-session".into())
            .spawn(move || run(&thread, title, &spec, &keys, &config));
        if let Err(why) = spawned {
            session.shared.state().fail(Reason::Told(why.to_string()));
        }
        session
    }

    /// A session with no thread yet, standing as one that opens.
    fn idle(key: WorldKey, option_kinds: Vec<OptionKind>) -> Self {
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                stop: false,
                pick_ask: None,
                pick_open: false,
                probe_ask: None,
                probed: None,
                picking: Picking::Nothing,
                opened: None,
                laid: Vec::new(),
                eye: None,
                hour: 12.0,
                weather: None,
                weathers: Vec::new(),
                undrawn: Undrawn::default(),
                told: Vec::new(),
                asks: None,
                standing: Standing::Opening(0.0),
                failed: None,
                caps: WorldCaps::none(),
                selection: None,
                models: VecDeque::new(),
                textures: VecDeque::new(),
                waiting: Waiting::default(),
                unread: Vec::new(),
            }),
            woken: Condvar::new(),
            cancel: Cancel::new(),
            progress: Progress::new(),
        });
        Self {
            key,
            id: next_id(),
            option_kinds,
            camera: FlyCamera {
                position: Vec3::new(0.0, 0.0, 300.0),
                yaw: 0.0,
                pitch: -0.35,
                speed: 30.0,
                fov_y: 60f32.to_radians(),
                near: 0.5,
                far: 20_000.0,
            },
            hour: 12.0,
            weather: None,
            weathers: Vec::new(),
            undrawn: Undrawn::default(),
            shared,
            standing: Standing::Opening(0.0),
            failed: None,
            caps: WorldCaps::none(),
            waiting: Waiting::default(),
            unread: Vec::new(),
            selection: None,
            picking: Picking::Nothing,
            pick_open: false,
            opened: None,
            shift: None,
            layers: super::layers::Layers::default(),
        }
    }

    /// The session of the install `key` names, opened by the title the registry lists for its game with the keys the app keeps for it.
    pub fn of_install(key: WorldKey, prefs: &Prefs) -> Self {
        let Some((entry, game)) = or_world_registry::of_game(key.game) else {
            return Self::failed(
                key,
                sentence!("No world of this game is opened by this build of OpenRage"),
            );
        };
        let Some(config) = crate::state::prefs::config_root() else {
            return Self::failed(
                key,
                sentence!("There is no configuration folder to keep the world's index in"),
            );
        };
        let spec = WorldSpec {
            options: key.options.clone(),
            ..WorldSpec::of(game, key.install.clone())
        };
        let cache =
            crate::state::prefs::keys_cache_path_for(key.game).filter(|file| file.is_file());
        let executable = (prefs.gta_keys.gta5_path.clone())
            .filter(|exe| exe.starts_with(&key.install) && exe.is_file())
            .or_else(|| key.game.find_executable(&key.install));
        let keys = match (cache, executable) {
            (Some(cache), _) => OwnedKeys::Snapshot(cache),
            (None, Some(executable)) => OwnedKeys::Executable(executable),
            (None, None) => OwnedKeys::None,
        };
        Self::open(key, entry.title, spec, keys, config)
    }

    /// A session that never opened, and why.
    fn failed(key: WorldKey, why: Sentence) -> Self {
        let mut session = Self::idle(key, Vec::new());
        session.shared.state().fail(Reason::Said(why));
        session.poll();
        session
    }
}

impl Drop for DrivenSession {
    fn drop(&mut self) {
        self.shared.cancel.set();
        self.shared.state().stop = true;
        self.shared.woken.notify_all();
    }
}

impl WorldSession for DrivenSession {
    fn key(&self) -> &WorldKey {
        &self.key
    }

    fn poll(&mut self) {
        let mut state = self.shared.state();
        let eye = Some((self.camera.position, self.camera.fov_y));
        let moved = state.eye != eye || state.hour != self.hour || state.weather != self.weather;
        (state.eye, state.hour, state.weather) = (eye, self.hour, self.weather);
        // Stated once, when the world opens.
        if self.weathers.len() != state.weathers.len() {
            self.weathers.clone_from(&state.weathers);
        }
        self.undrawn = state.undrawn;
        self.standing = match &state.standing {
            Standing::Opening(_) => Standing::Opening(self.shared.progress.snapshot().fraction()),
            other => other.clone(),
        };
        self.failed.clone_from(&state.failed);
        self.caps = state.caps;
        self.waiting = state.waiting;
        self.unread.clone_from(&state.unread);
        self.selection.clone_from(&state.selection);
        self.picking.clone_from(&state.picking);
        self.pick_open = state.pick_open;
        if self.opened.is_none() {
            self.opened.clone_from(&state.opened);
            if let Some(opened) = &self.opened {
                self.layers.opened(opened);
            }
        }
        drop(state);
        self.layers.poll(self.camera.position);
        if moved {
            self.shared.woken.notify_all();
        }
    }

    fn standing(&self) -> Standing {
        // ⚠ Said in the language in use when it is asked, never the one in use when the world failed.
        match &self.failed {
            Some(why) => Standing::Failed(why.shown()),
            None => self.standing.clone(),
        }
    }

    fn caps(&self) -> WorldCaps {
        self.caps
    }

    fn option_kinds(&self) -> Vec<OptionKind> {
        self.option_kinds.clone()
    }

    fn camera(&self) -> FlyCamera {
        self.camera.clone()
    }

    fn set_camera(&mut self, camera: FlyCamera) {
        self.camera = camera;
    }

    fn hour(&self) -> f32 {
        self.hour
    }

    fn set_hour(&mut self, hour: f32) {
        self.hour = hour.rem_euclid(24.0);
    }

    fn waiting(&self) -> Waiting {
        self.waiting
    }

    fn unread(&self) -> Vec<Unread> {
        self.unread.clone()
    }

    fn feed(&mut self) -> Option<&mut dyn WorldFeed> {
        matches!(self.standing, Standing::Open).then_some(self as &mut dyn WorldFeed)
    }

    fn click(&mut self, ray: Ray) {
        self.pick_open = true;
        let mut state = self.shared.state();
        (state.pick_ask, state.pick_open) = (Some(PickAsk::Along(ray)), true);
        drop(state);
        self.shared.woken.notify_all();
    }

    // ⚠ Let go at once for the frames, and by the thread too: a click it has not answered yet is dropped with it.
    fn clear_pick(&mut self) {
        (self.picking, self.pick_open) = (Picking::Nothing, false);
        let mut state = self.shared.state();
        (state.pick_ask, state.picking) = (Some(PickAsk::Clear), Picking::Nothing);
        state.pick_open = false;
        drop(state);
        self.shared.woken.notify_all();
    }

    fn picking(&self) -> Picking {
        self.picking.clone()
    }

    fn pick_pending(&self) -> bool {
        self.pick_open
    }

    fn shift_picked(&mut self, shift: Option<glam::Mat4>) {
        self.shift = shift;
    }

    fn contract_session(&self) -> Option<&dyn DrivenWorldSession> {
        Some(self)
    }

    fn contract_session_mut(&mut self) -> Option<&mut dyn DrivenWorldSession> {
        Some(self)
    }
}

impl DrivenWorldSession for DrivenSession {
    fn layers(&mut self) -> Option<&mut super::layers::Layers> {
        (!self.layers.kinds.is_empty()).then_some(&mut self.layers)
    }

    fn weathers(&self) -> Vec<WeatherKind> {
        self.weathers.clone()
    }

    fn weather(&self) -> u64 {
        let first = self.weathers.first().map(|weather| weather.id);
        self.weather.or(first).unwrap_or(NO_WEATHER)
    }

    fn set_weather(&mut self, weather: u64) {
        self.weather = Some(weather);
    }

    fn undrawn(&self) -> Undrawn {
        self.undrawn
    }

    fn opened(&self) -> Option<Opened> {
        self.opened.clone()
    }

    fn lay(&mut self, bodies: Vec<(MapId, Option<LaidMap>)>) {
        self.shared.state().laid.extend(bodies);
        self.shared.woken.notify_all();
    }

    fn pick_again(&mut self) {
        if self.picking.picked().is_none() {
            return;
        }
        self.pick_open = true;
        let mut state = self.shared.state();
        (state.pick_ask, state.pick_open) = (Some(PickAsk::Again), true);
        drop(state);
        self.shared.woken.notify_all();
    }

    fn pick_node(&mut self, node: NodeId) {
        self.pick_open = true;
        let mut state = self.shared.state();
        (state.pick_ask, state.pick_open) = (Some(PickAsk::Node(node)), true);
        drop(state);
        self.shared.woken.notify_all();
    }

    fn probe(&mut self, ray: Ray, ahead: f32) {
        let mut state = self.shared.state();
        (state.probe_ask, state.probed) = (Some((ray, ahead)), None);
        drop(state);
        self.shared.woken.notify_all();
    }

    fn probed(&mut self) -> Option<Probed> {
        self.shared.state().probed.take()
    }
}

impl WorldFeed for DrivenSession {
    fn id(&self) -> u64 {
        self.id
    }

    fn camera(&self) -> FlyCamera {
        self.camera.clone()
    }

    fn selection(&self) -> Option<Arc<Selection>> {
        self.selection.clone()
    }

    fn take_model(&mut self) -> Option<(AssetKey, Option<ArrivedModel>)> {
        self.shared.state().models.pop_front()
    }

    fn take_texture(&mut self) -> Option<(TextureAsk, Option<Texture>)> {
        self.shared.state().textures.pop_front()
    }

    fn tell(&mut self, model: AssetKey, stands: NodeState) {
        self.shared.state().told.push((model, stands));
        self.shared.woken.notify_all();
    }

    fn want_textures(&mut self, asks: Vec<(f32, TextureAsk)>) {
        self.shared.state().asks = Some(asks);
        self.shared.woken.notify_all();
    }

    fn picked_node(&self) -> Option<NodeId> {
        self.picking.picked().map(|picked| picked.node)
    }

    fn picked_shift(&self) -> Option<glam::Mat4> {
        self.shift
    }
}

#[cfg(test)]
mod tests {
    use glam::Vec3;

    use super::*;
    use crate::state::world_session::tests::over_the_child;

    #[test]
    fn an_answer_of_a_click_a_frame_asked_past_or_let_go_is_not_handed_to_the_frames() {
        let (session, _, _folders) = over_the_child();
        let ray = Ray::along(Vec3::ZERO, Vec3::X).expect("a direction");
        let met = || Picking::Missed(Reason::Told("a turn's answer".to_owned()));
        // ⚠ Under one hold of the lock, so the session's thread takes no ask between the lines.
        let mut state = session.shared.state();
        // A second click while the turn ran: the first's answer is dropped, and a click is still open.
        (state.pick_ask, state.pick_open) = (Some(PickAsk::Along(ray)), true);
        state.answer_pick(met());
        assert_eq!((&state.picking, state.pick_open), (&Picking::Nothing, true));
        // Let go while the turn ran: nothing is picked and nothing is open.
        (state.pick_ask, state.pick_open) = (Some(PickAsk::Clear), false);
        state.answer_pick(met());
        assert_eq!(
            (&state.picking, state.pick_open),
            (&Picking::Nothing, false)
        );
        // Nothing asked since: the answer stands and the click is closed.
        (state.pick_ask, state.pick_open) = (None, true);
        state.answer_pick(met());
        assert_eq!((&state.picking, state.pick_open), (&met(), false));
        state.picking = Picking::Nothing;
    }
}
