//! The runtime: behaviours, subscriptions and spawns, joined with the entity
//! world that tells which behaviours are active and which are dying.

use super::slots::{Channel, Entry, SlotId, Slots};
use super::spawn::{Outcome, SpawnToken, Spawns};
use crate::{Handle, World};

/// The bookkeeping of a scene's behaviours.
#[derive(Debug)]
pub struct Runtime {
    /// The behaviours and their subscriptions.
    slots: Slots,
    /// The spawn requests.
    spawns: Spawns,
    /// Whether animations advance.
    animating: bool,
    /// Whether particles play.
    playing_particles: bool,
    /// Whether a scene is loaded.
    loaded: bool,
}

impl Default for Runtime {
    /// A runtime with nothing loaded that animates and plays particles.
    fn default() -> Self {
        Self {
            slots: Slots::default(),
            spawns: Spawns::default(),
            animating: true,
            playing_particles: true,
            loaded: false,
        }
    }
}

impl Runtime {
    /// Creates an empty runtime.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a batch of behaviours, ordered among themselves, and returns the
    /// ids in the order the entries were given.
    pub fn add(&mut self, entries: &[Entry]) -> Vec<SlotId> {
        self.slots.add(entries)
    }

    /// The number of behaviours.
    pub fn len(&self) -> usize {
        self.slots.len()
    }

    /// Whether there are no behaviours.
    pub fn is_empty(&self) -> bool {
        self.slots.len() == 0
    }

    /// Marks every behaviour from an id onward initialized.
    pub fn initialize_from(&mut self, first: SlotId) {
        self.slots.initialize_from(first);
    }

    /// Sets whether a behaviour asks to be enabled.
    pub fn set_enabled(&mut self, id: SlotId, enabled: bool) {
        if let Some(slot) = self.slots.get_mut(id) {
            slot.enabled = enabled;
        }
    }

    /// Finds the next initialized behaviour, from a position in execution order,
    /// whose activity differs from what its flag and its entity ask for, and
    /// records the change. Returns the behaviour and whether it is now active.
    ///
    /// The cursor moves past the behaviour found, or to the end. The state is
    /// read when the behaviour is reached, so a callback that changed an entity
    /// or a flag for a later behaviour is seen.
    pub fn next_activation(&mut self, world: &World, cursor: &mut usize) -> Option<(SlotId, bool)> {
        while let Some(slot) = self.slots.all_mut().get_mut(*cursor) {
            *cursor += 1;
            if !slot.initialized {
                continue;
            }
            let wanted = slot.enabled
                && world
                    .get(slot.entity)
                    .is_some_and(|entity| entity.active_in_hierarchy);
            if wanted != slot.active {
                slot.active = wanted;
                return Some((slot.id, wanted));
            }
        }
        None
    }

    /// The initialized, active behaviours in execution order.
    pub fn runnable(&self) -> Vec<SlotId> {
        self.slots
            .all()
            .iter()
            .filter(|slot| slot.initialized && slot.active)
            .map(|slot| slot.id)
            .collect()
    }

    /// The ids of the behaviours from an id onward, in execution order.
    pub fn ids_from(&self, first: SlotId) -> Vec<SlotId> {
        self.slots
            .all()
            .iter()
            .filter(|slot| slot.id >= first)
            .map(|slot| slot.id)
            .collect()
    }

    /// The profiler name of a behaviour's component type; none for an id that
    /// names no behaviour.
    pub fn profile_name(&self, id: SlotId) -> Option<u32> {
        self.slots.get(id).map(|slot| slot.profile_name)
    }

    /// Subscribes a behaviour to events, once.
    pub fn subscribe(&mut self, kind: Channel, id: SlotId) {
        self.slots.subscribe(kind, id);
    }

    /// The active subscribers of a kind, in the order they subscribed.
    pub fn listening(&self, kind: Channel) -> Vec<SlotId> {
        self.slots.listening(kind)
    }

    /// Removes a behaviour from every list of subscribers.
    pub fn forget(&mut self, id: SlotId) {
        self.slots.forget(id);
    }

    /// Removes a behaviour and its subscriptions.
    pub fn release(&mut self, id: SlotId) {
        self.slots.release(id);
    }

    /// Removes every behaviour and subscription.
    pub fn clear_behaviours(&mut self) {
        self.slots.clear();
    }

    /// The behaviours that die with the entities queued for destruction, latest
    /// first: those whose entity is gone, is queued or has a queued ancestor.
    pub fn doomed(&self, world: &World) -> Vec<SlotId> {
        let queued: Vec<Handle> = world
            .destroy_queue()
            .iter()
            .copied()
            .filter(|&handle| world.contains(handle))
            .collect();
        self.slots
            .all()
            .iter()
            .rev()
            .filter(|slot| {
                let mut current = slot.entity;
                if !world.contains(current) {
                    return true;
                }
                while let Some(entity) = world.get(current) {
                    if queued.contains(&current) {
                        return true;
                    }
                    current = entity.parent;
                }
                false
            })
            .map(|slot| slot.id)
            .collect()
    }

    /// The behaviour implementing a component.
    pub fn find_component(&self, component: (u64, u64)) -> Option<SlotId> {
        self.slots
            .all()
            .iter()
            .find(|slot| slot.component == component)
            .map(|slot| slot.id)
    }

    /// The behaviours of a type on an entity.
    pub fn find(&self, entity: Handle, kind: &str) -> Vec<SlotId> {
        self.slots
            .all()
            .iter()
            .filter(|slot| slot.entity == entity && slot.kind == kind)
            .map(|slot| slot.id)
            .collect()
    }

    /// Queues a spawn request and returns its token.
    pub fn request_spawn(&mut self) -> SpawnToken {
        self.spawns.request()
    }

    /// How many tokens wait for the boundary.
    pub fn pending_spawns(&self) -> usize {
        self.spawns.pending()
    }

    /// Takes the tokens waiting for the boundary, oldest first.
    pub fn take_spawns(&mut self) -> Vec<SpawnToken> {
        self.spawns.take_pending()
    }

    /// Records what became of a request.
    pub fn resolve_spawn(&mut self, token: SpawnToken, outcome: Outcome) {
        self.spawns.resolve(token, outcome);
    }

    /// What became of a request.
    pub fn spawn_result(&self, token: SpawnToken) -> Outcome {
        self.spawns.result(token)
    }

    /// Forgets the requests and results.
    pub fn clear_spawns(&mut self) {
        self.spawns.clear();
    }

    /// Sets whether a scene is loaded.
    pub fn set_loaded(&mut self, loaded: bool) {
        self.loaded = loaded;
    }

    /// Whether a scene is loaded.
    pub fn loaded(&self) -> bool {
        self.loaded
    }

    /// Sets whether animations advance.
    pub fn set_animating(&mut self, animating: bool) {
        self.animating = animating;
    }

    /// Whether animations advance.
    pub fn animating(&self) -> bool {
        self.animating
    }

    /// Sets whether particles play.
    pub fn set_playing_particles(&mut self, playing: bool) {
        self.playing_particles = playing;
    }

    /// Whether particles play.
    pub fn playing_particles(&self) -> bool {
        self.playing_particles
    }
}
