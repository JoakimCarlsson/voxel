# Camera

```rust
use voxel_engine::prelude::Camera;
use voxel_scene::CameraSource;
```

A perspective or orthographic camera without scene-node machinery. It is plain
data plus a `CameraSource` view of it that derives matrices and answers ray
queries; there is no controller. Orbit, fly and follow behaviour is game code
that writes `transform` each frame or moves the camera's entity.

Cameras are created through [`Scene::create_camera`](scene.md) or
`create_camera_on`. A scene may hold several; `Scene::set_current_camera` picks
the one that renders. A camera whose entity is inactive in the hierarchy does
not render even while it is the current one, and the frame draws the background
alone; see [Entity](entity.md).

The camera looks down its local -Z. The aspect ratio is never stored: the
renderer supplies it each frame, and the query methods take it as an argument.

## Fields

| Field | Default | Meaning |
| --- | --- | --- |
| `transform: Transform` | identity | The global transform. Overwritten from the entity whenever the entity moves, so move a camera that follows an entity with `Scene::set_entity_transform`; writing `transform` directly is for a camera whose entity stays put. |
| `orthographic: bool` | `false` | `false` is perspective and uses `fov_degrees` and the clip range; `true` is orthographic and uses `size` and the clip range. |
| `keep_width: bool` | `false` | When `true`, `fov_degrees` is treated as horizontal and the vertical field of view varies with aspect; when `false` it is vertical. |
| `h_offset: f32` | `0` | Shifts the eye along its right axis, in metres. |
| `v_offset: f32` | `0` | Shifts the eye along its up axis, in metres. |

The remaining values are private and set through clamping setters, with getters
of the same name minus `set_`.

## Projection

| Method | Default | Notes |
| --- | --- | --- |
| `fn set_perspective(&mut self, fov_y_degrees: f32, clip: ClipRange)` | | Switches to perspective and applies both values through the clamping setters. |
| `fn set_orthographic(&mut self, size: f32, clip: ClipRange)` | | Switches to orthographic and applies both values. |
| `fn set_fov_degrees(&mut self, f32)` | `75` | Field of view in degrees, clamped to [1, 179]. |
| `fn set_size(&mut self, f32)` | `1` | Orthographic vertical extent in metres, clamped to at least 0.001. |
| `fn set_clip_range(&mut self, ClipRange)` | `{0.05, 4000}` | Near clamped to at least 0.001; far forced at least 0.001 beyond near. |

`ClipRange` is `voxel_math::projection::ClipRange { z_near, z_far }`. Getters:
`fov_degrees`, `size`, `clip_range`.

Setters clamp rather than failing. `voxel_scene::clamp_fov`, `clamp_size` and
`clamp_clip` are the same limits as plain functions.

## Placement

| Method | Notes |
| --- | --- |
| `fn look_at(&mut self, target: Vec3, up: Vec3)` | Rotates in place to face the target. |
| `fn look_at_from(&mut self, position: Vec3, target: Vec3, up: Vec3)` | Sets both position and orientation. |

Set `transform` directly to move the camera or to set a pose of your own;
`transform.origin` is the position and the basis columns give the axes:
forward is `-basis.z`, right `basis.x` and up `basis.y`. Pass `Vec3::new(0.0,
1.0, 0.0)` as `up` for the usual world up.

## Offsets

`h_offset` and `v_offset` move the rendering eye without changing
`transform.origin`. They appear in `camera_transform()` and therefore in every
matrix and ray query.

## Derived values and queries

`Camera::source()` returns a `CameraSource`, a copy of the camera that carries
the derived values and the queries. `Scene::current_camera_source()` returns the
current camera's source with transforms resolved, or `None` when no camera
renders.

| Method of `CameraSource` | Returns |
| --- | --- |
| `fn camera_transform(&self) -> Transform` | Orthonormalized transform with the h and v offsets applied. This is the eye the renderer uses. |
| `fn view_matrix(&self) -> Mat4` | World to view. |
| `fn projection_matrix(&self, aspect: f32) -> Mat4` | Honours the mode and `keep_width`. |
| `fn capture(&self, aspect: f32) -> render::Camera` | The camera as the renderer takes it. |

Screen positions are normalized device coordinates in [-1, 1] with +Y up, given
as `[f32; 2]`.

| Method of `CameraSource` | Returns |
| --- | --- |
| `fn ray_origin(&self, ndc: [f32; 2], aspect: f32) -> Vec3` | The eye for a perspective camera; a point on the near plane for an orthographic one. |
| `fn ray_normal(&self, ndc: [f32; 2], aspect: f32) -> Vec3` | Unit world-space ray direction. |
| `fn local_ray_normal(&self, ndc: [f32; 2], aspect: f32) -> Vec3` | The same direction in camera space. |
| `fn unproject(&self, world: Vec3, aspect: f32) -> Option<[f32; 2]>` | NDC for a world point, or `None` when it lies on the focal plane. |
| `fn project_position(&self, ndc: [f32; 2], aspect: f32, z_depth: f32) -> Vec3` | World point at `z_depth` metres in front of the eye. |
| `fn is_behind(&self, world: Vec3) -> bool` | True when the point is nearer than the near plane. |

## Example

```rust
if let Some(camera) = scene.camera_mut(handle) {
    camera.set_perspective(60.0, ClipRange { z_near: 0.05, z_far: 100.0 });
    camera.look_at_from(
        Vec3::new(3.4, 2.2, 3.6),
        Vec3::new(0.8, 0.3, 0.8),
        Vec3::new(0.0, 1.0, 0.0),
    );
}
scene.set_current_camera(handle)?;

if let Some(source) = scene.current_camera_source() {
    let origin = source.ray_origin([0.0, 0.0], frame.aspect_ratio);
    let direction = source.ray_normal([0.0, 0.0], frame.aspect_ratio);
}
```

See also: [Projection](../core/projection.md), [Math](../core/math.md),
[Scene](scene.md).
