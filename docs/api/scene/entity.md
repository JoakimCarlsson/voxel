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

Scene creation overloads accept an `EntityHandle`, and reverse lookup methods
such as `camera_entity`, `voxel_body_entity`, and `rigid_body_entity` return the
owner. `Scene::ray_cast` wraps the physics hit with that owning entity.
