# Entity

```rust
use voxel_scene::{Config, Entity};
```

`Entity` is the scene's stable, named, spatial object. Game concepts such as a
character, vehicle, projectile, or trigger are represented by entities while
their behavior remains in game code. Cameras, lights, voxel grids, and
scene-owned physics bodies attach to an entity and use its global transform.

The hierarchy, the groups, the destroy queue and the cache of global transforms
live in `voxel_scene::World`, which the [scene](scene.md) owns.

Create entities with `Scene::create_entity(Config)`. Names must be nonempty but
need not be unique: identity is the handle at runtime and the authored
[`Guid`](../authoring/guid.md) in a document, so instantiating one prefab twice
under the same parent is ordinary. `Entity::transform` is local to the parent;
`Scene::entity_global_transform` resolves the complete hierarchy.

```rust
let vehicle = scene.create_entity(Config {
    name: "Vehicle".to_owned(),
    transform: Transform::IDENTITY,
    parent: Handle::default(),
    active: true,
})?;
let wheel = scene.create_entity(Config {
    name: "FrontLeftWheel".to_owned(),
    transform: Transform::new(Basis::IDENTITY, Vec3::new(0.8, -0.4, 1.1)),
    parent: vehicle,
    active: true,
})?;
```

`Config` holds `name`, `transform`, `parent` (an invalid handle for a root) and
`active`. `create_entity` fails for an empty name and for a parent that is not
live.

`Entity` is a plain record read with `Scene::entity(handle) -> Option<&Entity>`:
`name`, `transform`, `parent`, `children` in the order they were attached,
`groups` sorted, `active` and `active_in_hierarchy`. `Scene::entities()` lists
the live handles.

`Scene::set_entity_active` toggles an entity's own flag, and
`Scene::add_entity_to_group` puts it in a named set. Both are described below.

`set_entity_transform` changes the local transform.
`set_entity_global_transform` derives the corresponding local transform.
`set_entity_name` renames. `reparent_entity(entity, parent, keep_global)`
rejects cycles and keeps the global transform when `keep_global` is true.
`find_entity(root, path)` follows slash-separated child names from a supplied
root, or from the scene's roots when the root handle is invalid, and takes the
first sibling that matches each segment; it returns a default handle when a
segment matches nothing. Global transforms are cached and recomputed only where
the hierarchy changed; [Transform resolution](#transform-resolution) has the
rules.

Destroying an entity recursively destroys its descendants and all attached
scene components. Handles are generational and become invalid after removal.

`Scene::queue_destroy_entity` is the form to use while the scene is running. It
records the handle and nothing more, so the entity stays live, visible and
simulated until `Scene::flush_destroy_queue` runs at the single frame boundary
the engine reserves for it. `Scene::destroy_entity` destroys immediately and is
for setup and teardown, where the caller knows nothing else refers to the
subtree. [Scene](scene.md) has both contracts, and every step of a destruction
is reported in the [scene change](scene-change.md) stream.

## Transform resolution

An entity stores its local transform and a cached global one. Writing a local
transform does not walk the subtree: it marks the entity and every descendant
stale, and records the entity as one dirty root. Nothing else happens until
something needs the result.

Two things need it, and they are separate.

- **Reading a global transform.** `Scene::entity_global_transform` resolves the
  cache for that entity alone, walking up to the nearest ancestor whose cache
  is still valid and composing back down. A second read costs one comparison.
  It never touches attached components.
- **Synchronizing consumers.** `Scene::resolve_transforms` walks every dirty
  root's subtree and writes the resolved global onto that entity's camera,
  lights, voxel grid, audio objects, particle emitter and physics body. This is
  what moves the objects a parent's motion should drag along. The dirty roots
  are visited in ascending handle index order and each subtree in child order,
  so the writes happen in the same sequence from run to run.

Resolution is idempotent. A hierarchy nothing has touched resolves nothing: no
cache is recomputed and no consumer is written, however often
`resolve_transforms` is called. Moving one entity costs one global per entity
in its subtree and one write per attached component, never one walk to the root
per descendant.

A game does not have to call `resolve_transforms` itself. The engine's frame
loop calls it at the point described in
[the architecture](../../architecture.md), and `find_current_camera`,
`current_camera_source`, `physics_mut`, `step_physics`, `ray_cast`,
`shape_cast`, `shape_overlap`, `advance_particles`, `voxel_grid_bounds` and
`render_frame` resolve first. Reading a camera through `find_current_camera`
immediately after moving its entity therefore sees the new pose. The plain
`camera`, `light` and `voxel_grid` accessors return what the last resolve wrote,
so call `resolve_transforms` before reading a pose through them.

`Scene::transform_stats` reports the last resolve as a `TransformStats`:

| Field | Meaning |
| --- | --- |
| `dirty` | Dirty roots the resolve started from. |
| `invalidated` | Entities marked stale since the previous resolve, including those marked by the physics writeback. |
| `resolved` | Global transforms actually recomputed, whether by a resolve or by an on-demand read. |
| `synchronized` | Entities whose consumers were written. |
| `interpolated` | Bodies the last `apply_transform_interpolation` blended. |

## Physics poses and render interpolation

Physics runs on a fixed step and the renderer does not, so the last stepped
pose is up to one step stale by the time it is drawn. The scene keeps the
previous and current pose of every rigid body, recorded once per
`Scene::step_physics` in ascending body handle order, and
`Scene::apply_transform_interpolation(alpha)` blends them into the pose the
renderer draws.

The blend reaches render consumers only: the body's voxel grid, and the
cameras, lights and grids on descendant entities, composed through their local
transforms. It never writes an entity's local or cached global transform, never
writes a rigid or static body, and never runs during a step. Simulation
transforms, collider positions, contacts, islands, sleeping and every
`Scene::ray_cast` result are therefore bit-for-bit what they would be with
interpolation off; only what is drawn changes. Bodies that are not simulated are
skipped, so an inactive entity's grid keeps the pose it had.

| Method | Notes |
| --- | --- |
| `fn set_transform_interpolation(&mut self, bool)` | On by default. Turning it off restores every render consumer to its simulation pose on the next `apply_transform_interpolation`. |
| `fn transform_interpolation(&self) -> bool` | |
| `fn apply_transform_interpolation(&mut self, alpha: f32)` | `alpha` is the fraction of a step owed, clamped to `[0, 1]`. `0` draws the previous pose and `1` the current one. |

The frame loop passes the fixed-step accumulator's remaining fraction, and `1`
while physics is paused so a paused scene draws its true state. Bodies whose
pose has not changed, asleep or resting, blend to the same transform either
way, so a settled stack costs nothing visible.

## Active state

An entity carries two pieces of activation state. `Entity::active` is its own
flag, set by `Config::active` and changed by `Scene::set_entity_active`.
`Entity::active_in_hierarchy` is derived: it is true only when the entity's own
flag and every ancestor's flag are set. `Scene::is_entity_active` and
`Scene::is_active_in_hierarchy` read the same two values from a handle and
answer false for a stale or default one.

Deactivating an entity deactivates its whole subtree, because every descendant
recomputes the derived state against its parent. No descendant's own flag is
touched, so a branch reactivates to exactly the pattern it had: a child that
was individually deactivated stays inactive when its parent comes back.
Every entity whose derived state changes records one `EntityActiveChanged`
[scene change](scene-change.md), parents before children.

Inactivity suspends an entity's components; it never discards their state.

| Component | While inactive in the hierarchy |
| --- | --- |
| Voxel grid | Not drawn and not traced, so it casts no shadow and receives none. Every voxel, the palette and the transform are kept. |
| Directional, point, spot light | Not sent to the renderer. Its own `enabled` flag, color, energy and transform are kept. |
| Camera | If it is the current camera, `Scene::find_current_camera` returns `None` and the frame draws the background only. It stays the current camera and comes back when the entity is reactivated. |
| Rigid body | `simulated` is cleared: no broad-phase proxies, no contacts, no integration, no ray-cast hits, and no sleep accounting. Transform, velocities, mass, shapes and sleep state are kept, and the scene stops copying the body's transform onto its entity and stops interpolating its render pose. |
| Static body | `simulated` is cleared, with the same loss of proxies, contacts and ray-cast hits. Transform and shapes are kept. |
| Particle emitter | Suspended; its state is kept. |
| Voxel body | Both of its parts follow the rules above, and its colliders are still rebuilt from grid edits so they are correct the moment it reactivates. |

Reactivating restores every one of those in place: the same handles keep
working throughout, so nothing has to be recreated. A body that was asleep
comes back asleep, and neighbours resting on a body that goes inactive are
woken, because its contacts are removed.

Activation does not change lifetime. An inactive entity is still live, still
listed by `Scene::entities`, still reachable by `find_entity`, and still
destroyed normally by `queue_destroy_entity`, `flush_destroy_queue` and
`destroy_entity`.

## Groups

A group is a name a game gives to a set of entities. The engine stores
membership and nothing else: it never gives a group meaning, and no engine
system behaves differently because of one.

```rust
scene.add_entity_to_group(cube, "targets")?;
let targets = scene.group_entities("targets").to_vec();
for target in targets {
    scene.set_entity_active(target, false)?;
}
```

| Method | Notes |
| --- | --- |
| `Scene::add_entity_to_group(Handle, &str)` | Adding an existing membership again is one membership. |
| `Scene::remove_entity_from_group(Handle, &str)` | Removing a membership that does not exist does nothing. |
| `Scene::entity_in_group(Handle, &str) -> bool` | |
| `Scene::group_entities(&str) -> &[Handle]` | The members, in ascending handle index order. |
| `Scene::group_names() -> &[String]` | Every nonempty group, in ascending name order. |
| `Entity::groups` | The entity's own groups, in ascending name order. |

Iteration is deterministic in both directions: members come back in handle
index order and names in lexicographic order, never in hash order, so a game
that walks a group behaves identically from run to run. An empty name is
rejected with a `StageError`, and a group with no members does not exist, so
`group_names` never lists one.

Membership is generation safe. Destroying an entity removes it from every group
first, including each descendant destroyed with it, so a stale handle can never
be returned by `group_entities` and a new entity that reuses the index does not
inherit the previous occupant's memberships. Reparenting changes nothing: an
entity's groups are its own and follow it wherever it moves in the hierarchy.
Group membership is also independent of active state, so an inactive entity is
still listed by `group_entities`; test each member with
`Scene::is_active_in_hierarchy` when that matters.

A [voxel body](../voxel/voxel-body.md) split creates a new entity per piece.
Each piece inherits the source entity's groups and its derived active state, so
a target that shatters leaves its fragments in the same group and, if the
source branch was inactive, leaves them inactive too.

## Components

An entity holds at most one component of each concrete type. Attaching a second
one returns a `StageError` and changes nothing, so a rejected attachment leaves
the entity exactly as it was.

| Component | Rule |
| --- | --- |
| Camera | One per entity. |
| Directional, point, spot light | One of each per entity, so an entity may carry all three. |
| Voxel grid | One per entity. Rejected when the entity has a voxel body, which owns its own grid. |
| Rigid body, static body | An entity has at most one physics body, so rigid and static exclude each other. Both are rejected when the entity has a voxel body. |
| Voxel body | One per entity, and only on an entity with no voxel grid and no physics body. |
| Audio source, listener, zone; animation player; particle emitter | One of each per entity. |

A [voxel body](../voxel/voxel-body.md) is composite: it owns one voxel grid and
one physics body and fills those slots on its entity, so `find_voxel_grid` and
`find_rigid_body` return the objects it owns. Destroying either of them destroys
the whole voxel body, and destroying the voxel body destroys both. A split that
turns a static voxel body dynamic replaces the physics body and updates the
entity's slot with it. Either way the entity survives with the slots cleared,
free to take a new voxel body.

An entity with a voxel grid plus a physics body but no voxel body is legal and
is how a demo builds its floor: the grid draws it and the static body collides
with it.

## Lookup

| Method | Notes |
| --- | --- |
| `find_camera(Handle)` | The attached camera. |
| `find_voxel_grid(Handle)` | Includes a grid owned by a voxel body. |
| `find_voxel_body(Handle)` | |
| `find_light(LightKind, Handle)` | The directional, point or spot light. |
| `find_rigid_body(Handle)` | Includes a rigid body owned by a voxel body. |
| `find_static_body(Handle)` | Includes a static body owned by a voxel body. |
| `find_audio_source`, `find_audio_listener`, `find_audio_zone`, `find_animation_player`, `find_particle_emitter` | |

Every `find_` method returns `None` for an entity that has no such component,
for a stale entity handle, and for a default one.

The reverse direction is `camera_entity`, `voxel_grid_entity`,
`voxel_body_entity`, `light_entity(kind, handle)`, `rigid_body_entity`,
`static_body_entity` and `particle_emitter_entity`, and the general
`component_entity(kind, handle)` taking a `voxel_scene::ComponentKind`. They
return the owner, or a default handle when the component handle is stale or the
owner is gone.

Both directions are generation safe. A destroyed handle's index may be reused,
but the stored generation differs, so neither an entity nor a component handle
can ever resolve to an owner from a previous occupant of its slot. A handle
sitting in the destroy queue is checked the same way, so it cannot destroy an
entity that took over its index.
`Scene::ray_cast` wraps the physics hit with that owning entity.
