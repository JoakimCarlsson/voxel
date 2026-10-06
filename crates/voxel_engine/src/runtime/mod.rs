//! The scene runtime: it loads a scene asset, owns the behaviours of the scene,
//! delivers events to them, runs their updates and performs every structural
//! change, destruction, spawning and scene replacement, at one boundary.
//!
//! The bookkeeping, which behaviours exist, in what order, which are active,
//! who listens to which events and what became of each spawn request, is the
//! `voxel_scene` runtime and its driver. This module is the host the driver asks
//! to act on the behaviours and the scene.
//!
//! Modules:
//!
//! - `host`: the driver's host, the callbacks each step of a frame makes, and
//!   under it `construct`, which constructs the behaviours of a realization
//! - `lookup`: finding behaviours and subscribing them to events

mod host;
mod lookup;

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use voxel_document::{AssetReference, Guid, PropertyOverride, SceneAsset};
use voxel_math::Transform;
use voxel_scene::{Channel, Runtime as Bookkeeping, SlotId, SpawnToken};
use voxel_slot::Handle;
use voxel_stage::{
    AnimationEvent, AnimationStatusEvent, ContactEvent, Realization, VoxelDestructionEvent,
};

use crate::behavior::{Behavior, BehaviorId};
use crate::error::{EngineError, EngineResult};
use crate::registry::ComponentRegistry;
use crate::services::Services;
use crate::timing::{FixedFrameInfo, FrameInfo};
use host::{Hosting, Staged, Step};

pub use voxel_scene::{Outcome as SpawnResult, SpawnState};

/// A request to spawn a prefab at runtime.
#[derive(Clone, Debug, PartialEq)]
pub struct SpawnRequest {
    /// The prefab asset.
    pub prefab: AssetReference,
    /// The name of the spawned root entity.
    pub name: String,
    /// The placement of the root relative to its parent.
    pub transform: Transform,
    /// The entity the root goes under; invalid for the top level.
    pub parent: Handle,
    /// The property overrides applied to the prefab's entities.
    pub overrides: Vec<PropertyOverride>,
}

impl Default for SpawnRequest {
    /// An unplaced prefab named "Prefab" under no parent, with no overrides.
    fn default() -> Self {
        Self {
            prefab: AssetReference::default(),
            name: "Prefab".to_owned(),
            transform: Transform::IDENTITY,
            parent: Handle::default(),
            overrides: Vec::new(),
        }
    }
}

/// One live behaviour with the component it was made from. Its order, activity
/// and subscriptions are kept by the bookkeeping under its id.
struct BehaviorSlot {
    /// The id the bookkeeping issued.
    id: SlotId,
    /// The entity the behaviour is on.
    entity: Handle,
    /// The component the behaviour implements.
    component: Guid,
    /// Whether the behaviour asks to be enabled.
    enabled: bool,
    /// Whether the behaviour is enabled in the scene.
    active: bool,
    /// Whether the behaviour was dropped and awaits the sweep.
    dropped: bool,
    /// The behaviour; none while one of its callbacks runs, and once dropped.
    behavior: Option<Box<dyn Behavior>>,
}

/// Loads a scene and runs its behaviours, events, spawns and structural
/// changes.
///
/// The runtime does not own the scene: every call that drives behaviours takes
/// the [`Services`] it works on, so that a behaviour can be handed the scene and
/// the runtime together. Entity removal during play goes through
/// `Scene::queue_destroy_entity`, and [`Runtime::structural_boundary`] is the
/// single place where destruction, spawning and scene replacement happen.
pub struct Runtime {
    /// The component types and behaviour factories.
    registry: ComponentRegistry,
    /// The bookkeeping; shared with the driver while a call runs.
    book: Rc<RefCell<Bookkeeping>>,
    /// The behaviours in execution order.
    behaviors: Vec<BehaviorSlot>,
    /// What the loaded scene realized.
    realization: Realization,
    /// What each spawn realized.
    spawned: Vec<Realization>,
    /// The spawn requests that wait for the boundary.
    spawn_requests: HashMap<SpawnToken, SpawnRequest>,
    /// The scene that replaces the loaded one at the next boundary.
    pending_scene: Option<Box<SceneAsset>>,
    /// The last load failure.
    error: String,
    /// Validation and realization messages from loading.
    diagnostics: Vec<String>,
    /// The contact events of the latest physics step.
    contacts: Vec<ContactEvent>,
    /// The voxel destruction events of the latest physics step.
    destructions: Vec<VoxelDestructionEvent>,
    /// The animation events of the latest update.
    animation_events: Vec<AnimationEvent>,
    /// The animation status changes of the latest update.
    animation_status_events: Vec<AnimationStatusEvent>,
}

impl Runtime {
    /// Creates a runtime with nothing loaded that animates and plays particles.
    pub fn new(registry: ComponentRegistry) -> Self {
        Self {
            registry,
            book: Rc::new(RefCell::new(Bookkeeping::new())),
            behaviors: Vec::new(),
            realization: Realization::default(),
            spawned: Vec::new(),
            spawn_requests: HashMap::new(),
            pending_scene: None,
            error: String::new(),
            diagnostics: Vec::new(),
            contacts: Vec::new(),
            destructions: Vec::new(),
            animation_events: Vec::new(),
            animation_status_events: Vec::new(),
        }
    }

    /// The component types and behaviour factories.
    pub const fn registry(&self) -> &ComponentRegistry {
        &self.registry
    }

    /// Runs one step of the driver against the services and answers the error
    /// text the step reported, when it reported one.
    fn drive(
        &mut self,
        services: &mut Services<'_>,
        staged: Staged<'_>,
        step: Step,
    ) -> Result<Option<String>, EngineError> {
        let book = Rc::clone(&self.book);
        let scene = RefCell::new(&mut *services.scene);
        let mut hosting = Hosting::new(
            self,
            &book,
            &scene,
            &mut *services.assets,
            services.input,
            staged,
        );
        hosting.perform(step)
    }

    /// Runs a step that has neither a scene to stage nor an error to report.
    fn drive_step(&mut self, services: &mut Services<'_>, step: Step) -> EngineResult {
        self.drive(services, Staged::None, step).map(|_| ())
    }

    /// Replaces the loaded scene with the asset: validates it, realizes it,
    /// constructs and initializes its behaviours. On failure everything created
    /// is destroyed and the error is kept for [`Runtime::error`].
    ///
    /// # Errors
    ///
    /// The reason the scene did not load.
    pub fn load(&mut self, services: &mut Services<'_>, asset: &SceneAsset) -> EngineResult {
        match self.drive(services, Staged::Borrowed(asset), Step::Load)? {
            Some(message) => Err(EngineError::new(message)),
            None => Ok(()),
        }
    }

    /// Validates the asset and keeps it to replace the scene at the next
    /// structural boundary. An invalid asset leaves the current scene running.
    ///
    /// # Errors
    ///
    /// When the asset does not validate.
    pub fn queue_scene(&mut self, services: &mut Services<'_>, asset: SceneAsset) -> EngineResult {
        match self.drive(services, Staged::Owned(Box::new(asset)), Step::Queue)? {
            Some(message) => Err(EngineError::new(message)),
            None => Ok(()),
        }
    }

    /// Tears down the behaviours, destroys the realized and spawned entities and
    /// clears the events.
    ///
    /// # Errors
    ///
    /// When a behaviour fails while it is torn down.
    pub fn unload(&mut self, services: &mut Services<'_>) -> EngineResult {
        self.drive_step(services, Step::Unload)
    }

    /// Disables and destroys every behaviour, leaving the entities in the scene.
    /// A game calls it before dropping the runtime so that behaviours see their
    /// own destruction.
    ///
    /// # Errors
    ///
    /// When a behaviour fails while it is torn down.
    pub fn teardown(&mut self, services: &mut Services<'_>) -> EngineResult {
        self.drive_step(services, Step::Teardown)
    }

    /// Whether a scene is loaded.
    pub fn loaded(&self) -> bool {
        self.book.borrow().loaded()
    }

    /// The last load failure; empty when none occurred.
    pub fn error(&self) -> &str {
        &self.error
    }

    /// The validation and realization messages of loading: component types that
    /// are unavailable and references that did not resolve.
    pub fn diagnostics(&self) -> &[String] {
        &self.diagnostics
    }

    /// Queues a prefab spawn for the next structural boundary and answers the
    /// token to ask [`Runtime::spawn_result`] with. A newly spawned behaviour
    /// first updates on the following frame or step.
    pub fn spawn(&mut self, request: SpawnRequest) -> SpawnToken {
        let token = self.book.borrow_mut().request_spawn();
        self.spawn_requests.insert(token, request);
        token
    }

    /// What became of a spawn request: pending, the spawned root or a failure
    /// message; a failure for a token never issued.
    pub fn spawn_result(&self, token: SpawnToken) -> SpawnResult {
        self.book.borrow().spawn_result(token)
    }

    /// Runs the active behaviours' fixed update. Call it after the application's
    /// fixed update and before the physics steps.
    ///
    /// # Errors
    ///
    /// The failure of a behaviour.
    pub fn fixed_update(
        &mut self,
        services: &mut Services<'_>,
        frame: &FixedFrameInfo,
    ) -> EngineResult {
        self.drive_step(services, Step::FixedUpdate(*frame))
    }

    /// Collects the physics step's contacts and voxel destruction events and
    /// delivers them to the subscribed behaviours. Call it after each step.
    ///
    /// # Errors
    ///
    /// The failure of a behaviour.
    pub fn after_physics_step(&mut self, services: &mut Services<'_>) -> EngineResult {
        self.drive_step(services, Step::PhysicsEvents)
    }

    /// Refreshes activation, advances the animations when they play and delivers
    /// their events, runs the behaviours' update and advances the particles when
    /// they play. Call it after the application's update.
    ///
    /// # Errors
    ///
    /// The failure of a behaviour.
    pub fn update(&mut self, services: &mut Services<'_>, frame: &FrameInfo) -> EngineResult {
        self.drive_step(services, Step::Update(*frame))
    }

    /// Tears down the behaviours of dying entities, flushes the destroy queue,
    /// then applies a queued scene replacement or realizes the queued spawns.
    /// Call it after the user interface and before the transforms resolve.
    /// Destruction requested from a callback waits for the next boundary and is
    /// never flushed recursively.
    ///
    /// # Errors
    ///
    /// The failure of a behaviour or of the scene.
    pub fn structural_boundary(&mut self, services: &mut Services<'_>) -> EngineResult {
        self.drive_step(services, Step::StructuralBoundary)
    }

    /// The contact events of the latest physics step.
    pub fn contacts(&self) -> &[ContactEvent] {
        &self.contacts
    }

    /// The voxel destruction events of the latest physics step.
    pub fn destructions(&self) -> &[VoxelDestructionEvent] {
        &self.destructions
    }

    /// The animation events fired in the latest update.
    pub fn animation_events(&self) -> &[AnimationEvent] {
        &self.animation_events
    }

    /// The animation status changes of the latest update.
    pub fn animation_status_events(&self) -> &[AnimationStatusEvent] {
        &self.animation_status_events
    }

    /// Enables or disables advancing the animations in [`Runtime::update`].
    pub fn set_animating(&mut self, animating: bool) {
        self.book.borrow_mut().set_animating(animating);
    }

    /// Whether the animations advance.
    pub fn animating(&self) -> bool {
        self.book.borrow().animating()
    }

    /// Enables or disables advancing the particles in [`Runtime::update`].
    pub fn set_playing_particles(&mut self, playing: bool) {
        self.book.borrow_mut().set_playing_particles(playing);
    }

    /// Whether the particles play.
    pub fn playing_particles(&self) -> bool {
        self.book.borrow().playing_particles()
    }

    /// Tells the bookkeeping that a behaviour asks to be enabled or disabled.
    pub(crate) fn set_enabled(&mut self, id: BehaviorId, enabled: bool) {
        self.book.borrow_mut().set_enabled(id, enabled);
        if let Some(slot) = self.slot_mut(id) {
            slot.enabled = enabled;
        }
    }

    /// Subscribes a behaviour to the events of a channel, once.
    pub(crate) fn subscribe(&mut self, channel: Channel, id: BehaviorId) {
        self.book.borrow_mut().subscribe(channel, id);
    }

    /// The position of a slot among the behaviours, which are ordered by id.
    fn position(&self, id: SlotId) -> Option<usize> {
        self.behaviors
            .binary_search_by_key(&id, |slot| slot.id)
            .ok()
    }

    /// The slot of a behaviour.
    fn slot(&self, id: SlotId) -> Option<&BehaviorSlot> {
        self.position(id)
            .and_then(|index| self.behaviors.get(index))
    }

    /// The slot of a behaviour, mutably.
    fn slot_mut(&mut self, id: SlotId) -> Option<&mut BehaviorSlot> {
        let index = self.position(id)?;
        self.behaviors.get_mut(index)
    }
}
