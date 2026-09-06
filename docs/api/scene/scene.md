# Scene

```cpp
#include <voxel/scene.hpp>
```

`Scene` is the container the engine renders. It owns cameras, voxel grids and
the three light types behind generational handles, plus exactly one
`Environment`. The engine creates the scene and passes it to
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
| `VoxelGrid& voxel_grid(VoxelGridHandle)` | Throws on a stale handle. Const overload available. |
| `bool has_voxel_grid(VoxelGridHandle) const noexcept` | |
| `void destroy_voxel_grid(VoxelGridHandle)` | |
| `std::span<const VoxelGridHandle> voxel_grids() const noexcept` | Unordered. Order changes when a grid is destroyed. |

Every grid in the scene is drawn, and shadow and occlusion rays cross grid
boundaries.

## Lights

The same five methods exist for each light type.

| Directional | Point | Spot |
| --- | --- | --- |
| `create_directional_light()` | `create_point_light()` | `create_spot_light()` |
| `directional_light(handle)` | `point_light(handle)` | `spot_light(handle)` |
| `has_directional_light(handle)` | `has_point_light(handle)` | `has_spot_light(handle)` |
| `destroy_directional_light(handle)` | `destroy_point_light(handle)` | `destroy_spot_light(handle)` |
| `directional_lights()` | `point_lights()` | `spot_lights()` |

Accessors throw `std::out_of_range` on a stale handle; the span accessors
return unordered views. At most 64 enabled lights are sent to the GPU per
frame, directional first. Disabled lights cost nothing.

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
[Handle](../core/handle.md).
