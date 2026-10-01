# Scene

## Entities

Every spatial scene component has an owning [Entity](entity.md). Entities form
a named transform hierarchy. The overloads accepting `EntityHandle` attach a
camera, light, voxel grid, voxel body, rigid body, or static body to that
entity. An entity holds at most one component of each concrete type, and
attaching a second one throws `std::invalid_argument` without changing the
scene. The `find_` methods look a component up from its entity and the
`_entity` methods look the owner up from a component; both are generation safe.
[Entity](entity.md) has the complete rules and the lookup tables. Recursive
entity destruction also removes attached components.

`Scene::ray_cast` uses the same query as `PhysicsWorld::ray_cast` and returns a
`SceneRayCastHit` containing both the low-level physics hit and its entity.

Every entity carries an `active` flag and a derived `active_in_hierarchy`
state, and may belong to any number of named groups. Both are described in
[Entity](entity.md).

```cpp
#include <voxel/scene.hpp>
```

`Scene` is the container the engine renders and simulates. It owns cameras,
voxel grids, the three light types, rigid and static bodies behind generational
handles, destructible voxel bodies, plus exactly one `Environment` and one
`PhysicsWorld`. The engine creates the scene and passes it to
[`App::start`](../engine.md) and `App::update`; a game never constructs one for
the engine.

`Scene` is move-only. Its storage is a pimpl, so the public header stays free
of internal types.

## Handles and lifetime

Every object is addressed by a [handle](../core/handle.md), not a pointer.
Handles are generational: destroying an object and creating another may reuse
the index, but the generation differs, so the old handle stays invalid.

Accessors return references. Those references are valid until the object is
destroyed or another object of the same type is created, so do not store them
across frames. Store the handle instead.

Passing a stale or default-constructed handle to an accessor or a destroy
method throws `std::out_of_range`.

## Transforms

| Method | Notes |
| --- | --- |
| `void set_entity_transform(EntityHandle, const Transform&)` | Sets the local transform and marks the subtree dirty. Consumers are written by the next resolve. |
| `void set_entity_global_transform(EntityHandle, const Transform&)` | Derives the local transform from the parent's resolved global. |
| `Transform entity_global_transform(EntityHandle) const` | Resolves and caches this entity's global transform. Throws `std::out_of_range` unless the entity is live. |
| `void resolve_transforms()` | Resolves every dirty subtree and writes the results onto attached cameras, lights, grids and physics bodies, in ascending handle index order. Does nothing when nothing is dirty. |
| `void apply_transform_interpolation(float alpha)` | Blends each rigid body's previous and current pose into its render consumers only. |
| `void set_transform_interpolation(bool) noexcept` | On by default. |
| `bool transform_interpolation() const noexcept` | |
| `const TransformStats& transform_stats() const noexcept` | Counters for the last resolve. |

The engine's frame loop calls `resolve_transforms` and
`apply_transform_interpolation` for a game. Both contracts, including which
consumers interpolation may touch, are in [Entity](entity.md).

## Activation

| Method | Notes |
| --- | --- |
| `void set_entity_active(EntityHandle, bool)` | Sets the entity's own flag. Throws `std::out_of_range` unless the entity is live. Setting the value it already has changes nothing and records nothing. |
| `bool is_entity_active(EntityHandle) const noexcept` | The entity's own flag. False for a stale or default handle. |
| `bool is_entity_active_in_hierarchy(EntityHandle) const noexcept` | The derived state: the entity's own flag and every ancestor's. False for a stale or default handle. |

An entity is active in the hierarchy when its own flag and all of its
ancestors' flags are set. Deactivating a branch therefore deactivates the whole
subtree without touching any descendant's own flag, so reactivating the branch
restores exactly the pattern that was there before. Every entity whose derived
state changes records one `EntityActiveChanged`, parents before children.
[Entity](entity.md) has the effect on each attached component.

## Groups

| Method | Notes |
| --- | --- |
| `void add_entity_to_group(EntityHandle, std::string_view)` | Throws `std::out_of_range` unless the entity is live and `std::invalid_argument` for an empty name. Adding twice is one membership. |
| `void remove_entity_from_group(EntityHandle, std::string_view)` | Throws `std::out_of_range` unless the entity is live. Removing a membership that does not exist does nothing. |
| `bool entity_in_group(EntityHandle, std::string_view) const noexcept` | False for a stale or default handle. |
| `std::span<const EntityHandle> group_entities(std::string_view) const noexcept` | Members in ascending handle index order. Empty for a group with no members. |
| `std::span<const std::string> group_names() const noexcept` | Every nonempty group, in ascending name order. |

Groups are names the game gives to sets of entities; the engine attaches no
meaning to any of them. Both spans iterate deterministically and are
invalidated by the next membership change or entity destruction.

## Entity destruction

| Method | Notes |
| --- | --- |
| `void queue_destroy_entity(EntityHandle)` | Records the handle and changes nothing else. Throws `std::out_of_range` unless the entity is live. Queueing the same entity twice is one entry. |
| `bool is_destroy_queued(EntityHandle) const noexcept` | False for a stale or default handle. |
| `std::span<const EntityHandle> queued_destroy_entities() const noexcept` | In the order they were queued. Invalidated by the next queue or flush. |
| `void flush_destroy_queue()` | Destroys every queued entity that is still live, in ascending handle index order, and empties the queue. |
| `void destroy_entity(EntityHandle)` | Destroys the entity, its descendants and their components immediately. |

`queue_destroy_entity` is the safe way to remove an entity while the scene is
being used. A queued entity stays completely live: it renders, simulates, and
its handles and references keep working until the flush. Everything queued
during a frame's physics steps, `App::update` and user interface is destroyed
together at one boundary, which the engine's frame loop places after the user
interface and immediately before `build_render_frame`. That is the only point
in a frame at which entities disappear, so nothing that ran earlier in the
frame can be left holding a handle to storage that was freed under it, and the
render frame is built from a scene the flush has already settled. See
[architecture](../../architecture.md).

Recursive destruction still applies: the flush destroys each queued entity's
descendants and every attached component. A queued handle whose entity was
destroyed in the meantime is skipped, and because handles are generational it
can never resolve to a new entity that reused the index, so the flush cannot
destroy an unrelated occupant of that slot.

`destroy_entity` remains immediate, and its safety contract is explicit: the
caller must know that nothing holds a handle, reference or index into the
destroyed subtree for the rest of the frame. That is true during `App::start`
and in a game's own setup and teardown, which is what it is for. It is not
true of a scene being played, where physics results, a hit from
`Scene::ray_cast`, the diagnostics panels and a `RenderFrame` all refer to
entities by handle; use `queue_destroy_entity` there. Calling either one
between `build_render_frame` and the draw is never safe.

## Changes

| Method | Notes |
| --- | --- |
| `std::span<const SceneChange> changes() const noexcept` | The changes recorded since the last flush, oldest first. |
| `std::uint64_t change_sequence() const noexcept` | Total changes ever recorded by this scene. |

The stream reports entity creation, component attachment and removal, queued
and final entity destruction, derived activation changes, and destruction
splits. It is read-only data with
a defined lifetime and ordering; the engine never calls into game code. See
[Scene change](scene-change.md).

## Cameras

| Method | Notes |
| --- | --- |
| `CameraHandle create_camera()` | Creates a camera with the defaults in [Camera](camera.md). Does not make it current. |
| `CameraHandle create_camera(EntityHandle)` | Throws `std::invalid_argument` when the entity already has a camera. |
| `CameraHandle find_camera(EntityHandle) const noexcept` | Default handle when the entity has none. |
| `Camera& camera(CameraHandle)` | Throws `std::out_of_range` on a stale handle. Const overload available. |
| `bool has_camera(CameraHandle) const noexcept` | False for stale and default handles. |
| `void destroy_camera(CameraHandle)` | Clears the current camera if it was this one. |
| `void set_current_camera(CameraHandle)` | Throws `std::out_of_range` unless the handle is live. |
| `CameraHandle current_camera() const noexcept` | Default handle when none is set. |
| `const Camera* find_current_camera() const noexcept` | `nullptr` when no camera is current or when the current camera's entity is inactive in the hierarchy. |

A frame with no current camera draws the background and nothing else.

## Voxel grids

| Method | Notes |
| --- | --- |
| `VoxelGridHandle create_voxel_grid(GridDims dims, Vec3 origin = {})` | Throws `std::invalid_argument` for a zero or oversized dimension. |
| `VoxelGridHandle create_voxel_grid(EntityHandle, GridDims dims)` | Throws `std::invalid_argument` when the entity already has a voxel grid or a voxel body. |
| `VoxelGridHandle find_voxel_grid(EntityHandle) const noexcept` | Includes a grid owned by a voxel body. |
| `VoxelGrid& voxel_grid(VoxelGridHandle)` | Throws on a stale handle. Const overload available. |
| `bool has_voxel_grid(VoxelGridHandle) const noexcept` | |
| `void destroy_voxel_grid(VoxelGridHandle)` | |
| `std::span<const VoxelGridHandle> voxel_grids() const noexcept` | Unordered. Order changes when a grid is destroyed. |

Every grid whose entity is active in the hierarchy is drawn, and shadow and
occlusion rays cross grid boundaries. A grid on an inactive entity keeps all of
its voxels and draws again unchanged when the entity is reactivated.

## Voxel bodies

`create_voxel_body` creates an owned voxel grid paired with either a rigid or
static physics body. Editing its grid causes exact greedy-box colliders to be
rebuilt before the next physics step. Access the owned handles with
`voxel_body_grid`, `voxel_body_rigid_body`, and `voxel_body_static_body`, or
from its entity with `find_voxel_body`, `find_voxel_grid`, `find_rigid_body`,
and `find_static_body`. Destroying any owned object destroys the whole voxel
body. Because a voxel body owns those three slots on its entity, attaching it
requires an entity with no voxel grid and no physics body, and a later voxel
grid, rigid body, or static body on the same entity is rejected.

| Method | Notes |
| --- | --- |
| `VoxelBodyHandle create_voxel_body(const VoxelBodyConfig&)` | Creates an entity named `VoxelBody<n>` at `config.transform` to own it. |
| `VoxelBodyHandle create_voxel_body(EntityHandle, const VoxelBodyConfig&)` | Throws `std::invalid_argument` when the entity already has a voxel grid or physics body. |
| `VoxelBodyHandle find_voxel_body(EntityHandle) const noexcept` | Default handle when the entity has none. |
| `EntityHandle voxel_body_entity(VoxelBodyHandle) const` | |
| `bool has_voxel_body(VoxelBodyHandle) const noexcept` | |
| `void destroy_voxel_body(VoxelBodyHandle)` | |
| `std::span<const VoxelBodyHandle> voxel_bodies() const noexcept` | |
| `VoxelGridHandle voxel_body_grid(VoxelBodyHandle) const` | |
| `VoxelBodyKind voxel_body_kind(VoxelBodyHandle) const` | |
| `RigidBodyHandle voxel_body_rigid_body(VoxelBodyHandle) const`, `StaticBodyHandle voxel_body_static_body(VoxelBodyHandle) const` | Only the one that matches the kind is valid. |
| `DestructionSettings& destruction_settings() noexcept` | Const overload available. |
| `const DestructionStats& destruction_stats() const noexcept` | |
| `std::span<const VoxelBodySplit> voxel_body_splits() const noexcept` | Splits of the latest step. |
| `std::span<const VoxelBreak> voxel_breaks() const noexcept` | Failed voxels of the latest step. |

Physics impacts automatically apply material stress. Failed voxels and every
disconnected six-neighbor component become ordinary voxel bodies. Static
components remain static only when they contain a cell at or below the
configured anchor layer. See [Voxel body](../voxel/voxel-body.md).

## Lights

The same five methods exist for each light type.

| Directional | Point | Spot |
| --- | --- | --- |
| `create_directional_light()` | `create_point_light()` | `create_spot_light()` |
| `find_directional_light(entity)` | `find_point_light(entity)` | `find_spot_light(entity)` |
| `directional_light(handle)` | `point_light(handle)` | `spot_light(handle)` |
| `has_directional_light(handle)` | `has_point_light(handle)` | `has_spot_light(handle)` |
| `destroy_directional_light(handle)` | `destroy_point_light(handle)` | `destroy_spot_light(handle)` |
| `directional_lights()` | `point_lights()` | `spot_lights()` |

Accessors throw `std::out_of_range` on a stale handle; the span accessors
return unordered views. At most 64 enabled lights are sent to the GPU per
frame, directional first. Disabled lights cost nothing, and so do lights on an
entity that is inactive in the hierarchy.

## Physics bodies

| Rigid | Static |
| --- | --- |
| `create_rigid_body()` | `create_static_body()` |
| `find_rigid_body(entity)` | `find_static_body(entity)` |
| `rigid_body(handle)` | `static_body(handle)` |
| `has_rigid_body(handle)` | `has_static_body(handle)` |
| `destroy_rigid_body(handle)` | `destroy_static_body(handle)` |
| `rigid_bodies()` | `static_bodies()` |

These forward to the scene's [`PhysicsWorld`](../physics/physics-world.md)
and behave like the other object methods. `destroy_voxel_grid` clears the
attachment of any rigid body that referenced the grid. An entity carries at
most one physics body, so the entity overloads throw `std::invalid_argument`
when it already has a rigid body, a static body, or a voxel body.

| Method | Notes |
| --- | --- |
| `PhysicsWorld& physics() noexcept` | Settings, statistics and stepping. Resolves dirty transforms first, so a body reached through it is never behind its entity. Const overload available. |
| `void step_physics()` | Resolves dirty transforms, runs one fixed step, then copies every simulated rigid body's transform onto its owning entity, records the body's previous and current pose, and synchronizes the render consumers in its subtree. The engine loop calls this; a game only calls it when running its own schedule. Never destroys an entity, so a queued entity simulates until the flush. |

A body on an entity that is inactive in the hierarchy is not simulated: the
scene clears `RigidBody::simulated` and `StaticBody::simulated` for it, and
restores them when the entity becomes active again. See
[Physics world](../physics/physics-world.md).

## Audio objects

| Method | Notes |
| --- | --- |
| `AudioSourceHandle create_audio_source(EntityHandle)` | One per entity; throws when the entity already has one. The source is configured through `audio()`. |
| `AudioListenerHandle create_audio_listener(EntityHandle)` | As above. |
| `AudioZoneHandle create_audio_zone(EntityHandle)` | As above. |
| `find_audio_source`, `find_audio_listener`, `find_audio_zone` | Default handle when the entity has none. |
| `audio_source_entity`, `audio_listener_entity`, `audio_zone_entity` | The owning entity. |
| `destroy_audio_source`, `destroy_audio_listener`, `destroy_audio_zone` | Also happens when the entity is destroyed. |
| `audio_sources()`, `audio_listeners()`, `audio_zones()` | Handle spans. |
| `AudioWorld& audio() noexcept` | The mixer, voices and zones. Const overload available. |
| `void configure_audio(const AudioWorldConfig&)` | Replaces the world; throws once the scene owns audio objects. |

See [Audio world](../audio/audio-world.md) and [Scene audio](scene-audio.md).

## Animation players

| Method | Notes |
| --- | --- |
| `AnimationPlayerHandle create_animation_player(EntityHandle entity)` | One per entity; throws when the entity already has one. |
| `AnimationPlayerHandle find_animation_player(EntityHandle entity) const noexcept` | |
| `EntityHandle animation_player_entity(AnimationPlayerHandle handle) const` | |
| `void destroy_animation_player(AnimationPlayerHandle handle)` | Also happens when the entity is destroyed. |
| `std::span<const AnimationPlayerHandle> animation_players() const noexcept` | |
| `AnimationWorld& animations() noexcept` | The clip and player storage. Const overload available. |
| `void advance_animations(float delta_seconds)` | Advances every player and writes the sampled poses. |
| `std::span<const AnimationEvent> animation_events() const noexcept` | The last advance's event keys. |
| `std::span<const AnimationStatusEvent> animation_status_events() const noexcept` | The last advance's started and finished clips. |
| `void capture_animation_pose(AnimationPlayerHandle handle)` | Reads the current pose for a pending capture; `advance_animations` calls it for every player. |

`advance_animations` writes entity transforms, so it belongs before
`resolve_transforms`; `SceneRuntime::update` places it there. See
[Animation](animation.md).

## Particle emitters

| Method | Notes |
| --- | --- |
| `ParticleEmitterHandle create_particle_emitter(EntityHandle entity)` | One per entity; throws when the entity already has one. Starts at the entity's global transform, suspended when the entity is inactive. |
| `ParticleEmitterHandle find_particle_emitter(EntityHandle entity) const noexcept` | |
| `EntityHandle particle_emitter_entity(ParticleEmitterHandle handle) const` | |
| `void destroy_particle_emitter(ParticleEmitterHandle handle)` | Also happens when the entity is destroyed; its particles go with it. |
| `std::span<const ParticleEmitterHandle> particle_emitters() const noexcept` | |
| `ParticleWorld& particles() noexcept` | The effect and emitter storage. Const overload available. An emitter created there directly, with no entity, simulates and draws too. |
| `void advance_particles(float delta_seconds)` | Resolves transforms, then advances every emitter with collision against the active voxel grids. |

An emitter is a render consumer: resolving an entity's transform, a physics
writeback and transform interpolation all write its pose, and an entity that is
inactive in the hierarchy suspends it. `advance_particles` writes no entity or
body, so it can run anywhere before `build_render_frame`;
`SceneRuntime::update` places it after the behaviours. See
[Particles](particles.md).

## User interface

The scene owns one [`Ui`](../ui/ui.md), reached through `ui()`, and the
controls that authored entities carry.

| Member | Meaning |
| --- | --- |
| `ui::Ui& ui()` | The interface the engine lays out, draws and routes input to. |
| `void attach_ui_control(EntityHandle, std::unique_ptr<ui::Control>)` | Gives the entity a control, parked under the interface root. Throws when it already has one. |
| `ui::Control* find_ui_control(EntityHandle) const` | Null when the entity has none. |
| `void detach_ui_control(EntityHandle)` | Removes and destroys it. Entity destruction does this for you. |
| `void resolve_ui_hierarchy()` | Re-parents every attached control under its nearest ancestor entity that has one, or the interface root. |

`resolve_ui_hierarchy` runs once per frame, after `App::update` and before the
interface is laid out, so a reparent or a spawn lands in the same frame.

## Environment

| Method | Notes |
| --- | --- |
| `Environment& environment() noexcept` | Always present. Const overload available. |

See [Environment](environment.md) for the settings it carries.

## Weather

| Method | Notes |
| --- | --- |
| `Weather& weather() noexcept` | Always present. Const overload available. |

Surface wetness and snow, wind, lightning and the cover map, all
set by the game. See [Weather](weather.md). `advance_particles` passes its wind
to the particle world.

## World volume

| Method | Notes |
| --- | --- |
| `WorldVolume& world_volume() noexcept` | Always present. Const overload available. |

Where the renderer's occupancy volume sits and how large it is. See
[World volume](world-volume.md).

## Example

```cpp
void start(const voxel::AppContext& context) override {
    voxel::Scene& scene = context.scene;
    const voxel::VoxelGridHandle grid_handle =
        scene.create_voxel_grid(voxel::GridDims{16, 8, 16});
    voxel::VoxelGrid& grid = scene.voxel_grid(grid_handle);
    grid.set_material(1, voxel::Material{voxel::Color{0.55F, 0.55F, 0.58F}});
    grid.fill(voxel::VoxelBox{voxel::VoxelCoord{0, 0, 0},
                              voxel::VoxelCoord{15, 0, 15}},
              1);

    camera_ = scene.create_camera();
    voxel::Camera& camera = scene.camera(camera_);
    camera.set_perspective(60.0F, voxel::ClipRange{0.05F, 100.0F});
    camera.look_at_from(voxel::Vec3{3.4F, 2.2F, 3.6F},
                        voxel::Vec3{0.8F, 0.3F, 0.8F});
    scene.set_current_camera(camera_);

    const voxel::DirectionalLightHandle sun = scene.create_directional_light();
    scene.directional_light(sun).set_direction(
        voxel::Vec3{0.6F, -0.45F, 0.65F});
    scene.directional_light(sun).set_energy(0.6F);
}
```

See also: [Camera](camera.md), [Light](light.md), [Scene change](scene-change.md),
[Environment](environment.md), [Weather](weather.md), [World volume](world-volume.md), [Voxel grid](../voxel/voxel-grid.md),
[Voxel body](../voxel/voxel-body.md),
[Rigid body](../physics/rigid-body.md), [Static body](../physics/static-body.md),
[Physics world](../physics/physics-world.md), [Handle](../core/handle.md).
