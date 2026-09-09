# Entity

`Entity` is the scene's stable, named, spatial object. Game concepts such as a
character, vehicle, projectile, or trigger are represented by entities while
their behavior remains in game code. Cameras, lights, voxel grids, and
scene-owned physics bodies attach to an entity and use its global transform.

Create entities with `Scene::create_entity(EntityConfig)`. Names must be
nonempty and unique among siblings. `Entity::transform()` is local to the
parent; `Scene::entity_global_transform()` resolves the complete hierarchy.

```cpp
const voxel::EntityHandle vehicle = scene.create_entity({"Vehicle"});
voxel::Transform wheel_pose{};
wheel_pose.origin = {0.8F, -0.4F, 1.1F};
const voxel::EntityHandle wheel =
    scene.create_entity({"FrontLeftWheel", wheel_pose, vehicle});
```

`set_entity_transform` changes the local transform.
`set_entity_global_transform` derives the corresponding local transform.
`reparent_entity` rejects cycles and keeps the global transform by default.
`find_entity` follows slash-separated child names from a supplied root.

Destroying an entity recursively destroys its descendants and all attached
scene components. Handles are generational and become invalid after removal.

`Scene::queue_destroy_entity` is the form to use while the scene is running. It
records the handle and nothing more, so the entity stays live, visible and
simulated until `Scene::flush_destroy_queue` runs at the single frame boundary
the engine reserves for it. `Scene::destroy_entity` destroys immediately and is
for setup and teardown, where the caller knows nothing else refers to the
subtree. [Scene](scene.md) has both contracts, and every step of a destruction
is reported in the [scene change](scene-change.md) stream.

## Components

An entity holds at most one component of each concrete type. Attaching a second
one throws `std::invalid_argument` and changes nothing, so a rejected
attachment leaves the entity exactly as it was.

| Component | Rule |
| --- | --- |
| Camera | One per entity. |
| Directional, point, spot light | One of each per entity, so an entity may carry all three. |
| Voxel grid | One per entity. Rejected when the entity has a voxel body, which owns its own grid. |
| Rigid body, static body | An entity has at most one physics body, so rigid and static exclude each other. Both are rejected when the entity has a voxel body. |
| Voxel body | One per entity, and only on an entity with no voxel grid and no physics body. |

A [voxel body](../voxel/voxel-body.md) is composite: it owns one voxel grid and
one physics body and fills those slots on its entity, so `find_voxel_grid` and
`find_rigid_body` return the objects it owns. Destroying either of them destroys
the whole voxel body, and destroying the voxel body destroys both. A split that
turns a static voxel body dynamic replaces the physics body and updates the
entity's slot with it. Either way the entity survives with the slots cleared,
free to take a new voxel body.

An entity with a voxel grid plus a physics body but no voxel body is legal and
is how the demo builds its floor: the grid draws it and the static body collides
with it.

## Lookup

| Method | Notes |
| --- | --- |
| `find_camera(EntityHandle)` | The attached camera, or a default handle. |
| `find_voxel_grid(EntityHandle)` | Includes a grid owned by a voxel body. |
| `find_voxel_body(EntityHandle)` | |
| `find_directional_light(EntityHandle)` | |
| `find_point_light(EntityHandle)` | |
| `find_spot_light(EntityHandle)` | |
| `find_rigid_body(EntityHandle)` | Includes a rigid body owned by a voxel body. |
| `find_static_body(EntityHandle)` | Includes a static body owned by a voxel body. |

Every `find_` method is `noexcept` and returns a default handle for an entity
that has no such component, for a stale entity handle, and for a default one.

The reverse direction is `camera_entity`, `voxel_grid_entity`,
`voxel_body_entity`, `directional_light_entity`, `point_light_entity`,
`spot_light_entity`, `rigid_body_entity`, and `static_body_entity`. They throw
`std::out_of_range` for a stale component handle and otherwise return the owner,
or a default handle when the owner is gone.

Both directions are generation safe. A destroyed handle's index may be reused,
but the stored generation differs, so neither an entity nor a component handle
can ever resolve to an owner from a previous occupant of its slot. A handle
sitting in the destroy queue is checked the same way, so it cannot destroy an
entity that took over its index.
`Scene::ray_cast` wraps the physics hit with that owning entity.
