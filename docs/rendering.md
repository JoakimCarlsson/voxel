# Rendering

The renderer raymarches voxels rather than meshing them. Every frame traces
primary rays into a G-buffer, then traces one jittered shadow ray per light and
two ambient-occlusion rays per pixel, then denoises the result across time and
space before compositing.

Everything here is internal. Games see only the
[Scene](api/scene/scene.md) and [Environment](api/scene/environment.md).

## Frame structure

`VoxelRendererVulkan::record_offscreen` runs before the swapchain pass;
`record_composite` runs inside it, ahead of the user interface and Dear
ImGui.

`build_render_frame` only collects grids, lights and a current camera whose
owning entity is active in the hierarchy, so an inactive branch of the scene
never reaches the GPU: it costs no grid slot, no light slot and no trace time,
and it casts and receives nothing. Nothing about it is discarded, so
reactivating the branch puts it back in the next frame unchanged. See
[Entity](api/scene/entity.md).

| # | Pass | Kind | Reads | Writes |
| --- | --- | --- | --- | --- |
| 1 | Upload | Host | `RenderFrame` | Frame uniforms, lights, grid table, voxels, palettes |
| 2 | Primary | Fragment, own rendering scope | Set 0 | G-buffer position, albedo, surface and material, depth |
| 3 | Lighting | Compute, 8x8 groups | G-buffer, set 0 | Noisy irradiance, occlusion and specular |
| 4 | Temporal | Compute | Noisy, previous history, G-buffer | Current history irradiance, specular and metadata |
| 5 | À-trous, three times | Compute | History, then filter images | Filtered irradiance and specular |
| 6 | Composite | Fragment, swapchain pass | Filtered irradiance and specular, G-buffer, set 0 | Swapchain colour |
| 7 | Debug lines | Fragment, swapchain pass | Vertex buffer, set 0 | Swapchain colour |
| 8 | User interface | Fragment, swapchain pass | Interface draw data, glyph atlas | Swapchain colour |

The à-trous iterations use step sizes 1, 2 and 4 and ping-pong
`history -> filter A -> filter B -> filter A`. The diffuse and specular
chains run the same shader over separate images, so each iteration dispatches
twice and the denoiser costs roughly double what a diffuse-only pipeline would.
That is the price of roughness and metallic meaning anything.

## Debug line pass

`DebugPassVulkan` draws the physics debug views described in
[Physics](physics.md). `RenderFrame::debug_vertices` carries position and
linear colour per vertex, two per line; the pass writes them into a
host-visible vertex buffer capped at `max_debug_vertices` and issues one
line-list draw after the composite, inside the swapchain pass.

It reads `view_projection` straight out of set 0, so it needs no descriptors
of its own, which is why the frame set layout includes the vertex stage. The
pipeline tests depth with `Greater`, matching the reversed-Z convention, and
does not write it, so lines are occluded by voxels but never occlude each
other. Line width is 1.0, which needs no device feature.

## User interface pass

`UiRendererVulkan` draws the [control tree](ui.md) after the composite, inside
the swapchain pass and before Dear ImGui, so a game's interface sits over the
scene and the editor's panels sit over both.

`DrawCanvas` produces one vertex buffer, one 32-bit index buffer and a list of
draw commands, each carrying a clip rectangle and a texture. The pass uploads
both buffers into host-visible memory, grows them when a frame needs more, and
issues one `drawIndexed` per command with the clip applied as a scissor. There
is one pipeline: alpha blended with premultiplied output, no depth test or
write, the screen transform in a push constant and a single combined image
sampler in set 0.

`ui.frag.hlsl` branches on a per-vertex mode. A textured quad samples the bound
image; a glyph samples the atlas's alpha channel and tints it; a rounded fill or
stroke ignores the texture and evaluates a rounded-box signed distance field
from the rectangle's centre, half extents and radius, antialiased with
`fwidth`. Rounded corners are therefore resolution-independent and cost no
extra geometry, which is why the quad is grown by a pixel and a half before it
is emitted.

Glyphs are rasterised by `FontAtlas` with stb_truetype, cached per codepoint
and size, and packed into an RGBA atlas that doubles when it fills; a white
block in its corner is what untextured geometry samples. The atlas is
re-uploaded only on the frames that baked something new.

## Render targets

`RenderTargetsVulkan` owns every offscreen image, recreates them when the
extent changes, and bumps a generation counter so passes rebuild their
descriptor sets. Format support is queried at creation and a missing feature
throws with the format name.

| Image | Format | Contents |
| --- | --- | --- |
| `gbuffer_position` | `R32G32B32A32_SFLOAT` | World hit position, view distance in `w`, 0 means miss |
| `gbuffer_albedo` | `R16G16B16A16_SFLOAT` | Linear albedo, emissive in `a` |
| `gbuffer_material` | `R8G8_UNORM` | Roughness in `r`, metallic in `g` |
| `irradiance_noisy` | `R16G16B16A16_SFLOAT` | Direct diffuse irradiance, ambient occlusion in `a` |
| `specular_noisy` | `R16G16B16A16_SFLOAT` | Direct specular, demodulated by the specular tint |
| `history_irradiance[2]` | `R16G16B16A16_SFLOAT` | Accumulated irradiance, ping-pong by frame parity |
| `history_specular[2]` | `R16G16B16A16_SFLOAT` | Accumulated specular, ping-pong by frame parity |
| `history_meta[2]` | `R32G32_UINT` | View distance bits, face id and sample count |
| `filter_a`, `filter_b` | `R16G16B16A16_SFLOAT` | À-trous ping-pong for diffuse |
| `specular_filter_a`, `specular_filter_b` | `R16G16B16A16_SFLOAT` | À-trous ping-pong for specular |

Non-attachment images stay in the general layout and are read by subscript on
an `RWTexture2D`, so the renderer uses no samplers. The G-buffer flips between
colour-attachment and general layout around the primary pass.

## Descriptor layout

Set 0 is shared by every pass and owned by `FrameResourcesVulkan`:

| Binding | Type | Contents |
| --- | --- | --- |
| 0 | Uniform buffer | `FrameUniforms`, 320 bytes, std140 |
| 1 | Storage buffer | `GpuLight[]`, 64 bytes each, up to 64 lights |
| 2 | Storage buffer | `GridRecord[]`, 80 bytes each, up to 64 grids: origin, dims, buffer offsets, the three basis columns and each column's inverse square length |
| 3 | Storage buffer | Packed voxel material bytes, four per 32-bit word |
| 4 | Storage buffer | Palettes, 256 entries per grid, two `vec4` each: `(rgb, emissive)` then `(roughness, metallic, _, _)` |

Every offset in those structures is pinned by `static_assert` in
`engine/renderer/voxel_constants.hpp` and checked again in
`engine/tests/test_voxel_constants.cpp`.

Set 1 belongs to each pass and holds its storage images. A pass rebuilds it
whenever the render-target generation changes.

All grids are packed into one voxel buffer and one palette buffer, indexed
through the grid table, so a shadow or occlusion ray started in one grid can
hit any other. The pack is redone only when the list of grid handles or their
`version()` changes. When only a `transform_version()` changes, which is what
a moving rigid body does every step, just the 80-byte records are rewritten.

## Primary pass

A full-screen triangle generates a camera ray per pixel from the frame
uniforms, then `trace_closest` walks every grid with an Amanatides-Woo DDA,
each grid bounded by the closest hit so far. The ray is carried into each
grid's space by `world_to_grid` before the DDA, so a grid attached to a rotating
rigid body renders without any change to the traversal. A record's basis columns
may be scaled, so the transpose is not the inverse: each record also carries
`1 / dot(column, column)` per column, and `world_to_grid` scales the transposed
product by it, which inverts a rotation-and-scale basis exactly. Origin and
direction take the same map, so `t` still needs no rescaling. On a hit the
pass writes the world position, the view distance, the palette colour and
emissive, the roughness and metallic pair, and the surface id
`grid * 8 + face`, and sets `SV_Depth` from the view-projection. The face id
stays in grid space; the lighting pass turns `face_normal(face)` into a world
normal with `grid_to_world_normal`, the inverse transpose, which is what keeps a
non-uniform scale from tilting a face's shading. On a miss it writes zeroes and depth
zero, so the G-buffer is always fully defined.

## Lighting pass

Ray origins are offset half a voxel along the face normal to avoid
self-intersection. Per light the pass culls first, on range, cone angle and
`N·L`, then traces at most one shadow ray:

- A directional light jitters its direction inside a disc of radius
  `tan(angular_size / 2)`, which is what makes the penumbra widen with angular
  size.
- A point or spot light picks a point on a disc of radius `size` facing the
  shaded point and traces a segment to it.
- `trace_any` exits on the first solid voxel.

Ambient occlusion traces two cosine-weighted hemisphere rays, limited to
`ambient_occlusion_distance` metres, and writes the unoccluded fraction into
alpha.

Random numbers come from interleaved gradient noise over the pixel
coordinate, offset per frame by the R2 sequence and salted per light and per
occlusion ray. There is no noise texture to load.

## Temporal pass

The world position is reprojected through the previous frame's
view-projection. A history tap is rejected when the reprojected `w` is
non-positive, when the tap falls off screen, when the surface id differs, or
when the stored view distance differs by more than
`0.02 * expected + half a voxel`. The metadata image packs the surface id in
the low 16 bits and the sample count above it.
Surviving taps are combined with 2x2 bilinear weights.

The sample count rises to `history_limit` and the blend is `1 / count`, so a
still camera converges quickly. `history_limit` is 32 normally and drops to 4
on any frame where the light list or the environment changed, which is what
keeps a scripted sun from ghosting. Resizing recreates the history images and
clears the metadata to zero, so every pixel starts fresh.

## À-trous pass

Each iteration is a five-tap cross on each axis with B3-spline weights, spaced
by the step size. A tap contributes only when its face id matches, and is
weighted by world-space distance to the centre and by luminance difference.
This keeps edges between faces sharp while smoothing the stochastic noise.

## Composite

Misses take the sky or the flat background colour depending on
`BackgroundMode`. Hits compute
`diffuse * (irradiance + ambient) + tint * (specular + ambient) + albedo * emissive`,
where `ambient` is `frame.ambient * occlusion`, `tint` is
`mix(0.04, albedo, metallic)` and `diffuse` is `albedo * (1 - metallic)`.
The ambient term is reflected by the specular tint as well as the diffuse
colour, which is what stops metals from reading as black without an
environment probe.
The result is multiplied by exposure and tonemapped with the ACES fit or left
linear, then written to the sRGB swapchain, which applies the transfer
function.

The gradient sky blends horizon to top above the horizon and horizon to ground
below it, scaled by sky energy, and adds a disc for every directional light
whose sky mode includes the sky.

## Shaders

Sources live in `engine/shaders`, written in HLSL. `dxc` compiles each entry
point to SPIR-V at build time with `-spirv -fspv-target-env=vulkan1.3
-fvk-use-gl-layout`, so uniform buffers keep std140 and storage buffers std430,
and the result is embedded through `engine/renderer/shaders_vulkan.hpp`, so
there is no runtime file loading. Every entry point is named `main`; the stage
comes from the file name, `.vert`, `.frag` or `.comp` before `.hlsl`. Editing
any `.hlsli` include rebuilds every shader.

Descriptor sets and bindings are pinned with `[[vk::binding(binding, set)]]`
and storage-image formats with `[[vk::image_format(...)]]`, so the SPIR-V
matches the layouts `FrameResourcesVulkan` and each pass create. Read-only
storage images are still declared `RWTexture2D`: they are bound as storage
images in the general layout, never sampled.

| File | Role |
| --- | --- |
| `fullscreen.vert.hlsl` | Three-vertex triangle, outputs clip-space xy |
| `grid_box.vert.hlsl` | One box per grid, bounding the primary pass |
| `primary.frag.hlsl` | Camera rays into the G-buffer |
| `lighting.comp.hlsl` | Shadow rays, light falloff, GGX specular, ambient occlusion |
| `light_cluster.comp.hlsl` | Per-tile bounds and the light bitmask |
| `temporal.comp.hlsl` | Reprojection and accumulation |
| `atrous.comp.hlsl` | Edge-aware spatial filter, step in a push constant |
| `composite.frag.hlsl` | Sky, albedo, exposure, tonemap |
| `world_build.comp.hlsl` | Grid voxels into the world id volume |
| `world_downsample.comp.hlsl` | One occupancy level from the one below |
| `debug.vert.hlsl`, `debug.frag.hlsl` | Debug line list |
| `frame.hlsli` | Set 0 declarations, camera ray, face id helpers |
| `trace.hlsli` | `trace_grid` over one grid |
| `world_trace.hlsli` | `world_trace_any` over the world volume |
| `noise.hlsli` | Interleaved gradient noise, disc and hemisphere sampling |
| `lighting.hlsli` | Windowed inverse square, spot cone, luminance, GGX |
| `sky.hlsli` | Gradient sky and sun discs |
| `tonemap.hlsli` | ACES fit |

See [Conventions](conventions.md) for the coordinate, depth and light-unit
conventions these passes assume, and [Architecture](architecture.md) for the
recorder boundary the renderer plugs into.
