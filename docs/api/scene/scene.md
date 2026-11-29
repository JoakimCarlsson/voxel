# Scene

```rust
use voxel_engine::Scene;
```

`Scene` is `voxel_stage::Stage`, the single live scene of the engine and of the
editor's preview. It owns the entity hierarchy, cameras, voxel grids, the three
light types, rigid and static bodies, destructible voxel bodies, audio sources,
listeners and zones, animation players, particle emitters and the interface
controls of authored entities, plus exactly one environment, one weather state,
one foliage world, one water world, one world volume and one physics world. Physics, audio and animation advance
only when the engine loop (or a caller) steps or submits them, so the editor's
stage keeps them inert and starts no thread; particles are live. Nothing in the
stage needs a window or a graphics device.

The engine creates the scene and passes it to the application through
[`AppContext::scene`](../engine.md#appcontext) and to behaviours through
`BehaviorContext::scene`; a game never constructs one for the engine.

## Entities

Every spatial scene component has an owning [Entity](entity.md). Entities form
a named transform hierarchy. A component is created on a live entity with
`create_camera_on`, `create_light`, `create_voxel_grid`, `create_voxel_body`,
`create_rigid_body_on`, `create_static_body_on` and the audio, animation and
particle equivalents. An entity holds at most one component of each concrete
type, and attaching a second one returns a `StageError` without changing the
scene. The `find_` methods look a component up from its entity and
`component_entity` and the `_entity` methods look the owner up from a component;
both are generation safe. [Entity](entity.md) has the complete rules and the
lookup tables. Recursive entity destruction also removes attached components.

`Scene::ray_cast` takes a `voxel_physics::ray_cast::Query`, the same as
`voxel_physics::World::ray_cast`, and returns a `SceneRayCastHit` containing
both the low-level physics hit and its entity. `shape_cast` and `shape_overlap`
do the same for swept and overlapping boxes.

Every entity carries an `active` flag and a derived `active_in_hierarchy`
state, and may belong to any number of named groups. Both are described in
[Entity](entity.md).

## Handles and lifetime

Every object is addressed by a [`Handle`](../core/handle.md), not a reference.
Handles are generational: destroying an object and creating another may reuse
the index, but the generation differs, so the old handle stays invalid.
Component handles are all plain `Handle`s, and `EntityHandle` is an alias of it;
only particle emitters carry their own `voxel_particles::EmitterHandle`.

Accessors return `Option<&T>` and the `_mut` forms `Option<&mut T>`; the option
is `None` for a stale or default handle. Borrowed references end when the scene
is next borrowed mutably, so store the handle instead. Operations that can be
refused, such as creating a component or changing an entity, return
`Result<_, StageError>` with the reason in `StageError::message`. The `destroy_`
methods and the `has_` predicates never fail; destroying a stale handle does
nothing.

## Transforms

| Method | Notes |
| --- | --- |
| `fn set_entity_transform(&mut self, Handle, Transform) -> Result<(), StageError>` | Sets the local transform and marks the subtree dirty. Consumers are written by the next resolve. |
| `fn set_entity_global_transform(&mut self, Handle, Transform) -> Result<(), StageError>` | Derives the local transform from the parent's resolved global. |
| `fn entity_global_transform(&mut self, Handle) -> Transform` | Resolves and caches this entity's global transform. The identity unless the entity is live. |
| `fn resolve_transforms(&mut self)` | Resolves every dirty subtree and writes the results onto attached cameras, lights, grids, audio objects, particle emitters and physics bodies, in ascending handle index order. Does nothing when nothing is dirty. |
| `fn apply_transform_interpolation(&mut self, alpha: f32)` | Blends each rigid body's previous and current pose into its render consumers only. |
| `fn set_transform_interpolation(&mut self, bool)` | On by default. |
| `fn transform_interpolation(&self) -> bool` | |
| `fn transform_stats(&self) -> &TransformStats` | Counters for the last resolve. |

The engine's frame loop calls `resolve_transforms` and
`apply_transform_interpolation` for a game. Both contracts, including which
consumers interpolation may touch, are in [Entity](entity.md).

## Activation

| Method | Notes |
| --- | --- |
| `fn set_entity_active(&mut self, Handle, bool) -> Result<(), StageError>` | Sets the entity's own flag. Fails unless the entity is live. Setting the value it already has changes nothing and records nothing. |
| `fn is_entity_active(&self, Handle) -> bool` | The entity's own flag. False for a stale or default handle. |
| `fn is_active_in_hierarchy(&self, Handle) -> bool` | The derived state: the entity's own flag and every ancestor's. False for a stale or default handle. |

An entity is active in the hierarchy when its own flag and all of its
ancestors' flags are set. Deactivating a branch therefore deactivates the whole
subtree without touching any descendant's own flag, so reactivating the branch
restores exactly the pattern that was there before. Every entity whose derived
state changes records one `EntityActiveChanged`, parents before children.
[Entity](entity.md) has the effect on each attached component.

## Groups

| Method | Notes |
| --- | --- |
| `fn add_entity_to_group(&mut self, Handle, &str) -> Result<(), StageError>` | Fails unless the entity is live and for an empty name. Adding twice is one membership. |
| `fn remove_entity_from_group(&mut self, Handle, &str) -> Result<(), StageError>` | Fails unless the entity is live. Removing a membership that does not exist does nothing. |
| `fn entity_in_group(&self, Handle, &str) -> bool` | False for a stale or default handle. |
| `fn group_entities(&self, &str) -> &[Handle]` | Members in ascending handle index order. Empty for a group with no members. |
| `fn group_names(&self) -> &[String]` | Every nonempty group, in ascending name order. |

Groups are names the game gives to sets of entities; the engine attaches no
meaning to any of them. Both slices iterate deterministically and borrow the
scene, so a membership change or entity destruction has to wait until the
borrow ends.

## Entity destruction

| Method | Notes |
| --- | --- |
| `fn queue_destroy_entity(&mut self, Handle) -> Result<(), StageError>` | Records the handle and changes nothing else. Fails unless the entity is live. Queueing the same entity twice is one entry. |
| `fn is_destroy_queued(&self, Handle) -> bool` | False for a stale or default handle. |
| `fn queued_destroy_entities(&self) -> &[Handle]` | In the order they were queued. |
| `fn flush_destroy_queue(&mut self) -> Result<(), StageError>` | Clears the change log, then destroys every queued entity that is still live, in ascending handle index order, and empties the queue. A failure does not stop the others; the first one is returned. |
| `fn destroy_entity(&mut self, Handle) -> Result<(), StageError>` | Destroys the entity, its descendants and their components immediately. |

`queue_destroy_entity` is the safe way to remove an entity while the scene is
being used. A queued entity stays completely live: it renders, simulates, and
its handles and references keep working until the flush. Everything queued
during a frame's physics steps, `App::update` and user interface is destroyed
together at one boundary, which the engine's frame loop places after the user
interface and immediately before `resolve_transforms` and the render frame
(`Runtime::structural_boundary` performs the flush). That is the only point in a
frame at which entities disappear, so nothing that ran earlier in the frame can
be left holding a handle to an entity that was freed under it, and the render
frame is built from a scene the flush has already settled. See
[architecture](../../architecture.md).

Recursive destruction still applies: the flush destroys each queued entity's
descendants and every attached component. A queued handle whose entity was
destroyed in the meantime is skipped, and because handles are generational it
can never resolve to a new entity that reused the index, so the flush cannot
destroy an unrelated occupant of that slot.

`destroy_entity` remains immediate, and its safety contract is explicit: the
caller must know that nothing holds a handle or index into the destroyed subtree
for the rest of the frame. That is true during `App::start` and in a game's own
setup and teardown, which is what it is for. It is not true of a scene being
played, where physics results, a hit from `Scene::ray_cast`, the diagnostics
panels and a render frame all refer to entities by handle; use
`queue_destroy_entity` there.

## Changes

| Method | Notes |
| --- | --- |
| `fn changes(&self) -> impl Iterator<Item = SceneChange> + '_` | The changes recorded since the last flush, oldest first. |
| `fn change_sequence(&self) -> u64` | Total changes ever recorded by this scene. |
| `fn clear_changes(&mut self)` | Empties the log. |

The stream reports entity creation, component attachment and removal, queued
and final entity destruction, derived activation changes, and destruction
splits. It is read-only data with a defined lifetime and ordering; the engine
never calls into game code. See [Scene change](scene-change.md).

## Cameras

| Method | Notes |
| --- | --- |
| `fn create_camera(&mut self) -> Result<Handle, StageError>` | Creates a camera on a new entity named `Camera<n>`, with the defaults in [Camera](camera.md). Does not make it current. |
| `fn create_camera_on(&mut self, entity: Handle) -> Result<Handle, StageError>` | Fails when the entity already has a camera. |
| `fn find_camera(&self, entity: Handle) -> Option<Handle>` | `None` when the entity has none. |
| `fn camera(&self, Handle) -> Option<&Camera>` | `camera_mut` for the mutable form. |
| `fn cameras(&self) -> &[Handle]` | |
| `fn has_camera(&self, Handle) -> bool` | False for stale and default handles. |
| `fn camera_entity(&self, Handle) -> Handle` | The owner, or a default handle. |
| `fn destroy_camera(&mut self, Handle)` | Clears the current camera if it was this one. |
| `fn set_current_camera(&mut self, Handle) -> Result<(), StageError>` | Fails unless the handle is live. |
| `fn current_camera(&self) -> Option<Handle>` | `None` when none is set or the one set was destroyed. |
| `fn find_current_camera(&mut self) -> Option<&Camera>` | Resolves transforms first. `None` when no camera is current or when the current camera's entity is inactive in the hierarchy. |
| `fn current_camera_source(&mut self) -> Option<CameraSource>` | The same camera as a value for ray and projection queries. |

A frame with no current camera draws the background and nothing else.

## Voxel grids

| Method | Notes |
| --- | --- |
| `fn create_voxel_grid_at(&mut self, Dims, origin: Vec3) -> Result<Handle, StageError>` | An empty grid with the default palette on a new entity named `VoxelGrid<n>`. Fails for a zero or oversized dimension. |
| `fn create_voxel_grid(&mut self, entity: Handle, Grid) -> Result<Handle, StageError>` | Fails when the entity already has a voxel grid or a voxel body. |
| `fn find_voxel_grid(&self, entity: Handle) -> Option<Handle>` | Includes a grid owned by a voxel body. |
| `fn voxel_grid(&self, Handle) -> Option<&Grid>` | `voxel_grid_mut` for the mutable form. |
| `fn has_voxel_grid(&self, Handle) -> bool` | |
| `fn voxel_grid_entity(&self, Handle) -> Handle` | |
| `fn destroy_voxel_grid(&mut self, Handle)` | The grid of a voxel body takes the body with it. |
| `fn voxel_grids(&self) -> &[Handle]` | Unordered. Order changes when a grid is destroyed. |
| `fn voxel_grid_bounds(&mut self, Handle) -> Option<Aabb>` | The world box of the grid. |
| `fn set_voxel_grid_fade(&mut self, Handle, fade: f32, complement: bool)` | How much of the grid is drawn, in `[0, 1]`, through a screen-space dither; `complement` takes the complementary pattern, for the outgoing side of a cross-fade. Render state only. See [Grid fade](grid-fade.md). |
| `fn voxel_grid_fade(&self, Handle) -> Option<GridFade>` | `GridFade::OPAQUE` until set. |

Every grid whose entity is active in the hierarchy is drawn, and shadow and
occlusion rays cross grid boundaries. A grid on an inactive entity keeps all of
its voxels and draws again unchanged when the entity is reactivated.

## Voxel bodies

`create_voxel_body` creates an owned voxel grid paired with either a rigid or
static physics body. Editing its grid causes its voxel collider to be
rebuilt before the next physics step. Access the owned handles with
`voxel_body_grid`, `voxel_body_rigid_body` and `voxel_body_static_body`, or from
its entity with `find_voxel_body`, `find_voxel_grid`, `find_rigid_body` and
`find_static_body`. Destroying any owned object destroys the whole voxel body. A dynamic voxel body that falls below 100 m under the origin is queued for destruction, since nothing is there to stop it; `voxel_stage::LOWEST_BODY_HEIGHT` is that height.
Because a voxel body owns those three slots on its entity, attaching it requires
an entity with no voxel grid and no physics body, and a later voxel grid, rigid
body, or static body on the same entity is rejected.

| Method | Notes |
| --- | --- |
| `fn create_voxel_body_at(&mut self, VoxelBodyConfig, Transform) -> Result<Handle, StageError>` | Creates an entity named `VoxelBody<n>` at the transform to own it. |
| `fn create_voxel_body(&mut self, entity: Handle, VoxelBodyConfig) -> Result<Handle, StageError>` | Fails when the entity already has a voxel grid or physics body. |
| `fn create_voxel_body_from_blueprint_at(&mut self, VoxelBodyConfig, VoxelBodyBlueprint, Transform) -> Result<Handle, StageError>`, `fn create_voxel_body_from_blueprint(&mut self, entity: Handle, VoxelBodyConfig, VoxelBodyBlueprint) -> Result<Handle, StageError>` | The same bodies from a [blueprint](../voxel/voxel-body-blueprint.md) built ahead on any thread, holding its palette, voxels and collider at once. Fails as well when `config.dims` is not the blueprint's extent. |
| `fn find_voxel_body(&self, entity: Handle) -> Option<Handle>` | |
| `fn voxel_body(&self, Handle) -> Option<&Body>` | The body's state. |
| `fn voxel_body_entity(&self, Handle) -> Handle` | |
| `fn has_voxel_body(&self, Handle) -> bool` | |
| `fn destroy_voxel_body(&mut self, Handle)` | |
| `fn voxel_bodies(&self) -> &[Handle]` | |
| `fn voxel_body_grid(&self, Handle) -> Option<Handle>` | |
| `fn voxel_body_kind(&self, Handle) -> Option<BodyKind>` | `Static`, `Dynamic` or `Kinematic`. |
| `fn voxel_body_rigid_body(&self, Handle) -> Option<Handle>`, `fn voxel_body_static_body(&self, Handle) -> Option<Handle>` | Only the one that matches the kind is `Some`. |
| `fn attach_voxel_body(&mut self, entity: Handle, BodyKind, anchor_below: i32, anchor_sides: bool) -> Result<(), StageError>` | Turns the entity's bare grid into a voxel body, keeping its voxels and palette. |
| `fn detach_voxel_body(&mut self, entity: Handle) -> Result<(), StageError>` | The reverse. |
| `fn destruction_settings(&self) -> &DestructionSettings` | `destruction_settings_mut` for the mutable form. |
| `fn destruction_stats(&self) -> &DestructionStats` | |
| `fn voxel_body_splits(&self) -> &[VoxelBodySplit]` | Splits of the latest step. |
| `fn voxel_breaks(&self) -> &[Break]` | Failed voxels of the latest step. |

`VoxelBodyConfig` holds `dims: Dims`, `kind: BodyKind`, `anchor_below: i32`,
the layer at or below which a group of cells is anchored, negative for none,
and `anchor_sides: bool`, which also anchors a group that reaches one of the
four vertical faces of the grid.

Physics impacts automatically apply material stress. Failed voxels and every
disconnected six-neighbor component become ordinary voxel bodies. Static
components remain static only when they contain a cell at or below the
configured anchor layer or, with `anchor_sides`, a cell on a vertical face of
the grid. See [Voxel body](../voxel/voxel-body.md).

## Lights

Lights share one `Light` type and are addressed by a `LightKind`
(`Directional`, `Point` or `Spot`, from `voxel_engine::render`).

| Method | Notes |
| --- | --- |
| `fn create_light(&mut self, LightKind, entity: Handle) -> Result<Handle, StageError>` | Fails when the entity already has a light of that kind. |
| `fn create_light_on_new_entity(&mut self, LightKind) -> Result<Handle, StageError>` | An entity named `DirectionalLight<n>`, `PointLight<n>` or `SpotLight<n>`. |
| `fn find_light(&self, LightKind, entity: Handle) -> Option<Handle>` | |
| `fn light(&self, LightKind, Handle) -> Option<&Light>` | `light_mut` for the mutable form. |
| `fn has_light(&self, LightKind, Handle) -> bool` | |
| `fn light_entity(&self, LightKind, Handle) -> Handle` | |
| `fn destroy_light(&mut self, LightKind, Handle)` | |
| `fn lights(&self, LightKind) -> &[Handle]` | Unordered. |

Disabled lights cost nothing, and so do lights on an entity that is inactive in
the hierarchy.

## Physics bodies

| Rigid | Static |
| --- | --- |
| `create_rigid_body()`, `create_rigid_body_on(entity)` | `create_static_body()`, `create_static_body_on(entity)` |
| `find_rigid_body(entity)` | `find_static_body(entity)` |
| `rigid_body(handle)`, `rigid_body_mut(handle)` | `static_body(handle)`, `static_body_mut(handle)` |
| `has_rigid_body(handle)` | `has_static_body(handle)` |
| `rigid_body_entity(handle)` | `static_body_entity(handle)` |
| `rigid_bodies()` | `static_bodies()` |

These forward to the scene's [`World`](../physics/physics-world.md) and behave
like the other object methods: the `create_` methods return
`Result<Handle, StageError>`, the lookups return `Option`, and a body is
destroyed with `destroy_component`. `destroy_voxel_grid` clears the attachment
of any rigid body that referenced the grid. An entity carries at most one
physics body, so the `_on` creators fail when it already has a rigid body, a
static body, or a voxel body.

| Method | Notes |
| --- | --- |
| `fn physics(&self) -> &voxel_physics::World` | Settings, statistics and queries. |
| `fn physics_mut(&mut self) -> &mut voxel_physics::World` | Resolves dirty transforms first, so a body reached through it is never behind its entity. |
| `fn step_physics(&mut self) -> Result<(), StageError>` | Resolves dirty transforms, runs one fixed step and the destruction pass, then copies every simulated rigid body's transform onto its owning entity, records the body's previous and current pose, and synchronizes the render consumers in its subtree. The engine loop calls this; a game only calls it when running its own schedule. Never destroys an entity, so a queued entity simulates until the flush. |
| `fn ray_cast(&mut self, &ray_cast::Query) -> Option<SceneRayCastHit>` | Resolves transforms first. |
| `fn shape_cast(&mut self, &shape_cast::Query) -> Option<SceneShapeCastHit>` | |
| `fn shape_overlap(&mut self, &shape_cast::OverlapQuery, limit: usize) -> Vec<SceneOverlapContact>` | At most `limit` contacts. |
| `fn contact_events(&self) -> Vec<ContactEvent>` | The latest step's contacts between entities. |
| `fn voxel_destruction_events(&self) -> Vec<VoxelDestructionEvent>` | The latest step's splits. |

A body on an entity that is inactive in the hierarchy is not simulated: the
scene clears the body's `simulated` flag for it, and restores it when the entity
becomes active again. See [Physics world](../physics/physics-world.md).

## Audio objects

| Method | Notes |
| --- | --- |
| `fn create_audio_source(&mut self, entity: Handle) -> Result<Handle, StageError>` | One per entity; fails when the entity already has one. The source is configured through `audio_mut()` or `audio_source_mut(entity)`. |
| `fn create_audio_listener(&mut self, entity: Handle) -> Result<Handle, StageError>` | As above. The first listener is the active one. |
| `fn create_audio_zone(&mut self, entity: Handle) -> Result<Handle, StageError>` | As above. |
| `find_audio_source`, `find_audio_listener`, `find_audio_zone` | `None` when the entity has none. |
| `audio_source`, `audio_listener`, `audio_zone` and their `_mut` forms | Take the entity and return `Option`. |
| `fn audio(&self) -> &AudioWorld`, `fn audio_mut(&mut self) -> &mut AudioWorld` | The mixer, voices and zones. |
| `fn configure_audio(&mut self, &AudioConfig) -> Result<(), StageError>` | Replaces the world; fails once the scene owns audio objects. |
| `fn submit_scene_audio(&mut self, delta_seconds: f32) -> SceneAudioStats` | Answers obstruction rays against the physics bodies, then updates the world. The engine loop calls it after `resolve_transforms`. |

An audio object is destroyed with its entity or with
`destroy_component(kind, handle)`, `kind` being a `voxel_scene::ComponentKind`.
See [Audio world](../audio/audio.md) and [Scene audio](scene-audio.md).

## Animation players

| Method | Notes |
| --- | --- |
| `fn create_animation_player(&mut self, entity: Handle) -> Result<Handle, StageError>` | One per entity; fails when the entity already has one. |
| `fn find_animation_player(&self, entity: Handle) -> Option<Handle>` | |
| `fn animation_player(&self, entity: Handle) -> Option<&Player>` | `animation_player_mut` for the mutable form. |
| `fn animation(&self) -> &World`, `fn animation_mut(&mut self) -> &mut World` | The clip and player storage. |
| `fn advance_animations(&mut self, delta_seconds: f32)` | Advances every player and writes the sampled poses. |
| `fn animation_events(&self) -> &[AnimationEvent]` | The last advance's event keys. |
| `fn animation_status_events(&self) -> &[AnimationStatusEvent]` | The last advance's started and finished clips. |
| `fn capture_animation_pose(&mut self, player: Handle)` | Reads the current pose for a pending capture; `advance_animations` calls it for every player. |

A player is destroyed with its entity or with `destroy_component`.
`advance_animations` writes entity transforms, so it belongs before
`resolve_transforms`; `Runtime::update` places it there. See
[Animation](animation.md).

## Particle emitters

| Method | Notes |
| --- | --- |
| `fn create_particle_emitter(&mut self, entity: Handle) -> Result<Handle, StageError>` | One per entity; fails when the entity already has one. Starts at the entity's global transform, suspended when the entity is inactive. |
| `fn find_particle_emitter(&self, entity: Handle) -> Option<EmitterHandle>` | |
| `fn particle_emitter(&self, entity: Handle) -> Option<&Emitter>` | `particle_emitter_mut` for the mutable form. |
| `fn particle_emitter_entity(&self, EmitterHandle) -> Handle` | |
| `fn destroy_particle_emitter(&mut self, EmitterHandle)` | Also happens when the entity is destroyed; its particles go with it. |
| `fn particle_emitters(&self) -> &[EmitterHandle]` | |
| `fn particles(&self) -> &ParticleWorld`, `fn particles_mut(&mut self) -> &mut ParticleWorld` | The effect and emitter storage. An emitter created there directly, with no entity, simulates and draws too. |
| `fn advance_particles(&mut self, delta_seconds: f32)` | Resolves transforms, then advances every emitter with collision against the active voxel grids and the weather's wind. |

An emitter is a render consumer: resolving an entity's transform, a physics
writeback and transform interpolation all write its pose, and an entity that is
inactive in the hierarchy suspends it. `advance_particles` writes no entity or
body, so it can run anywhere before the render frame is built;
`Runtime::update` places it after the behaviours. See [Particles](particles.md).

## User interface

The scene owns one interface, a `StageUi` reached through `ui()` and `ui_mut()`,
and the controls that authored entities carry. The control tree is a
[`voxel_ui`](../ui/ui.md) world.

| Member | Meaning |
| --- | --- |
| `fn ui(&self) -> &StageUi`, `fn ui_mut(&mut self) -> &mut StageUi` | The interface the engine lays out, draws and routes input to. `StageUi::world_mut` reaches the control tree. |
| `fn attach_ui_node(&mut self, entity: Handle, component: &str) -> Result<voxel_ui::Handle, StageError>` | Makes the control of a component type for the entity, parked under the interface root. Fails when it already has one or the type is not a control. |
| `fn find_ui_node(&self, entity: Handle) -> Option<voxel_ui::Handle>` | |
| `fn detach_ui_node(&mut self, entity: Handle)` | Removes and destroys it. Entity destruction does this for you. |
| `fn resolve_ui_hierarchy(&mut self)` | Re-parents every attached control under its nearest ancestor entity that has one, or the interface root. |

`resolve_ui_hierarchy` runs once per frame, after `App::update` and before the
interface is laid out, so a reparent or a spawn lands in the same frame.

## Environment

| Method | Notes |
| --- | --- |
| `fn environment(&self) -> &SceneEnvironment` | Always present. |
| `fn environment_mut(&mut self) -> &mut SceneEnvironment` | |

See [Environment](environment.md) for the settings it carries.

## Weather

| Method | Notes |
| --- | --- |
| `fn weather(&self) -> &Weather` | Always present. |
| `fn weather_mut(&mut self) -> &mut Weather` | |

Surface wetness and snow, wind, lightning and the cover map, all set by the
game. See [Weather](weather.md). `advance_particles` passes its wind to the
particle world.

## Foliage

| Method | Notes |
| --- | --- |
| `fn foliage(&self) -> &FoliageWorld` | Always present. |
| `fn foliage_mut(&mut self) -> &mut FoliageWorld` | |

Patches of grass and other fine plants, drawn over the grids and bent by the
weather's wind, built and replaced by the game. See [Foliage](foliage.md).

## Water

| Method | Notes |
| --- | --- |
| `fn water(&self) -> &WaterWorld` | Always present. |
| `fn water_mut(&mut self) -> &mut WaterWorld` | |

Columns of water that flow over the ground a game describes, stepped with the
physics, which float and drag the dynamic voxel bodies in them and are drawn
as a reflecting, see-through surface. See [Water](water.md).

## World volume

| Method | Notes |
| --- | --- |
| `fn world_volume(&self) -> &WorldVolume` | Always present. |
| `fn world_volume_mut(&mut self) -> &mut WorldVolume` | |

Where the renderer's occupancy volume sits and how large it is. See
[World volume](world-volume.md).

## Voxel memory

| Method | Notes |
| --- | --- |
| `fn voxel_memory(&self) -> VoxelMemory` | How full the renderer's voxel buffer was after the last frame drawn, and its limit. All zero until a frame was drawn. |
| `fn set_voxel_memory(&mut self, VoxelMemory)` | Called by the engine's frame loop after each draw. |

A grid that does not fit the buffer is not drawn until room frees up. See
[Voxel memory](voxel-memory.md).

## Render frame

`fn render_frame(&mut self, extent: Extent) -> RenderFrame<'_>` resolves
transforms and assembles what the renderer draws from the current camera,
lights, grids, particles, foliage, water, environment, weather and world volume. The frame
borrows the scene, so the scene cannot change while it is held. The engine loop
builds it after the structural boundary, so a game never calls it.

## Example

```rust
use voxel_engine::grid::{CellBox, Coord, Dims};
use voxel_engine::math::projection::ClipRange;
use voxel_engine::prelude::*;

fn start(&mut self, context: &mut AppContext<'_>) -> EngineResult {
    let scene = &mut *context.scene;
    let grid_handle = scene.create_voxel_grid_at(Dims { x: 16, y: 8, z: 16 }, Vec3::ZERO)?;
    if let Some(grid) = scene.voxel_grid_mut(grid_handle) {
        let floor = CellBox {
            min: Coord { x: 0, y: 0, z: 0 },
            max: Coord { x: 15, y: 0, z: 15 },
        };
        grid.fill(floor, 1).map_err(|problem| EngineError::new(format!("{problem:?}")))?;
    }

    let camera = scene.create_camera()?;
    if let Some(value) = scene.camera_mut(camera) {
        value.set_perspective(60.0, ClipRange { z_near: 0.05, z_far: 100.0 });
        value.look_at_from(
            Vec3::new(3.4, 2.2, 3.6),
            Vec3::new(0.8, 0.3, 0.8),
            Vec3::new(0.0, 1.0, 0.0),
        );
    }
    scene.set_current_camera(camera)?;

    let sun = scene.create_light_on_new_entity(LightKind::Directional)?;
    if let Some(light) = scene.light_mut(LightKind::Directional, sun) {
        light.set_direction(Vec3::new(0.6, -0.45, 0.65));
        light.set_energy(0.6);
    }
    Ok(())
}
```

See also: [Camera](camera.md), [Light](light.md), [Scene change](scene-change.md),
[Foliage](foliage.md), [Water](water.md),
[Environment](environment.md), [Weather](weather.md),
[World volume](world-volume.md), [Voxel grid](../voxel/voxel-grid.md),
[Voxel body](../voxel/voxel-body.md), [Rigid body](../physics/rigid-body.md),
[Static body](../physics/static-body.md),
[Physics world](../physics/physics-world.md), [Handle](../core/handle.md).
