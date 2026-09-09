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
| `const Camera* find_current_camera() const noexcept` | `nullptr` when no camera is current. |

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

Every grid in the scene is drawn, and shadow and occlusion rays cross grid
boundaries.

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
frame, directional first. Disabled lights cost nothing.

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
| `PhysicsWorld& physics() noexcept` | Settings, statistics and stepping. Const overload available. |
| `void step_physics()` | One fixed step, then every rigid body's transform is copied into its attached voxel grid. The engine loop calls this; a game only calls it when running its own schedule. |

## Environment

| Method | Notes |
| --- | --- |
| `Environment& environment() noexcept` | Always present. Const overload available. |

See [Environment](environment.md) for the settings it carries.

## Example

```cpp
void start(voxel::Scene& scene) override {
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

See also: [Camera](camera.md), [Light](light.md),
[Environment](environment.md), [Voxel grid](../voxel/voxel-grid.md),
[Voxel body](../voxel/voxel-body.md),
[Rigid body](../physics/rigid-body.md), [Static body](../physics/static-body.md),
[Physics world](../physics/physics-world.md), [Handle](../core/handle.md).
