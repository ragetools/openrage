use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use or_io::decl::Heap;
use or_io::gta5::PtxFxList;
use or_simulation::manager::{EmitterSnapshot, SnapshotFrame};
use or_simulation::{build, EffectInst, EmitterInst, PointBuffer, PreviewTarget, PtfxManager};

use super::memory::{hash_table_bytes, vec_bytes};
use super::DocumentId;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SimBuildKey {
    pub doc_id: DocumentId,
    pub target: SerialisableTarget,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SerialisableTarget {
    Effect(usize),
    Emitter { effect: usize, event: usize },
    Particle(usize),
    None,
}

impl SerialisableTarget {
    pub fn into_preview(self) -> Option<PreviewTarget> {
        match self {
            SerialisableTarget::Effect(i) => Some(PreviewTarget::Effect(i)),
            SerialisableTarget::Emitter { effect, event } => {
                Some(PreviewTarget::Emitter { effect, event })
            }
            SerialisableTarget::Particle(i) => Some(PreviewTarget::Particle(i)),
            SerialisableTarget::None => None,
        }
    }
}

pub struct SimSession {
    pub manager: PtfxManager,
    pub last_built: Option<SimBuildKey>,
    /// The document the manager's rules were copied from.
    rules_of: Option<DocumentId>,
    /// The rules the loader copied of each particle document not yet previewed.
    pub(in crate::state) prepared: HashMap<DocumentId, Arc<PtxFxList>>,
    last_tick: Option<Instant>,
    pub pending_rebuild: bool,
    pub last_sim_ms: f32,
    pub pinned_effects: Vec<SimBuildKey>,
    pub pin_offsets: HashMap<SimBuildKey, f32>,
    pub collision_bvh: Option<Arc<or_simulation::BvhCollider>>,
    pub sinks: super::sinks::EditorSinks,
}

impl Default for SimSession {
    fn default() -> Self {
        Self {
            manager: PtfxManager::new(),
            last_built: None,
            rules_of: None,
            prepared: HashMap::new(),
            last_tick: None,
            pending_rebuild: false,
            last_sim_ms: 0.0,
            pinned_effects: Vec::new(),
            pin_offsets: HashMap::new(),
            collision_bvh: None,
            sinks: super::sinks::EditorSinks::new(),
        }
    }
}

impl SimSession {
    pub fn step_real_dt(&mut self) -> f32 {
        let now = Instant::now();
        let dt = self
            .last_tick
            .replace(now)
            .map(|t| now.duration_since(t).as_secs_f32())
            .unwrap_or(0.0);
        dt.max(0.0)
    }

    pub fn seek(&mut self, t: f32) {
        self.manager.clock.seek(t);
    }

    /// Has every live effect face a camera at `eye` whose right, up and forward are `basis`.
    pub fn aim(&mut self, eye: glam::Vec3, basis: [glam::Vec3; 3]) {
        let [right, up, forward] = basis;
        self.manager.env.camera_pos = eye;
        let spawned = self.manager.spawned_effects.iter_mut();
        for eff in self.manager.effect.iter_mut().chain(spawned) {
            eff.set_camera_pos(eye);
            eff.set_camera_basis(right, up, forward);
        }
    }

    pub fn needs_rebuild(&self, doc_id: DocumentId, target: &SerialisableTarget) -> bool {
        if self.pending_rebuild {
            return true;
        }
        match &self.last_built {
            Some(k) => k.doc_id != doc_id || &k.target != target,
            None => true,
        }
    }

    /// Build `target` of `asset`; `unedited` while no edit has changed it since it was read.
    pub fn rebuild(
        &mut self,
        doc_id: DocumentId,
        asset: &mut or_io::gta5::PtxFxList,
        target: SerialisableTarget,
        unedited: bool,
    ) {
        let key = SimBuildKey { doc_id, target };
        if !self.pending_rebuild && self.last_built.as_ref() == Some(&key) {
            return;
        }
        // ⚠ The rules are copied only for another document or an edit: copying the whole list on
        // each pick of an effect held that frame 90 to 180 ms.
        let edited = self.pending_rebuild;
        let rules_stale =
            edited || self.manager.asset_snapshot.is_none() || self.rules_of != Some(doc_id);
        self.last_built = Some(key);
        self.pending_rebuild = false;
        let Some(preview) = target.into_preview() else {
            self.manager.clear_effect();
            return;
        };
        let Some(inst) = build(asset, preview) else {
            self.manager.clear_effect();
            return;
        };
        if rules_stale {
            let prepared = (self.prepared.remove(&doc_id)).filter(|_| unedited && !edited);
            let rules = prepared.unwrap_or_else(|| or_simulation::manager::rules_from(asset));
            self.manager.asset_snapshot = Some(rules);
            self.rules_of = Some(doc_id);
        }
        self.manager.set_effect(inst);
        self.manager.spawned_effects.clear();
        for pin in self.pinned_effects.iter().filter(|p| p.doc_id == doc_id) {
            if let Some(preview) = pin.target.into_preview() {
                if let Some(mut inst) = build(asset, preview) {
                    if let Some(off) = self.pin_offsets.get(pin).copied() {
                        if off.abs() > 1e-6 && inst.duration > 0.0 {
                            inst.time_seconds = off.rem_euclid(inst.duration);
                        }
                    }
                    self.manager.spawned_effects.push(inst);
                }
            }
        }
        self.manager.clock.play();
    }

    /// What the simulation keeps: the rules it runs from and those the loader copied, each emitter's particles, the snapshots a seek replays from and the pins.
    pub fn held_bytes(&self) -> usize {
        let manager = &self.manager;
        let rules_bytes =
            |asset: &Arc<PtxFxList>| std::mem::size_of::<PtxFxList>() + asset.heap_bytes();
        let rules = (manager.asset_snapshot.as_ref()).map_or(0, rules_bytes);
        let prepared: usize = self.prepared.values().map(rules_bytes).sum();
        let live: usize = (manager.effect.iter().chain(&manager.spawned_effects))
            .map(effect_bytes)
            .sum();
        let frames: usize = manager.snapshots.iter().map(frame_bytes).sum();
        std::mem::size_of::<PtfxManager>()
            + rules
            + prepared
            + hash_table_bytes::<(DocumentId, Arc<PtxFxList>)>(self.prepared.capacity())
            + live
            + vec_bytes(&manager.spawned_effects)
            + vec_bytes(&manager.snapshots)
            + frames
            + vec_bytes(&self.pinned_effects)
            + hash_table_bytes::<(SimBuildKey, f32)>(self.pin_offsets.capacity())
    }

    pub fn toggle_pin(&mut self, key: SimBuildKey) -> bool {
        if let Some(pos) = self.pinned_effects.iter().position(|p| p == &key) {
            self.pinned_effects.remove(pos);
            self.pending_rebuild = true;
            false
        } else {
            self.pinned_effects.push(key);
            self.pending_rebuild = true;
            true
        }
    }

    pub fn set_pin_offset(&mut self, key: SimBuildKey, offset_seconds: f32) -> f32 {
        let prev = self.pin_offsets.get(&key).copied().unwrap_or(0.0);
        if (prev - offset_seconds).abs() < 1e-6 {
            return prev;
        }
        if offset_seconds.abs() < 1e-6 {
            self.pin_offsets.remove(&key);
        } else {
            self.pin_offsets.insert(key, offset_seconds);
        }
        self.pending_rebuild = true;
        prev
    }

    pub fn pin_offset(&self, key: &SimBuildKey) -> f32 {
        self.pin_offsets.get(key).copied().unwrap_or(0.0)
    }

    pub fn target_from_selection(selection: Option<super::SelectionKey>) -> SerialisableTarget {
        use super::SelectionKey;
        match selection {
            Some(SelectionKey::YptEffect(idx)) => SerialisableTarget::Effect(idx),
            Some(SelectionKey::YptEmitter { effect, emitter }) => SerialisableTarget::Emitter {
                effect,
                event: emitter,
            },
            Some(SelectionKey::YptParticleLib(idx)) => SerialisableTarget::Particle(idx),
            _ => SerialisableTarget::None,
        }
    }

    pub fn forget_doc(&mut self, doc_id: DocumentId) {
        self.prepared.remove(&doc_id);
        if self
            .last_built
            .as_ref()
            .map(|k| k.doc_id == doc_id)
            .unwrap_or(false)
        {
            self.manager.clear_effect();
            self.last_built = None;
        }
        let before = self.pinned_effects.len();
        self.pinned_effects.retain(|p| p.doc_id != doc_id);
        self.pin_offsets.retain(|k, _| k.doc_id != doc_id);
        if self.pinned_effects.len() != before {
            self.pending_rebuild = true;
        }
    }
}

/// A point buffer's columns at their capacity.
///
/// ⚠ Destructured without `..`, so a column the simulation adds does not compile until it counts.
fn points_bytes(points: &PointBuffer) -> usize {
    let PointBuffer {
        init_rotation,
        coln_pos,
        coln_speed,
        coln_normal,
        pause_timer,
        one_over_life,
        emitter_life_ratio,
        playback_rate,
        sort_val,
        flags,
        coln_mtl_id,
        rand_index,
        prev_pos,
        curr_pos,
        spawn_pos,
        matrix_weight,
        curr_vel,
        tex_frame_ratio,
        dimensions,
        curr_rot,
        curr_angle,
        color,
        emissive_intensity,
        tex_frame_a,
        tex_frame_b,
        init_tex_frame,
        alpha_mult,
        is_dead,
        is_broken_trail,
        life_ratio,
        uv_offset,
        evo_values,
        velocity_noise_extra,
        age_atmos_extra,
        colour_tint_extra,
        collision_bounce_extra,
        attractor_orbit_extra,
        prev_in_chain,
        next_in_chain,
        chain_head: _,
        chain_tail: _,
    } = points;
    vec_bytes(init_rotation)
        + vec_bytes(coln_pos)
        + vec_bytes(coln_speed)
        + vec_bytes(coln_normal)
        + vec_bytes(pause_timer)
        + vec_bytes(one_over_life)
        + vec_bytes(emitter_life_ratio)
        + vec_bytes(playback_rate)
        + vec_bytes(sort_val)
        + vec_bytes(flags)
        + vec_bytes(coln_mtl_id)
        + vec_bytes(rand_index)
        + vec_bytes(prev_pos)
        + vec_bytes(curr_pos)
        + vec_bytes(spawn_pos)
        + vec_bytes(matrix_weight)
        + vec_bytes(curr_vel)
        + vec_bytes(tex_frame_ratio)
        + vec_bytes(dimensions)
        + vec_bytes(curr_rot)
        + vec_bytes(curr_angle)
        + vec_bytes(color)
        + vec_bytes(emissive_intensity)
        + vec_bytes(tex_frame_a)
        + vec_bytes(tex_frame_b)
        + vec_bytes(init_tex_frame)
        + vec_bytes(alpha_mult)
        + vec_bytes(is_dead)
        + vec_bytes(is_broken_trail)
        + vec_bytes(life_ratio)
        + vec_bytes(uv_offset)
        + vec_bytes(evo_values)
        + vec_bytes(velocity_noise_extra)
        + vec_bytes(age_atmos_extra)
        + vec_bytes(colour_tint_extra)
        + vec_bytes(collision_bounce_extra)
        + vec_bytes(attractor_orbit_extra)
        + vec_bytes(prev_in_chain)
        + vec_bytes(next_in_chain)
}

/// An emitter: its particles, the rules it was built from and the lists it keeps.
fn emitter_bytes(emitter: &EmitterInst) -> usize {
    let rules = &emitter.rules;
    let spawns: usize = (emitter.pending_spawns.iter())
        .map(|spawn| spawn.effect_rule_name.capacity())
        .sum();
    std::mem::size_of::<EmitterInst>()
        + points_bytes(&emitter.points)
        + rules.rule.heap_bytes()
        + rules.particle.heap_bytes()
        + rules.creation_domain.heap_bytes()
        + rules.velocity_domain.heap_bytes()
        + rules.attractor_domain.heap_bytes()
        + vec_bytes(&rules.behaviours)
        + vec_bytes(&rules.shader_vars)
        + vec_bytes(&emitter.behaviours)
        + vec_bytes(&emitter.pending_spawns)
        + spawns
        + vec_bytes(&emitter.evo_values)
        + vec_bytes(&emitter.pending_liquid_emits)
        + vec_bytes(&emitter.pending_decal_pool_emits)
}

fn effect_bytes(effect: &EffectInst) -> usize {
    let emitters: usize = effect.emitters.iter().map(emitter_bytes).sum();
    std::mem::size_of::<EffectInst>()
        + effect.rule.heap_bytes()
        + vec_bytes(&effect.emitters)
        + emitters
        + vec_bytes(&effect.evo_values)
}

fn states_bytes(states: &Vec<EmitterSnapshot>) -> usize {
    let held: usize = states
        .iter()
        .map(|state| {
            points_bytes(&state.points)
                + vec_bytes(&state.pending_spawns)
                + vec_bytes(&state.evo_values)
        })
        .sum();
    vec_bytes(states) + held
}

fn frame_bytes(frame: &SnapshotFrame) -> usize {
    let spawned: usize = (frame.spawned.iter())
        .map(|child| child.effect_rule_name.capacity() + states_bytes(&child.emitter_states))
        .sum();
    states_bytes(&frame.emitter_states) + vec_bytes(&frame.spawned) + spawned
}
