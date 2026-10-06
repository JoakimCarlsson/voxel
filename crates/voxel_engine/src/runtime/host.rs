//! The host the behaviour driver asks to act: it calls the behaviours, advances
//! the scene's animations and particles, collects the physics events and loads,
//! replaces and spawns scenes.

mod construct;

use std::cell::RefCell;
use std::mem;

use voxel_assets::AssetLibrary;
use voxel_document::{
    EntityDocument, Guid, PrefabInstanceRecord, SceneAsset, has_errors, validate_document,
};
use voxel_input::State as InputState;
use voxel_scene::{
    Access, Call, Counts, Driver, Failure, Host, Runtime as Bookkeeping, SlotId, Spawn, SpawnToken,
    Spawned, World, Zone,
};
use voxel_stage::{
    Context, Realization, default_config, destroy_realization, realize_document, realize_scene,
};

use super::{Runtime, SpawnRequest};
use crate::Scene;
use crate::behavior::{Behavior, BehaviorContext, Identity};
use crate::error::{EngineError, EngineResult};
use crate::timing::{FixedFrameInfo, FrameInfo};

/// One step of the driver a runtime call performs.
#[derive(Clone, Copy, Debug)]
pub(super) enum Step {
    /// Loads the staged scene.
    Load,
    /// Validates the staged scene and keeps it for the next boundary.
    Queue,
    /// Unloads the scene.
    Unload,
    /// Tears every behaviour down.
    Teardown,
    /// Runs the behaviours' fixed update.
    FixedUpdate(FixedFrameInfo),
    /// Delivers the physics step's events.
    PhysicsEvents,
    /// Runs a frame's update.
    Update(FrameInfo),
    /// Runs the structural boundary.
    StructuralBoundary,
}

/// The scene asset a step works on.
pub(super) enum Staged<'a> {
    /// There is none.
    None,
    /// An asset the caller keeps.
    Borrowed(&'a SceneAsset),
    /// An asset the step owns, because it outlives the call when it is queued.
    Owned(Box<SceneAsset>),
}

impl Staged<'_> {
    /// The asset, when there is one.
    fn get(&self) -> Option<&SceneAsset> {
        match self {
            Staged::None => None,
            Staged::Borrowed(asset) => Some(asset),
            Staged::Owned(asset) => Some(asset),
        }
    }
}

/// What the driver reads of the runtime between two host calls: the bookkeeping
/// and the entity world of the scene.
struct Bookkeeper<'a, 'b> {
    /// The bookkeeping.
    book: &'a RefCell<Bookkeeping>,
    /// The scene whose world tells which behaviours are active or dying.
    scene: &'a RefCell<&'b mut Scene>,
}

impl Access for Bookkeeper<'_, '_> {
    /// Runs `action` on the bookkeeping and the world; none when either is
    /// borrowed, which a call between two host calls never finds.
    fn with<R>(&self, action: impl FnOnce(&mut Bookkeeping, &World) -> R) -> Option<R> {
        let mut book = self.book.try_borrow_mut().ok()?;
        let scene = self.scene.try_borrow().ok()?;
        Some(action(&mut book, scene.world()))
    }
}

/// A failure the driver is to treat as absorbable, with its message.
fn failure(error: impl Into<EngineError>) -> Failure {
    Failure {
        message: Some(error.into().message().to_owned()),
    }
}

/// The error a failure of the driver reports.
fn error_of(failure: Failure) -> EngineError {
    EngineError::new(
        failure
            .message
            .unwrap_or_else(|| "the scene runtime failed".to_owned()),
    )
}

/// The runtime, scene and assets one step of the driver acts on.
pub(super) struct Hosting<'a, 'b> {
    /// The runtime that owns the behaviours.
    runtime: &'a mut Runtime,
    /// The bookkeeping, shared with the driver.
    book: &'a RefCell<Bookkeeping>,
    /// The scene, shared with the driver.
    scene: &'a RefCell<&'b mut Scene>,
    /// The assets of the project.
    assets: &'a mut AssetLibrary,
    /// The input state of the frame.
    input: &'a InputState,
    /// The asset a load or a queue works on.
    staged: Staged<'a>,
    /// The frame an update works on.
    frame: FrameInfo,
    /// The fixed step a fixed update works on.
    fixed: FixedFrameInfo,
    /// The spawn request taken last.
    taking: Option<SpawnRequest>,
    /// What the spawn realized, until it is committed.
    spawn_realized: Option<Realization>,
    /// The error text the step set last, when it set one.
    reported: Option<String>,
}

impl<'a, 'b> Hosting<'a, 'b> {
    /// Binds a step to the objects it acts on.
    pub(super) fn new(
        runtime: &'a mut Runtime,
        book: &'a RefCell<Bookkeeping>,
        scene: &'a RefCell<&'b mut Scene>,
        assets: &'a mut AssetLibrary,
        input: &'a InputState,
        staged: Staged<'a>,
    ) -> Self {
        Self {
            runtime,
            book,
            scene,
            assets,
            input,
            staged,
            frame: FrameInfo::default(),
            fixed: FixedFrameInfo::default(),
            taking: None,
            spawn_realized: None,
            reported: None,
        }
    }

    /// Performs a step with the driver and answers the error text it reported.
    ///
    /// # Errors
    ///
    /// The failure of a behaviour or of the scene.
    pub(super) fn perform(&mut self, step: Step) -> Result<Option<String>, EngineError> {
        let access = Bookkeeper {
            book: self.book,
            scene: self.scene,
        };
        let driver = Driver::new(&access);
        let outcome = match step {
            Step::Load => driver.load(self),
            Step::Queue => {
                driver.queue_scene(self);
                Ok(())
            }
            Step::Unload => driver.unload(self),
            Step::Teardown => driver.teardown_all(self),
            Step::FixedUpdate(fixed) => {
                self.fixed = fixed;
                driver.fixed_update(self)
            }
            Step::PhysicsEvents => driver.after_physics_step(self),
            Step::Update(frame) => {
                self.frame = frame;
                driver.update(self)
            }
            Step::StructuralBoundary => {
                let outcome = driver.structural_boundary(self);
                self.abandon_spawn();
                outcome
            }
        };
        outcome.map_err(error_of)?;
        Ok(self.reported.take())
    }

    /// Destroys what a spawn realized and never committed.
    fn abandon_spawn(&mut self) {
        if let Some(realized) = self.spawn_realized.take() {
            destroy_realization(&mut self.scene.borrow_mut(), &realized);
        }
    }

    /// Calls a behaviour, taking it out of the runtime so that the callback can
    /// be handed the runtime. A behaviour the runtime no longer has is skipped.
    fn invoke(
        &mut self,
        id: SlotId,
        active: Option<bool>,
        action: impl FnOnce(&mut dyn Behavior, &mut BehaviorContext<'_>) -> EngineResult,
    ) -> Result<(), Failure> {
        let Some(slot) = self.runtime.slot_mut(id) else {
            return Ok(());
        };
        let Some(mut behavior) = slot.behavior.take() else {
            return Ok(());
        };
        if let Some(active) = active {
            slot.active = active;
        }
        let identity = Identity {
            id,
            entity: slot.entity,
            component: slot.component,
            enabled: slot.enabled,
        };
        let outcome = {
            let mut scene = self.scene.borrow_mut();
            let mut context = BehaviorContext::new(
                identity,
                &mut scene,
                &mut *self.runtime,
                &mut *self.assets,
                self.input,
            );
            action(&mut *behavior, &mut context)
        };
        if let Some(slot) = self.runtime.slot_mut(id).filter(|slot| !slot.dropped) {
            slot.behavior = Some(behavior);
        }
        outcome.map_err(failure)
    }

    /// Disables, when it is active, and destroys a behaviour.
    fn teardown(&mut self, id: SlotId) -> Result<(), Failure> {
        let active = self
            .runtime
            .slot(id)
            .is_some_and(|slot| slot.active && slot.behavior.is_some());
        if active {
            self.invoke(id, Some(false), |behavior, context| {
                behavior.disable(context)
            })?;
        }
        self.invoke(id, None, |behavior, context| behavior.destroy(context))
    }

    /// Realizes the prefab a spawn request names and constructs its behaviours.
    fn realize_request(&mut self, request: &SpawnRequest) -> Result<Spawned, Failure> {
        let instance = PrefabInstanceRecord {
            id: Guid::generate(),
            name: request.name.clone(),
            transform: request.transform,
            prefab: request.prefab.clone(),
            overrides: request.overrides.clone(),
            ..PrefabInstanceRecord::default()
        };
        let mut config = default_config();
        config.parent = request.parent;
        config.create_root = false;
        let holder = EntityDocument {
            instances: vec![instance.clone()],
            ..EntityDocument::default()
        };
        let realized = {
            let mut scene = self.scene.borrow_mut();
            let mut context = Context {
                assets: &mut *self.assets,
                registry: self.runtime.registry.schemas(),
            };
            realize_document(&mut scene, &mut context, &holder, &config).map_err(failure)?
        };
        let first_new = self.runtime.behaviors.len();
        match self.construct_batch(&realized) {
            Ok(first) => {
                let root = realized
                    .realized_entity(&[], instance.id)
                    .unwrap_or_default();
                self.spawn_realized = Some(realized);
                Ok(Spawned { first, root })
            }
            Err(error) => {
                self.discard_constructed(first_new);
                destroy_realization(&mut self.scene.borrow_mut(), &realized);
                Err(failure(error))
            }
        }
    }

    /// Drops the behaviours from a position onward without calling them, and
    /// forgets them in the bookkeeping.
    fn discard_constructed(&mut self, from: usize) {
        let removed = self.runtime.behaviors.split_off(from);
        let mut book = self.book.borrow_mut();
        for slot in removed {
            book.release(slot.id);
        }
    }
}

impl Host for Hosting<'_, '_> {
    /// Performs a call on a behaviour; a behaviour the runtime no longer has is
    /// skipped.
    fn call(&mut self, id: SlotId, call: Call) -> Result<(), Failure> {
        match call {
            Call::Initialize => {
                self.invoke(id, None, |behavior, context| behavior.initialize(context))
            }
            Call::Enable => {
                self.invoke(id, Some(true), |behavior, context| behavior.enable(context))
            }
            Call::Disable => self.invoke(id, Some(false), |behavior, context| {
                behavior.disable(context)
            }),
            Call::Teardown => self.teardown(id),
            Call::Drop => {
                if let Some(slot) = self.runtime.slot_mut(id) {
                    slot.behavior = None;
                    slot.dropped = true;
                }
                Ok(())
            }
            Call::FixedUpdate => {
                let frame = self.fixed;
                self.invoke(id, None, |behavior, context| {
                    behavior.fixed_update(context, &frame)
                })
            }
            Call::Update => {
                let frame = self.frame;
                self.invoke(id, None, |behavior, context| {
                    behavior.update(context, &frame)
                })
            }
            Call::Contact(index) => {
                let Some(event) = self.runtime.contacts.get(index as usize).copied() else {
                    return Ok(());
                };
                self.invoke(id, None, |behavior, context| {
                    behavior.contact(context, &event)
                })
            }
            Call::Destruction(index) => {
                let Some(event) = self.runtime.destructions.get(index as usize).copied() else {
                    return Ok(());
                };
                self.invoke(id, None, |behavior, context| {
                    behavior.voxel_destruction(context, &event)
                })
            }
            Call::AnimationEvent(index) => {
                let Some(event) = self.runtime.animation_events.get(index as usize).cloned() else {
                    return Ok(());
                };
                self.invoke(id, None, |behavior, context| {
                    behavior.animation_event(context, &event)
                })
            }
            Call::AnimationStatus(index) => {
                let Some(event) = self
                    .runtime
                    .animation_status_events
                    .get(index as usize)
                    .cloned()
                else {
                    return Ok(());
                };
                self.invoke(id, None, |behavior, context| {
                    behavior.animation_status(context, &event)
                })
            }
        }
    }

    /// Opens no zone: the driver records its own in the profiler.
    fn zone_begin(&mut self, _zone: Zone) {}

    /// Closes no zone: the driver records its own in the profiler.
    fn zone_end(&mut self) {}

    /// Erases the slots whose behaviours were dropped.
    fn sweep(&mut self) {
        self.runtime.behaviors.retain(|slot| !slot.dropped);
    }

    /// Frees every behaviour.
    fn clear_objects(&mut self) {
        self.runtime.behaviors.clear();
    }

    /// Advances the scene's animations and keeps the events they fired.
    fn advance_animations(&mut self) -> Counts {
        let mut scene = self.scene.borrow_mut();
        scene.advance_animations(self.frame.delta_seconds);
        self.runtime.animation_events = scene.animation_events().to_vec();
        self.runtime.animation_status_events = scene.animation_status_events().to_vec();
        Counts {
            first: u32::try_from(self.runtime.animation_events.len()).unwrap_or(u32::MAX),
            second: u32::try_from(self.runtime.animation_status_events.len()).unwrap_or(u32::MAX),
        }
    }

    /// Advances the scene's particles.
    fn advance_particles(&mut self) {
        self.scene
            .borrow_mut()
            .advance_particles(self.frame.delta_seconds);
    }

    /// Gathers the step's contacts and voxel body splits into events.
    fn collect_events(&mut self) -> Counts {
        let scene = self.scene.borrow();
        self.runtime.contacts = scene.contact_events();
        self.runtime.destructions = scene.voxel_destruction_events();
        Counts {
            first: u32::try_from(self.runtime.contacts.len()).unwrap_or(u32::MAX),
            second: u32::try_from(self.runtime.destructions.len()).unwrap_or(u32::MAX),
        }
    }

    /// Forgets the animation events kept for delivery.
    fn clear_animation_events(&mut self) {
        self.runtime.animation_events.clear();
        self.runtime.animation_status_events.clear();
    }

    /// Destroys the entities queued for destruction.
    fn flush_destroy_queue(&mut self) -> Result<(), Failure> {
        self.scene
            .borrow_mut()
            .flush_destroy_queue()
            .map_err(failure)
    }

    /// Takes the queued scene replacement and stages it for loading.
    fn take_replacement(&mut self) -> bool {
        self.staged = match self.runtime.pending_scene.take() {
            Some(asset) => Staged::Owned(asset),
            None => Staged::None,
        };
        !matches!(self.staged, Staged::None)
    }

    /// Forgets the payload of a spawn request.
    fn forget_spawn(&mut self, token: SpawnToken) {
        self.runtime.spawn_requests.remove(&token);
    }

    /// Takes the payload of a spawn request and checks its parent.
    fn begin_spawn(&mut self, token: SpawnToken) -> Spawn {
        self.abandon_spawn();
        let Some(request) = self.runtime.spawn_requests.remove(&token) else {
            return Spawn::Unknown;
        };
        let parent_missing =
            request.parent.is_valid() && !self.scene.borrow().has_entity(request.parent);
        self.taking = Some(request);
        if parent_missing {
            Spawn::ParentMissing
        } else {
            Spawn::Ready
        }
    }

    /// Realizes the request taken last and constructs its behaviours.
    fn realize_spawn(&mut self) -> Result<Spawned, Failure> {
        let Some(request) = self.taking.take() else {
            return Err(failure("no spawn request was taken"));
        };
        self.realize_request(&request)
    }

    /// Keeps what the last spawn realized.
    fn commit_spawn(&mut self) {
        if let Some(realized) = self.spawn_realized.take() {
            self.runtime.spawned.push(realized);
        }
    }

    /// Validates the staged scene; a queued scene records its problems only when
    /// it has errors.
    fn validate_staged(&mut self, queued: bool) -> bool {
        let Some(asset) = self.staged.get() else {
            return false;
        };
        let problems =
            validate_document(&asset.content, self.runtime.registry.schemas().schema_set());
        let failed = has_errors(&problems);
        if !queued || failed {
            self.runtime
                .diagnostics
                .extend(problems.into_iter().map(|problem| problem.message));
        }
        failed
    }

    /// Keeps the staged scene as the replacement for the next boundary.
    fn store_queued(&mut self) {
        if let Staged::Owned(asset) = mem::replace(&mut self.staged, Staged::None) {
            self.runtime.pending_scene = Some(asset);
        }
    }

    /// Realizes the staged scene.
    fn realize_staged(&mut self) -> Result<(), Failure> {
        let Some(asset) = self.staged.get() else {
            return Err(failure("no scene is staged"));
        };
        let realization = {
            let mut scene = self.scene.borrow_mut();
            let mut context = Context {
                assets: &mut *self.assets,
                registry: self.runtime.registry.schemas(),
            };
            realize_scene(&mut scene, &mut context, asset).map_err(failure)?
        };
        self.runtime
            .diagnostics
            .extend(realization.diagnostics.iter().cloned());
        self.runtime.realization = realization;
        Ok(())
    }

    /// Constructs the behaviours of the realization and answers the id of the
    /// first, or the largest id when none was constructed.
    fn construct(&mut self) -> Result<SlotId, Failure> {
        let realization = mem::take(&mut self.runtime.realization);
        let outcome = self.construct_batch(&realization);
        self.runtime.realization = realization;
        outcome.map_err(failure)
    }

    /// Destroys the realization of the loaded scene.
    fn destroy_realization(&mut self) {
        destroy_realization(&mut self.scene.borrow_mut(), &self.runtime.realization);
        self.runtime.realization = Realization::default();
    }

    /// Destroys every spawned realization and the loaded scene's.
    fn unload_scene(&mut self) {
        let spawned = mem::take(&mut self.runtime.spawned);
        let mut scene = self.scene.borrow_mut();
        for realized in &spawned {
            destroy_realization(&mut scene, realized);
        }
        destroy_realization(&mut scene, &self.runtime.realization);
        self.runtime.realization = Realization::default();
    }

    /// Forgets the diagnostics, the error, the events and the spawn payloads.
    fn clear_state(&mut self) {
        self.runtime.diagnostics.clear();
        self.runtime.error.clear();
        self.runtime.contacts.clear();
        self.runtime.destructions.clear();
        self.runtime.animation_events.clear();
        self.runtime.animation_status_events.clear();
        self.runtime.spawn_requests.clear();
    }

    /// Sets the error text; empty clears it.
    fn set_error(&mut self, text: &str) {
        text.clone_into(&mut self.runtime.error);
        if !text.is_empty() {
            self.reported = Some(text.to_owned());
        }
    }

    /// Notes that the last failure was absorbed: a failure carries its message,
    /// so there is nothing to clear.
    fn handled(&mut self) {}
}
