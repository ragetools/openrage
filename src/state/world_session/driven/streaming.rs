//! The session's thread: the world opened, its readers started, and each turn streamed, selected and handed to the frames.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use glam::Vec3;
use or_world::contract::{Refused, Worker, WorldError, WorldInstall, WorldSpec, WorldTitle};
use or_world::driver::{Driver, Selected, Streamed};
use or_world::model::{AssetKey, Index, Instances, MapId, Moment, Switched, Texture, TextureAsk};
use or_world::pick::{self, PickShape, Shape};
use or_world::pool::Pool;
use or_world::sentence;
use or_world::streaming::{NodeId, NodeState, View};

use super::super::mesh::{arrived, ArrivedModel};
use super::super::{Picking, Probed, Reason, Selection, Standing, Undrawn, Waiting};
use super::laid::{self, Laid};
use super::opening::{open, Refusals};
use super::{OwnedKeys, PickAsk, Shared, NO_WEATHER};

/// The threads that read map bodies, models and textures.
const READERS: [usize; 3] = [2, 4, 4];
/// The most bytes of models and of textures read and not yet taken by a frame before their readers wait.
const AHEAD: [u64; 2] = [64 << 20, 96 << 20];
/// The most models and textures handed to the frames and not yet taken before no more are taken from the readers.
const QUEUED: usize = 256;
/// The interiors read in one turn of the thread, which reads them itself.
const INTERIORS_A_TURN: usize = 2;
/// How long the thread sleeps between turns while something is on its way, and while nothing is.
const TURN: (Duration, Duration) = (Duration::from_millis(12), Duration::from_millis(120));
/// How many turns a pick waits to be said again before it stays as it was said.
const AGAIN_TURNS: u32 = 400;
/// The model of GTA V's stand-in box and any title's like it is asked of no reader: the plain pass draws no stand-in.
const STAND_IN_ABOVE: u64 = 1 << 32;

/// What a reader answers: `None` where it stopped on an internal error.
struct Read<T>(Option<Result<T, Refused>>);

impl<T> Default for Read<T> {
    fn default() -> Self {
        Self(None)
    }
}

impl<T> Read<T> {
    fn answer(self) -> Result<T, Refused> {
        let stopped = sentence!("Its reader stopped on an internal error");
        self.0.unwrap_or(Err(Refused::because(stopped)))
    }
}

/// The nearest each model of `instances` stands to `eye`, by its place among the models.
fn nearest(instances: &Instances, eye: Vec3) -> Vec<f32> {
    let mut near = vec![f32::INFINITY; instances.models.len()];
    for (model, sphere) in instances.model.iter().zip(&instances.sphere) {
        let away = (Vec3::new(sphere[0], sphere[1], sphere[2]).distance(eye) - sphere[3]).max(0.0);
        if let Some(least) = near.get_mut(*model as usize) {
            *least = least.min(away);
        }
    }
    near
}

/// What `selected` holds that the plain pass does not draw: the instances of a stand-in, and the lists that laid out no instance or that their bodies lay out none of.
fn undrawn_of(selected: &or_world::driver::Selected) -> Undrawn {
    let instances = &selected.instances;
    let stands_in = |model: &u32| {
        let key = instances.models.get(*model as usize);
        key.is_some_and(|key| key.0 >= STAND_IN_ABOVE)
    };
    let laid: HashSet<_> = instances.node.iter().collect();
    let lists = selected.selection.lists.iter();
    let unlaid = selected
        .bodies
        .iter()
        .map(|(_, body)| body.unlaid_lists() as usize);
    Undrawn {
        stand_ins: instances
            .model
            .iter()
            .filter(|model| stands_in(model))
            .count(),
        lists: lists.filter(|list| !laid.contains(&list.node)).count() + unlaid.sum::<usize>(),
    }
}

/// The readers of a session's thread: of map bodies, of models and of textures.
struct Pools {
    maps: Pool<MapId, Read<Arc<dyn or_world::contract::MapBody>>>,
    models: Pool<AssetKey, Read<ArrivedModel>>,
    textures: Pool<TextureAsk, Read<Texture>>,
}

impl Pools {
    /// Start the readers of `install` and `index`: the maps', then the models', then the textures'.
    fn new(install: &Arc<dyn WorldInstall>, index: &Arc<Index>) -> Self {
        let maps = {
            let (install, index) = (Arc::clone(install), Arc::clone(index));
            Pool::<MapId, Read<Arc<dyn or_world::contract::MapBody>>>::new(
                READERS[0],
                Worker::new,
                move |worker, map| {
                    let body = install.maps().read(&index, map, worker);
                    Read(Some(body.map_err(|why| Refused {
                        why: why.sentence(),
                        detail: why.detail(),
                    })))
                },
            )
        };
        let models = {
            let (install, index) = (Arc::clone(install), Arc::clone(index));
            let weigh: fn(&Read<ArrivedModel>) -> u64 = |read| {
                read.0
                    .as_ref()
                    .and_then(|r| r.as_ref().ok())
                    .map_or(0, ArrivedModel::bytes)
            };
            Pool::<AssetKey, Read<ArrivedModel>>::bounded(
                READERS[1],
                (AHEAD[0], weigh),
                Worker::new,
                move |worker, ask| {
                    let mut out = Vec::with_capacity(1);
                    (install.models()).models_or_why(&index, &[ask], worker, &mut out);
                    let undecoded =
                        sentence!("No mesh of the model has a layout the plain pass draws");
                    Read(out.pop().map(|(_, model)| {
                        model.and_then(|model| arrived(model).ok_or(Refused::because(undecoded)))
                    }))
                },
            )
        };
        let textures = {
            let (install, index) = (Arc::clone(install), Arc::clone(index));
            let weigh: fn(&Read<Texture>) -> u64 = |read| {
                let texture = read.0.as_ref().and_then(|r| r.as_ref().ok());
                texture.map_or(0, |t| t.levels.iter().map(|level| level.len() as u64).sum())
            };
            Pool::<TextureAsk, Read<Texture>>::bounded(
                READERS[2],
                (AHEAD[1], weigh),
                Worker::new,
                move |worker, ask| {
                    let mut out = Vec::with_capacity(1);
                    (install.models()).textures_or_why(&index, &[ask], worker, &mut out);
                    Read(out.pop().map(|(_, texture)| texture))
                },
            )
        };
        Self {
            maps,
            models,
            textures,
        }
    }
}

/// What a turn takes from the frames at its start.
struct Asked {
    /// Where the camera stands and its vertical field of view; `None` until a frame was drawn.
    eye: Option<(Vec3, f32)>,
    hour: f32,
    weather: u64,
    told: Vec<(AssetKey, NodeState)>,
    asks: Option<Vec<(f32, TextureAsk)>>,
}

/// What the readers answered in one turn, to hand to the frames at its end.
struct Arrived {
    models: Vec<(AssetKey, Option<ArrivedModel>)>,
    textures: Vec<(TextureAsk, Option<Texture>)>,
}

/// What the session's thread keeps from turn to turn once its world is open.
struct Streaming<'a> {
    shared: &'a Arc<Shared>,
    install: Arc<dyn WorldInstall>,
    index: Arc<Index>,
    first_weather: Option<u64>,
    driver: Driver<'static>,
    worker: Worker,
    switched: Switched,
    ready: HashMap<AssetKey, NodeState>,
    /// The models handed to the frames whose place on the device was not told yet.
    handed: HashSet<AssetKey>,
    /// The triangles of each model the frames were handed, kept until the device lets the model go.
    shapes: HashMap<AssetKey, Arc<Shape>>,
    refusals: Refusals,
    texture_asks: Vec<(f32, TextureAsk)>,
    version: u64,
    last: Option<Instances>,
    undrawn: Undrawn,
    laid: Laid,
    /// What is picked and is to be said again once a selection draws it.
    again: Option<(pick::Picked, u32)>,
    /// The node to pick once a selection draws it, and the turns waited.
    fresh: Option<(NodeId, u32)>,
    pools: Pools,
}

/// The session's thread: open the world, then stream, select and hand over until told to stop.
pub(super) fn run(
    shared: &Arc<Shared>,
    title: &'static dyn WorldTitle,
    spec: &WorldSpec,
    keys: &OwnedKeys,
    config: &Path,
) {
    let (install, index) = match open(shared, title, spec, keys, config) {
        Ok(opened) => opened,
        Err(why) => {
            tracing::warn!(install = %spec.install.display(), why = %why.shown(), "a world did not open");
            let mut state = shared.state();
            if !state.stop {
                state.fail(why);
            }
            return;
        }
    };
    let policy = install.policy();
    let first_weather = stand_open(shared, &install, &index);
    let pools = Pools::new(&install, &index);
    let mut streaming = Streaming::new(shared, install, index, first_weather, pools);
    loop {
        let Some(asked) = streaming.take_asked() else {
            return;
        };
        streaming.take_told(asked.told);
        let Some((eye, fov_y)) = asked.eye else {
            let state = shared.state();
            drop(shared.woken.wait_timeout(state, TURN.1));
            continue;
        };
        let moment = Moment {
            hour: asked.hour,
            weather: asked.weather,
        };
        let view = policy.view(eye, Vec3::ZERO, fov_y);
        let streamed = streaming.stream_maps(&view, &moment);
        // ⚠ What the readers answered is taken before anything is asked: an ask made first would name again what this turn takes, and it would be read twice.
        let arrived = Arrived {
            models: streaming.take_models(),
            textures: streaming.take_textures(),
        };
        let selected = streaming.select(&view, &moment);
        let models_waiting = streaming.ask_models(&selected, eye);
        if let Some(asks) = asked.asks {
            streaming.ask_textures(asks, &arrived.textures);
        }
        let picked = streaming.pick(&selected, eye);
        streaming.hand_over(selected, &streamed, arrived, models_waiting, picked);
    }
}

/// Stand the frames' state as the world `install` opened with `index`, and say the first weather its title names.
fn stand_open(shared: &Shared, install: &Arc<dyn WorldInstall>, index: &Arc<Index>) -> Option<u64> {
    let weathers = install.look().weathers(index);
    let first_weather = weathers.first().map(|weather| weather.id);
    let mut state = shared.state();
    (state.standing, state.caps) = (Standing::Open, install.caps());
    state.weathers = weathers;
    state.opened = Some((Arc::clone(install), Arc::clone(index)));
    first_weather
}

impl<'a> Streaming<'a> {
    fn new(
        shared: &'a Arc<Shared>,
        install: Arc<dyn WorldInstall>,
        index: Arc<Index>,
        first_weather: Option<u64>,
        pools: Pools,
    ) -> Self {
        let driver = Driver::new(Arc::clone(&install), Arc::clone(&index));
        Self {
            shared,
            install,
            index,
            first_weather,
            driver,
            worker: Worker::new(),
            switched: Switched::default(),
            ready: HashMap::new(),
            handed: HashSet::new(),
            shapes: HashMap::new(),
            refusals: Refusals::default(),
            texture_asks: Vec::new(),
            version: 0,
            last: None,
            undrawn: Undrawn::default(),
            laid: Laid::default(),
            again: None,
            fresh: None,
            pools,
        }
    }

    /// Take what the frames asked since the last turn, and the bodies an edit laid; `None` once told to stop.
    fn take_asked(&mut self) -> Option<Asked> {
        let Self {
            laid, again, fresh, ..
        } = self;
        let mut state = self.shared.state();
        if state.stop {
            return None;
        }
        for (map, body) in std::mem::take(&mut state.laid) {
            match body {
                Some(body) => laid.0.insert(map, body),
                None => laid.0.remove(&map),
            };
        }
        // ⚠ Taken with the bodies laid and never later in a turn: asked while a turn runs, it would be answered from
        // a selection made before the edit that asked it reached the forest.
        if matches!(state.pick_ask, Some(PickAsk::Again)) {
            state.pick_ask = None;
            *again = state.picking.picked().cloned().map(|was| (was, 0));
        }
        if let Some(PickAsk::Node(node)) = state.pick_ask {
            state.pick_ask = None;
            (*again, *fresh) = (None, Some((node, 0)));
        }
        let told = std::mem::take(&mut state.told);
        let weather = state.weather.or(self.first_weather).unwrap_or(NO_WEATHER);
        Some(Asked {
            eye: state.eye,
            hour: state.hour,
            weather,
            told,
            asks: state.asks.take(),
        })
    }

    /// Keep where the frames told each model stands on the device.
    fn take_told(&mut self, told: Vec<(AssetKey, NodeState)>) {
        for (model, stands) in told {
            self.handed.remove(&model);
            if stands != NodeState::Ready {
                self.shapes.remove(&model);
            }
            match stands {
                NodeState::Loading => self.ready.remove(&model),
                stands => self.ready.insert(model, stands),
            };
        }
    }

    /// Ask for the maps `view` wants at `moment`, give the driver the bodies read and the interiors this turn reads itself, and settle the forest.
    fn stream_maps(&mut self, view: &View, moment: &Moment) -> Streamed {
        let Self {
            install,
            index,
            driver,
            worker,
            switched,
            refusals,
            laid,
            pools,
            ..
        } = self;
        let wanted = driver.want(view, moment, switched, Some(&*laid));
        pools.maps.want(
            (wanted.iter().enumerate())
                .map(|(rank, map)| (rank as f32, *map))
                .collect(),
        );
        for (map, read) in pools.maps.take(|| true) {
            let body = read.answer().map_err(|refused| {
                let what = (index.map(map)).map_or_else(String::new, |row| row.label.clone());
                refusals.refused(map, refused.why, &what, &refused.detail);
                WorldError::Unread {
                    what,
                    why: refused.detail,
                }
            });
            driver.give(map, body);
        }
        let streamed = driver.settle(view);
        for interior in streamed.interiors_waiting.iter().take(INTERIORS_A_TURN) {
            let Some(placing) = driver.placing(interior.map).cloned() else {
                continue;
            };
            let (reader, placed) = (install.maps(), &interior.placed);
            let body = reader.interior(index, interior.map, &*placing, placed, worker);
            driver.give_interior(*interior, &placing, body);
        }
        for (map, why) in &streamed.unread {
            refusals.unread(*map, why);
        }
        streamed
    }

    /// The models the readers answered, as many as the frames have room for.
    fn take_models(&mut self) -> Vec<(AssetKey, Option<ArrivedModel>)> {
        let room = QUEUED.saturating_sub(self.shared.state().models.len());
        let taken = self.pools.models.take_up_to(room);
        let mut arrived_models = Vec::with_capacity(taken.len());
        for (ask, read) in taken {
            match read.answer() {
                Ok(model) => {
                    self.handed.insert(ask);
                    self.shapes.insert(ask, Arc::clone(&model.shape));
                    arrived_models.push((ask, Some(model)));
                }
                Err(refused) => {
                    tracing::debug!(model = ask.0, why = refused.why.key(), detail = %refused.detail, "a model gave the world nothing");
                    self.refusals.models.insert(ask, refused.why);
                    self.ready.insert(ask, NodeState::Absent);
                    arrived_models.push((ask, None));
                }
            }
        }
        arrived_models
    }

    /// The textures the readers answered, as many as the frames have room for.
    fn take_textures(&mut self) -> Vec<(TextureAsk, Option<Texture>)> {
        let room = QUEUED.saturating_sub(self.shared.state().textures.len());
        let taken = self.pools.textures.take_up_to(room);
        let mut arrived_textures = Vec::with_capacity(taken.len());
        for (ask, read) in taken {
            self.texture_asks.retain(|(_, asked)| *asked != ask);
            match read.answer() {
                Ok(texture) => arrived_textures.push((ask, Some(texture))),
                Err(refused) => {
                    tracing::debug!(texture = ask.name, why = refused.why.key(), detail = %refused.detail, "a texture gave the world nothing");
                    self.refusals
                        .textures
                        .insert((ask.scope, ask.name), refused.why);
                    arrived_textures.push((ask, None));
                }
            }
        }
        arrived_textures
    }

    /// What `view` selects at `moment` of the models as the device holds them.
    fn select(&mut self, view: &View, moment: &Moment) -> Selected {
        let ready = &self.ready;
        let stands = |model: AssetKey| ready.get(&model).copied().unwrap_or(NodeState::Loading);
        self.driver.select(view, moment, &stands)
    }

    /// Ask for the models `selected` draws or waits for that are neither on the device nor handed to the frames, and say how many models are on their way.
    fn ask_models(&mut self, selected: &Selected, eye: Vec3) -> usize {
        let Self {
            ready,
            handed,
            pools,
            ..
        } = self;
        let near = nearest(&selected.instances, eye);
        let unasked = |model: &AssetKey| {
            model.0 < STAND_IN_ABOVE && !ready.contains_key(model) && !handed.contains(model)
        };
        // A model a parent waits for draws nothing yet, so it stands nowhere: asked for in the order the selection lists it, behind what draws.
        let drawing = selected.instances.models.iter().zip(&near);
        let behind = selected.waiting.iter().enumerate();
        let mut asked = HashSet::new();
        let model_asks: Vec<(f32, AssetKey)> = drawing
            .map(|(model, away)| (*away, *model))
            .chain(behind.map(|(rank, model)| (1e6 + rank as f32, *model)))
            .filter(|(_, model)| unasked(model) && asked.insert(*model))
            .collect();
        let models_waiting = model_asks.len() + handed.len();
        pools.models.want(model_asks);
        models_waiting
    }

    /// Ask for the textures a frame waits for, `asks`, that are neither queued for the frames, `arrived` this turn nor refused.
    fn ask_textures(
        &mut self,
        asks: Vec<(f32, TextureAsk)>,
        arrived: &[(TextureAsk, Option<Texture>)],
    ) {
        // ⚠ An answer a frame has not taken yet is still asked for by that frame: read again, it would be read once a frame.
        let mut queued: HashSet<TextureAsk> =
            (self.shared.state().textures.iter().map(|(ask, _)| *ask)).collect();
        queued.extend(arrived.iter().map(|(ask, _)| *ask));
        let refusals = &self.refusals;
        self.texture_asks = asks;
        self.texture_asks.retain(|(_, ask)| {
            !queued.contains(ask) && !refusals.textures.contains_key(&(ask.scope, ask.name))
        });
        self.pools.textures.want(self.texture_asks.clone());
    }

    /// The answer to what the frames asked of the pick, and to the probe they asked, against `selected`.
    // ⚠ Against this turn's selection and the models the device holds: what a frame does not draw is not met.
    fn pick(&mut self, selected: &Selected, eye: Vec3) -> (Option<Picking>, Option<Probed>) {
        let Self {
            shared,
            install,
            index,
            driver,
            worker,
            ready,
            shapes,
            again,
            fresh,
            ..
        } = self;
        let asked = {
            let mut state = shared.state();
            // What is to be said again waits for the next turn's start.
            match state.pick_ask {
                Some(PickAsk::Again | PickAsk::Node(_)) | None => None,
                Some(_) => {
                    (*again, *fresh) = (None, None);
                    state.pick_ask.take()
                }
            }
        };
        let shaped = |model: AssetKey| match (ready.get(&model), shapes.get(&model)) {
            (Some(NodeState::Ready), Some(shape)) => PickShape::Mesh(shape),
            _ => PickShape::Unseen,
        };
        let probe = shared.state().probe_ask.take();
        let world = (&**install, &**index);
        let probed = probe.map(|ask| laid::probe(world, worker, ask, &selected.instances, shaped));
        // ⚠ Answered only once the node draws: its map enters the forest a turn after the edit, and its model is read after that.
        let said_fresh = fresh.as_mut().and_then(|(node, turns)| {
            *turns += 1;
            let said = laid::drawn(driver, &selected.instances, *node, eye);
            let said = said.map(|picked| Picking::Picked(Arc::new(picked)));
            said.or_else(|| (*turns >= AGAIN_TURNS).then_some(Picking::Nothing))
        });
        if said_fresh.is_some() {
            *fresh = None;
        }
        // ⚠ Answered only once the node draws again: a map an edit changed enters the forest afresh, and its nodes draw a turn or more later.
        let said_again = again.as_mut().and_then(|(was, turns)| {
            *turns += 1;
            let at = (selected.instances.node.iter()).position(|node| *node == was.node);
            let said = at.and_then(|at| {
                let met = pick::RayHit {
                    at,
                    node: was.node,
                    distance: was.distance,
                    by: was.by,
                };
                pick::describe(driver, &selected.instances, &met).ok()
            });
            // ⚠ Another entity stands at that place once an edit took one out before it or put one back: it is not what was picked.
            if said
                .as_ref()
                .is_some_and(|now| now.name.address != was.name.address)
            {
                return Some(None);
            }
            let said = said.map(Some);
            // What no selection draws within the turns waited stays as it was last said.
            said.or_else(|| (*turns >= AGAIN_TURNS).then(|| Some(was.clone())))
        });
        if said_again.is_some() {
            *again = None;
        }
        let answer = said_again.map(|picked| match picked {
            Some(picked) => Picking::Picked(Arc::new(picked)),
            None => Picking::Nothing,
        });
        let answer = said_fresh.or(answer);
        let answer = answer.or(asked.and_then(|asked| match asked {
            PickAsk::Again | PickAsk::Node(_) => None,
            PickAsk::Clear => Some(Picking::Nothing),
            PickAsk::Along(ray) => Some({
                // ⚠ Past an instance the world names none for, a blade of a grass list: the ground under it is what a click means.
                let named = |node| driver.name(node).is_ok();
                match pick::pick_named(&ray, &selected.instances, shaped, named) {
                    None => Picking::Missed(Reason::Said(sentence!(
                        "Nothing the world draws stands under the click"
                    ))),
                    Some(met) => match pick::describe(driver, &selected.instances, &met) {
                        Ok(picked) => Picking::Picked(Arc::new(picked)),
                        Err(why) => Picking::Missed(Reason::Told(why.to_string())),
                    },
                }
            }),
        }));
        (answer, probed)
    }

    /// Hand the frames what the turn met: the selection where it changed, the pick's answer, the probe's, what arrived and what waits; then sleep until a frame asks or the turn is up.
    fn hand_over(
        &mut self,
        selected: Selected,
        streamed: &Streamed,
        arrived: Arrived,
        models_waiting: usize,
        (answer, probed): (Option<Picking>, Option<Probed>),
    ) {
        let changed = self.last.as_ref() != Some(&selected.instances);
        if changed {
            self.version += 1;
            self.last = Some(selected.instances.clone());
            self.undrawn = undrawn_of(&selected);
        }
        let waiting = Waiting {
            maps: streamed.waiting.len() + streamed.interiors_waiting.len(),
            models: models_waiting,
            textures: self.texture_asks.len(),
        };
        let busy = waiting.any()
            || selected.fading
            || changed
            || self.again.is_some()
            || self.fresh.is_some();
        let mut state = self.shared.state();
        if changed {
            let bodies = selected.bodies.iter();
            state.selection = Some(Arc::new(Selection {
                version: self.version,
                instances: selected.instances,
                fading: selected.fading,
                bodies: bodies.clone().map(|(_, body)| Arc::clone(body)).collect(),
                body_keys: bodies.map(|(key, _)| *key).collect(),
            }));
        }
        if let Some(answer) = answer {
            state.answer_pick(answer);
        }
        if probed.is_some() {
            state.probed = probed;
        }
        state.models.extend(arrived.models);
        state.textures.extend(arrived.textures);
        (state.waiting, state.undrawn) = (waiting, self.undrawn);
        state.unread = self.refusals.counted();
        let turn = match busy {
            true => TURN.0,
            false => TURN.1,
        };
        // ⚠ What a frame told while this turn ran is taken by the next at once: the wait is only where nothing was.
        let asked = state.pick_ask.is_some() || state.probe_ask.is_some();
        if state.told.is_empty() && state.asks.is_none() && !asked && !state.stop {
            drop(self.shared.woken.wait_timeout(state, turn));
        }
    }
}
