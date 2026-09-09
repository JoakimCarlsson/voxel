# Camera

```cpp
#include <voxel/camera.hpp>
```

A perspective or orthographic camera without scene-node machinery. It is plain
data plus derived matrices and ray queries; there is no controller. Orbit, fly
and follow behaviour is game code
that writes `position` and `target` each frame.

Cameras are created through [`Scene::create_camera`](scene.md). A scene may
hold several; `Scene::set_current_camera` picks the one that renders. A camera
whose entity is inactive in the hierarchy does not render even while it is the
current one, and the frame draws the background alone; see
[Entity](entity.md).

The camera looks down its local -Z. The aspect ratio is never stored: the
renderer supplies it each frame, and the query methods take it as an argument.

## Enumerations

| `ProjectionMode` | Meaning |
| --- | --- |
| `Perspective` | Uses `fov_degrees` and the clip range. Default. |
| `Orthographic` | Uses `size` and the clip range. |

| `KeepAspect` | Meaning |
| --- | --- |
| `Width` | `fov_degrees` is treated as horizontal; vertical field of view varies with aspect. |
| `Height` | `fov_degrees` is vertical. Default. |

## Projection

| Method | Default | Notes |
| --- | --- | --- |
| `void set_perspective(float fov_y_degrees, ClipRange clip)` | | Switches mode and applies both values through the clamping setters. |
| `void set_orthographic(float size, ClipRange clip)` | | Switches mode and applies both values. |
| `void set_projection_mode(ProjectionMode)` | `Perspective` | Switches mode without touching parameters. |
| `void set_fov_degrees(float)` | `75` | Vertical field of view in degrees, clamped to [1, 179]. |
| `void set_size(float)` | `1` | Orthographic vertical extent in metres, clamped to at least 0.001. |
| `void set_clip_range(ClipRange)` | `{0.05, 4000}` | Near clamped to at least 0.001; far forced above near. |
| `void set_z_near(float)` / `set_z_far(float)` | | Convenience wrappers with the same clamping. |
| `void set_keep_aspect(KeepAspect)` | `Height` | |

Getters: `projection_mode`, `fov_degrees`, `size`, `clip_range`, `z_near`,
`z_far`, `keep_aspect`.

Setters clamp rather than throwing, because the public layer has no logging.
The clamps are pinned by `engine/tests/test_camera.cpp`.

## Placement

| Method | Notes |
| --- | --- |
| `void set_transform(const Transform&)` | |
| `void set_position(Vec3)` | Moves the origin, keeps the orientation. |
| `void look_at(Vec3 target, Vec3 up = world_up)` | Rotates in place to face the target. |
| `void look_at_from(Vec3 position, Vec3 target, Vec3 up = world_up)` | Sets both position and orientation. |

Getters: `transform`, `position`, and the basis accessors `forward` (`-basis.z`),
`right` (`basis.x`) and `up` (`basis.y`).

## Offsets

| Method | Default | Notes |
| --- | --- | --- |
| `void set_h_offset(float meters)` | `0` | Shifts the eye along its right axis. |
| `void set_v_offset(float meters)` | `0` | Shifts the eye along its up axis. |

Offsets move the rendering eye without changing `position()`. They appear in
`camera_transform()` and therefore in every matrix and ray query.

## Derived values

| Method | Returns |
| --- | --- |
| `Transform camera_transform() const noexcept` | Orthonormalized transform with the h and v offsets applied. This is the eye the renderer uses. |
| `Mat4 view_matrix() const noexcept` | World to view. |
| `Projection projection(float aspect) const noexcept` | Honours the mode and `KeepAspect`. |

## Ray and screen queries

Screen positions are normalized device coordinates in [-1, 1] with +Y up.

| Method | Returns |
| --- | --- |
| `Vec3 project_ray_origin(Vec2 ndc, float aspect)` | The eye for a perspective camera; a point on the near plane for an orthographic one. |
| `Vec3 project_ray_normal(Vec2 ndc, float aspect)` | Unit world-space ray direction. |
| `Vec3 project_local_ray_normal(Vec2 ndc, float aspect)` | The same direction in camera space. |
| `std::optional<Vec2> unproject_position(Vec3 world, float aspect)` | NDC for a world point, or `std::nullopt` when it lies on the focal plane. |
| `Vec3 project_position(Vec2 ndc, float aspect, float z_depth)` | World point at `z_depth` metres in front of the eye. |
| `bool is_position_behind(Vec3 world)` | True when the point is nearer than the near plane. |

## Example

```cpp
voxel::Camera& camera = scene.camera(handle);
camera.set_perspective(60.0F, voxel::ClipRange{0.05F, 100.0F});
camera.look_at_from(voxel::Vec3{3.4F, 2.2F, 3.6F},
                    voxel::Vec3{0.8F, 0.3F, 0.8F});
scene.set_current_camera(handle);
```

See also: [Projection](../core/projection.md), [Math](../core/math.md),
[Scene](scene.md), [Conventions](../../conventions.md).
