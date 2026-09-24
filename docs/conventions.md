# Conventions

## Space

- Units are metres, seconds, radians internally and degrees at the public API
  where a setter says so.
- The world is right-handed with +Y up.
- A camera or light looks down its local -Z. `Transform::basis` columns are
  right, up and back, so `-basis.z` is the forward direction.
- Screen positions in the public API are normalized device coordinates in
  [-1, 1] with +Y up. The renderer flips Y internally where Vulkan needs it.

## Projection and depth

`Projection` is API-agnostic OpenGL clip space with NDC z in [-1, 1]. The
renderer multiplies by `vulkan_depth_correction()` at its boundary,
which flips Y, reverses Z and remaps to [0, 1]. The near plane therefore maps
to depth 1 and the far plane to 0, the depth attachment clears to 0, and
pipelines compare with `Greater`.

Keeping the correction out of `Projection` means the same projection maths is
reusable and testable without a graphics API.

## Voxels

- A voxel is `VoxelGrid::voxel_size_meters`, which is 0.1 m.
- Voxel `(x, y, z)` occupies the world box from `origin + v * 0.1` to
  `origin + (v + 1) * 0.1`.
- Cells are stored x-fastest: `index = x + dims.x * (y + dims.y * z)`.
- Material 0 is empty. Materials index a 256-entry palette of linear RGB.
- Face ids 0 to 5 are +X, -X, +Y, -Y, +Z, -Z. The G-buffer stores the face id
  so the denoiser can reject history across a face change.

## Importing MagicaVoxel

MagicaVoxel disagrees with the engine on four things, and
[the vox model reader](api/voxel/vox-model.md) resolves each on import so
nothing downstream has to.

- **Handedness.** MagicaVoxel is right-handed Z-up; the world here is
  right-handed Y-up. The change of basis is the rotation `(x, y, z)` to
  `(x, z, -y)`, never the `(x, z, y)` axis swap: that swap has determinant -1
  and silently mirrors every asymmetric model. Re-anchoring the rotated box into
  the positive octant gives dimensions `(sx, sz, sy)`, and engine cell
  `(x, y, z)` is `.vox` cell `(x, sy - 1 - z, y)`.
- **Pivot.** A `.vox` node transform positions a model's centre, while a grid's
  transform origin is its min corner. The reader converts between them, so a
  model authored standing on the ground arrives standing on the ground.
- **Mirrored instances.** A node transform may encode a reflection, which a
  quaternion cannot represent and which would break a body's rotation. The
  reader bakes the mirror into the voxel data instead, so every imported basis
  is a rotation.
- **Colour space.** Palette entries are sRGB. They are converted to linear RGB,
  because colours in this API are linear and must never be pre-encoded.

The palette index carries the material: index *i*
becomes `MaterialId` *i* and its band decides density, strength, roughness and
metallic. An imported model therefore has real physics without an author
touching anything but colour. A `MATL` chunk is honoured only when it declares a
non-default type, because MagicaVoxel writes all 256 of them at defaults and
obeying that would overwrite every band's shading.

There is no voxel scale. `voxel_size_meters` is fixed and the renderer inverts a
grid's basis by transposing it, so an imported or prefab transform must stay a
rotation and a translation. A per-shape `scale` in a source asset has no
equivalent here.

## Physics

- Mass is in kilograms, density in kg/m³, force in newtons, impulse in
  newton-seconds, torque in newton-metres, angular velocity in radians per
  second.
- A body's rotation is a unit quaternion; `Transform::basis` is derived from
  it. `Quat` composes like `Basis`: `a * b` applies `b` first.
- `Basis` is also the 3x3 matrix type, so an inertia tensor is a `Basis`.
- Positions passed to `apply_impulse` and `apply_force` are world positions.
- Contact normals point from the first shape of a pair to the second.
- A voxel grid attached to a rigid body has the body origin as its grid
  origin, so the natural collider is a box offset by half the grid size.

## Light

- Every light carries a `Transform`. `direction()` is `-basis.z`, the direction
  light travels along, so a fresh light shines down -Z.
  `set_direction`, `look_at` and `look_at_from` rebuild the basis and leave the
  origin alone, except `look_at_from` which sets both.
- Light units are artistic rather than physical. GPU
  radiance is `color * energy`, so a directional light at energy 1 lights a
  surface facing it at its full albedo before exposure and tonemapping. Expect
  useful sun energies around 1 and point light energies in the single digits
  rather than the tens you would use in a physical-units renderer.
- Point and spot lights use the windowed inverse-square falloff
  `(1 - (d² / r²)²)² / max(d², 1e-4)`.
- Spot cones ramp between `angle * (1 - blend)` and `angle` with a squared
  smoothstep.
- Colours everywhere in the API are linear RGB. The swapchain is sRGB and
  applies the transfer function on write, so never pre-encode.

## Audio

- Distances are metres and the world is the same right-handed, +Y up, local -Z
  forward space as everything else, so listener and directional-source poses go
  straight from resolved entity transforms with no axis conversion.
- Durations at the public API are `AudioFrames` on the mixer clock, never
  seconds implied by a sample rate and never the render-frame index.
  `audio_frames_from_seconds` and `audio_seconds_from_frames` convert.
- Gain is a linear multiplier, clamped to at least zero. `AudioRolloff::None`
  keeps full gain at any distance; the other two fall to zero at the maximum
  distance. `audio_decibels_to_gain` converts for an author-facing control.
- Cone angles are full cone angles in degrees, not half-angles, so a
  non-directional source is 360.
- A low-pass value is 1 for fully open and 0 for fully damped, so multiplying
  two of them damps further, which is why the environment and obstruction
  combine that way.
- The output is interleaved stereo 32-bit float. `audio_channel_count` is 2 and
  `audio_default_sample_rate` is 48000; a clip at another rate is resampled.
- Bus identifiers are stable hashes of a bus's name, compared
  case-insensitively, never an editor display index.

## Shading

Lighting writes diffuse irradiance and specular separately from albedo, with
ambient occlusion in the irradiance alpha channel. Both are demodulated — the
diffuse by albedo, the specular by its tint — so the denoiser filters them
without smearing surface detail. The composite computes
`diffuse * (irradiance + ambient) + tint * (specular + ambient) + albedo * emissive`,
multiplies by exposure and tonemaps. Ambient comes from either the flat ambient
colour or the sky gradient, depending on `AmbientSource`, scaled by ambient
energy, and is attenuated by occlusion.

Roughness and metallic come from the voxel's material band, described in
[the material reference](api/voxel/material.md). Metals take their albedo as
the specular tint and lose the diffuse term; dielectrics use a fixed 0.04.

## Code

- C++23 without compiler extensions.
- **Write no comments in code**, not even documentation comments. The only
  permitted comment is the `} // namespace` closer clang-format emits.
  Contracts belong in names, types, tests and these documents.
- Format first-party C++ with the repository `.clang-format`. Clang-tidy runs
  automatically for first-party targets during normal builds when installed;
  fix its diagnostics rather than disabling checks locally.
- Files and directories use `snake_case`, types use `PascalCase`, functions and
  variables use `snake_case`.
- Keep public APIs small and intentional. Prefer value types and stable handles
  over exposing ownership or backend details.
- Compile with warnings enabled. Suppress warnings only around third-party
  code, with the smallest possible scope.
- Keep commits and changes scoped. Do not add speculative subsystems before
  their contracts and responsibilities are defined.

Two clang-tidy checks shape the API more than the others.
`bugprone-easily-swappable-parameters` rejects adjacent parameters of the same
type unless they are used together in one expression, which is why
`ClipRange`, `VoxelBox` and similar aggregates exist. `performance-enum-size`
requires a `std::uint8_t` base on small enumerations.
