//! The behaviour callbacks: when a scene's behaviours are created, enabled,
//! updated, told of events and torn down, and what becomes of a failure.
//!
//! The behaviours are objects of the game and stay with the host, which names
//! each by the [`SlotId`] the runtime issued. The [`Driver`] decides the order
//! in which the host is asked to act: the lifecycle of a load, an unload and a
//! spawn, the activation pass, the fixed and variable updates with their
//! profiler zones, the delivery of events to subscribers and the structural
//! boundary. Every step that touches an object the host owns is a call to the
//! host; the bookkeeping is read through an [`Access`] one step at a time, so a
//! behaviour that calls back into the runtime from inside a step never finds it
//! locked.

use voxel_diagnostic::{active, names};

use super::behaviours::Runtime;
use super::slots::{Channel, SlotId};
use super::spawn::{Outcome, SpawnState, SpawnToken};
use crate::{Handle, World};

/// What the host is asked to do with a behaviour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Call {
    /// Mark the behaviour initialized and initialize it.
    Initialize,
    /// Mark the behaviour active and enable it.
    Enable,
    /// Mark the behaviour inactive and disable it.
    Disable,
    /// Disable the behaviour when it is active, then destroy it.
    Teardown,
    /// Free the behaviour's object, leaving its slot to be swept.
    Drop,
    /// Run the fixed update of the current step.
    FixedUpdate,
    /// Run the update of the current frame.
    Update,
    /// Deliver a contact event by its index.
    Contact(u32),
    /// Deliver a voxel destruction event by its index.
    Destruction(u32),
    /// Deliver an animation event by its index.
    AnimationEvent(u32),
    /// Deliver an animation status event by its index.
    AnimationStatus(u32),
}

/// A zone of the profiler the host may also mirror in another profiler.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    /// The behaviours' fixed update.
    FixedUpdate,
    /// The behaviours' update.
    Update,
}

/// Why a host step failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    /// The message of a standard exception; none for anything else, which the
    /// driver never absorbs.
    pub message: Option<String>,
}

/// What the host found for a spawn request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spawn {
    /// There is no payload for the token.
    Unknown,
    /// The parent the request names is gone.
    ParentMissing,
    /// The request can be realized.
    Ready,
}

/// How many events of each kind a step left with the host.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    /// Contact events, or animation events.
    pub first: u32,
    /// Voxel destruction events, or animation status events.
    pub second: u32,
}

/// What became of the behaviours a spawn realized.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spawned {
    /// The id of the first behaviour added; the largest id when none was.
    pub first: SlotId,
    /// The root of the spawned prefab.
    pub root: Handle,
}

/// The actions the driver asks of whoever owns the behaviours and the scene.
pub trait Host {
    /// Performs a call on a behaviour; a behaviour the host no longer has is
    /// skipped.
    fn call(&mut self, id: SlotId, call: Call) -> Result<(), Failure>;
    /// Opens a zone in the host's own profiler.
    fn zone_begin(&mut self, zone: Zone);
    /// Closes the zone last opened.
    fn zone_end(&mut self);
    /// Erases the slots whose objects were dropped.
    fn sweep(&mut self);
    /// Frees every behaviour object.
    fn clear_objects(&mut self);
    /// Advances the scene's animations and keeps the events they fired.
    fn advance_animations(&mut self) -> Counts;
    /// Advances the scene's particles.
    fn advance_particles(&mut self);
    /// Gathers the step's contacts and voxel body splits into events.
    fn collect_events(&mut self) -> Counts;
    /// Forgets the animation events kept for delivery.
    fn clear_animation_events(&mut self);
    /// Destroys the entities queued for destruction.
    fn flush_destroy_queue(&mut self) -> Result<(), Failure>;
    /// Takes the queued scene replacement and stages it for loading; returns
    /// whether there was one.
    fn take_replacement(&mut self) -> bool;
    /// Forgets the payload of a spawn request.
    fn forget_spawn(&mut self, token: SpawnToken);
    /// Takes the payload of a spawn request and checks its parent.
    fn begin_spawn(&mut self, token: SpawnToken) -> Spawn;
    /// Realizes the request taken last and constructs its behaviours.
    fn realize_spawn(&mut self) -> Result<Spawned, Failure>;
    /// Keeps what the last spawn realized.
    fn commit_spawn(&mut self);
    /// Validates the staged scene; returns whether it has errors. A queued
    /// scene records its problems only when it has errors.
    fn validate_staged(&mut self, queued: bool) -> bool;
    /// Keeps the staged scene as the replacement for the next boundary.
    fn store_queued(&mut self);
    /// Realizes the staged scene.
    fn realize_staged(&mut self) -> Result<(), Failure>;
    /// Constructs the behaviours of the realization and returns the id of the
    /// first, or the largest id when none was constructed.
    fn construct(&mut self) -> Result<SlotId, Failure>;
    /// Destroys the realization of the loaded scene.
    fn destroy_realization(&mut self);
    /// Destroys every spawned realization and the loaded scene's.
    fn unload_scene(&mut self);
    /// Forgets the diagnostics, the error, the events and the spawn payloads.
    fn clear_state(&mut self);
    /// Sets the error text; empty clears it.
    fn set_error(&mut self, text: &str);
    /// Tells the host that the last failure was absorbed.
    fn handled(&mut self);
}

/// Reads the runtime's bookkeeping one step at a time.
pub trait Access {
    /// Runs `action` on the runtime and the entity world; none when either is
    /// gone.
    fn with<R>(&self, action: impl FnOnce(&mut Runtime, &World) -> R) -> Option<R>;
}

/// Drives the behaviours of one scene.
pub struct Driver<'a, A: Access> {
    /// The bookkeeping.
    access: &'a A,
}

/// The profiler zones of the driver as opened on the recorder.
struct Scope(i32);

impl Scope {
    /// Opens a zone of the given name.
    fn begin(name: &str) -> Self {
        Self(active::begin_scope(names::intern(name)))
    }
}

impl Drop for Scope {
    /// Closes the zone when one was recorded.
    fn drop(&mut self) {
        if self.0 != -1 {
            active::end_scope(self.0);
        }
    }
}

impl<'a, A: Access> Driver<'a, A> {
    /// Creates a driver over the bookkeeping.
    pub const fn new(access: &'a A) -> Self {
        Self { access }
    }

    /// Reads the runtime; `fallback` when it is gone.
    fn read<R>(&self, fallback: R, action: impl FnOnce(&mut Runtime, &World) -> R) -> R {
        self.access.with(action).unwrap_or(fallback)
    }

    /// Runs `call` on each behaviour of `ids`, accumulating profiler time per
    /// component type while a frame is recorded.
    fn run<H: Host>(&self, host: &mut H, ids: &[SlotId], call: Call) -> Result<(), Failure> {
        if !active::profiling() {
            for &id in ids {
                host.call(id, call)?;
            }
            return Ok(());
        }
        let mut zones: Vec<(u32, i32)> = Vec::new();
        for &id in ids {
            let Some(name) = self.read(None, |runtime, _| runtime.profile_name(id)) else {
                continue;
            };
            let zone = if let Some(&(_, zone)) = zones.iter().find(|(known, _)| *known == name) {
                zone
            } else {
                let zone = active::begin_scope(name);
                active::end_scope(zone);
                zones.push((name, zone));
                zone
            };
            active::resume_zone(zone);
            let begin = active::now_ms();
            host.call(id, call)?;
            active::suspend_zone(zone, active::now_ms() - begin);
        }
        Ok(())
    }

    /// Enables or disables each initialized behaviour to match its enabled flag
    /// and its entity's activity in the hierarchy.
    pub fn refresh_activation<H: Host>(&self, host: &mut H) -> Result<(), Failure> {
        let mut cursor = 0;
        while let Some((id, now_active)) = self.read(None, |runtime, world| {
            runtime.next_activation(world, &mut cursor)
        }) {
            host.call(
                id,
                if now_active {
                    Call::Enable
                } else {
                    Call::Disable
                },
            )?;
        }
        Ok(())
    }

    /// Disables, destroys and unsubscribes a behaviour; its slot stays.
    fn teardown<H: Host>(&self, host: &mut H, id: SlotId) -> Result<(), Failure> {
        host.call(id, Call::Teardown)?;
        self.read((), |runtime, _| runtime.forget(id));
        Ok(())
    }

    /// Tears down every behaviour in reverse creation order and clears the
    /// behaviours and subscribers.
    pub fn teardown_all<H: Host>(&self, host: &mut H) -> Result<(), Failure> {
        let ids = self.read(Vec::new(), |runtime, _| runtime.ids_from(0));
        for &id in ids.iter().rev() {
            self.teardown(host, id)?;
        }
        host.clear_objects();
        self.read((), |runtime, _| runtime.clear_behaviours());
        Ok(())
    }

    /// Initializes the behaviours from an id onward, then refreshes
    /// activation.
    fn initialize_from<H: Host>(&self, host: &mut H, first: SlotId) -> Result<(), Failure> {
        let ids = self.read(Vec::new(), |runtime, _| {
            runtime.initialize_from(first);
            runtime.ids_from(first)
        });
        for id in ids {
            host.call(id, Call::Initialize)?;
        }
        self.refresh_activation(host)
    }

    /// Tears down and removes the behaviours from an id onward.
    fn discard_from<H: Host>(&self, host: &mut H, first: SlotId) -> Result<(), Failure> {
        let ids = self.read(Vec::new(), |runtime, _| runtime.ids_from(first));
        for &id in ids.iter().rev() {
            self.teardown(host, id)?;
            host.call(id, Call::Drop)?;
            self.read((), |runtime, _| runtime.release(id));
        }
        host.sweep();
        Ok(())
    }

    /// Tears down and removes the behaviours whose entities are, or descend
    /// from, entities queued for destruction.
    fn drop_destroyed<H: Host>(&self, host: &mut H) -> Result<(), Failure> {
        let doomed = self.read(Vec::new(), |runtime, world| runtime.doomed(world));
        for &id in &doomed {
            self.teardown(host, id)?;
            host.call(id, Call::Drop)?;
        }
        for &id in &doomed {
            self.read((), |runtime, _| runtime.release(id));
        }
        host.sweep();
        Ok(())
    }

    /// Records what became of a spawn request.
    fn resolve(&self, token: SpawnToken, state: SpawnState, root: Handle, message: &str) {
        self.read((), |runtime, _| {
            runtime.resolve_spawn(
                token,
                Outcome {
                    state,
                    root,
                    message: message.to_owned(),
                },
            );
        });
    }

    /// Delivers the events a step kept to the active subscribers of a channel,
    /// one call per subscriber and event.
    fn deliver<H: Host>(
        &self,
        host: &mut H,
        channel: Channel,
        count: u32,
        call: fn(u32) -> Call,
    ) -> Result<(), Failure> {
        let listening = self.read(Vec::new(), |runtime, _| runtime.listening(channel));
        for id in listening {
            for index in 0..count {
                host.call(id, call(index))?;
            }
        }
        Ok(())
    }

    /// Delivers the animation events, then the status changes, to each active
    /// animation subscriber in turn.
    fn deliver_animation<H: Host>(&self, host: &mut H, counts: Counts) -> Result<(), Failure> {
        let listening = self.read(Vec::new(), |runtime, _| {
            runtime.listening(Channel::Animation)
        });
        for id in listening {
            for index in 0..counts.first {
                host.call(id, Call::AnimationEvent(index))?;
            }
            for index in 0..counts.second {
                host.call(id, Call::AnimationStatus(index))?;
            }
        }
        Ok(())
    }

    /// Runs the fixed update of the runnable behaviours.
    pub fn fixed_update<H: Host>(&self, host: &mut H) -> Result<(), Failure> {
        let scope = Scope::begin("behaviour fixed update");
        host.zone_begin(Zone::FixedUpdate);
        let runnable = self.read(Vec::new(), |runtime, _| runtime.runnable());
        let outcome = self.run(host, &runnable, Call::FixedUpdate);
        host.zone_end();
        drop(scope);
        outcome
    }

    /// Delivers the contacts and voxel destruction events of a physics step.
    pub fn after_physics_step<H: Host>(&self, host: &mut H) -> Result<(), Failure> {
        let counts = host.collect_events();
        self.deliver(host, Channel::Contacts, counts.first, Call::Contact)?;
        self.deliver(host, Channel::Destruction, counts.second, Call::Destruction)
    }

    /// Runs a frame: activation, animation and its events, the behaviours'
    /// update and the particles.
    pub fn update<H: Host>(&self, host: &mut H) -> Result<(), Failure> {
        self.refresh_activation(host)?;
        host.clear_animation_events();
        if self.read(false, |runtime, _| runtime.animating()) {
            let counts = host.advance_animations();
            self.deliver_animation(host, counts)?;
        }
        {
            let scope = Scope::begin("behaviour update");
            host.zone_begin(Zone::Update);
            if active::profiling() {
                let behaviours = self.read(0, |runtime, _| runtime.len());
                active::counter(names::intern("scene/behaviours"), behaviours as f64);
            }
            let runnable = self.read(Vec::new(), |runtime, _| runtime.runnable());
            let outcome = self.run(host, &runnable, Call::Update);
            host.zone_end();
            drop(scope);
            outcome?;
        }
        if self.read(false, |runtime, _| runtime.playing_particles()) {
            host.advance_particles();
        }
        Ok(())
    }

    /// Loads the staged scene: validates it, realizes it, constructs and
    /// initializes its behaviours. A failure of a standard exception unloads
    /// what was built and is kept as the error.
    pub fn load<H: Host>(&self, host: &mut H) -> Result<(), Failure> {
        self.unload(host)?;
        if host.validate_staged(false) {
            host.set_error("the scene did not validate");
            return Ok(());
        }
        let built = host
            .realize_staged()
            .and_then(|()| host.construct())
            .and_then(|first| self.initialize_from(host, first));
        match built {
            Ok(()) => {
                self.read((), |runtime, _| runtime.set_loaded(true));
                host.set_error("");
                Ok(())
            }
            Err(Failure {
                message: Some(message),
            }) => {
                host.handled();
                self.teardown_all(host)?;
                host.destroy_realization();
                self.read((), |runtime, _| runtime.set_loaded(false));
                host.set_error(&message);
                Ok(())
            }
            Err(other) => Err(other),
        }
    }

    /// Validates a scene and keeps it as the replacement for the next
    /// structural boundary.
    pub fn queue_scene<H: Host>(&self, host: &mut H) {
        if host.validate_staged(true) {
            host.set_error("the queued scene did not validate");
            return;
        }
        host.store_queued();
    }

    /// Unloads the scene: tears the behaviours down and destroys everything
    /// the scene and its spawns realized.
    pub fn unload<H: Host>(&self, host: &mut H) -> Result<(), Failure> {
        self.teardown_all(host)?;
        host.unload_scene();
        self.read((), |runtime, _| runtime.set_loaded(false));
        host.clear_state();
        self.read((), |runtime, _| runtime.clear_spawns());
        Ok(())
    }

    /// Realizes one spawn request and initializes its behaviours; a failure of
    /// a standard exception discards what was constructed.
    fn spawn<H: Host>(&self, host: &mut H, token: SpawnToken) -> Result<(), Failure> {
        match host.begin_spawn(token) {
            Spawn::Unknown => {
                self.resolve(
                    token,
                    SpawnState::Failed,
                    Handle::default(),
                    "unknown spawn request",
                );
                return Ok(());
            }
            Spawn::ParentMissing => {
                self.resolve(
                    token,
                    SpawnState::Failed,
                    Handle::default(),
                    "the spawn parent no longer exists",
                );
                return Ok(());
            }
            Spawn::Ready => {}
        }
        let realized = host.realize_spawn().and_then(|spawned| {
            if let Err(failure) = self.initialize_from(host, spawned.first) {
                if failure.message.is_some() {
                    host.handled();
                }
                self.discard_from(host, spawned.first)?;
                return Err(failure);
            }
            Ok(spawned)
        });
        match realized {
            Ok(spawned) => {
                self.resolve(token, SpawnState::Succeeded, spawned.root, "");
                host.commit_spawn();
                Ok(())
            }
            Err(Failure {
                message: Some(message),
            }) => {
                host.handled();
                self.resolve(token, SpawnState::Failed, Handle::default(), &message);
                Ok(())
            }
            Err(other) => Err(other),
        }
    }

    /// The structural boundary: drops the behaviours of dying entities, flushes
    /// the destroy queue, then either replaces the scene or realizes the queued
    /// spawns.
    pub fn structural_boundary<H: Host>(&self, host: &mut H) -> Result<(), Failure> {
        let tokens = self.read(Vec::new(), |runtime, _| runtime.take_spawns());
        let replacing = host.take_replacement();
        if active::profiling() {
            active::counter(names::intern("scene/spawns"), tokens.len() as f64);
        }
        self.drop_destroyed(host)?;
        host.flush_destroy_queue()?;
        if replacing {
            for token in tokens {
                self.resolve(
                    token,
                    SpawnState::Failed,
                    Handle::default(),
                    "the scene was replaced",
                );
                host.forget_spawn(token);
            }
            return self.load(host);
        }
        for token in tokens {
            self.spawn(host, token)?;
        }
        self.refresh_activation(host)
    }
}
