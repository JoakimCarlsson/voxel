# Rendering

The renderer raymarches voxels rather than meshing them. Every frame traces
primary rays into a G-buffer, evaluates lighting analytically and without noise
at full resolution, then traces one jittered shadow ray per light and two
ambient-occlusion rays at every other pixel on each axis. Only the visibility
those rays measure is noisy, so only that is denoised, at the same half
resolution, before the composite upsamples it and multiplies it back in.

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

The primary pass draws only grids whose transformed bounds intersect the camera
frustum. Its visible-grid index buffer preserves the full grid table indices
stored in the G-buffer. Grids away from the camera are drawn first, nearest
first, as the front faces of their boxes with `primary_front.frag.hlsl`, which
declares `SV_DepthLessEqual` so the depth test can reject a box that lies behind
what is already drawn before its fragment shader traces anything. Grids within
two near-plane distances and a quarter metre of the camera, whose front faces
would be clipped, follow as back faces with `primary.frag.hlsl`. The visible-grid
buffer holds the first group and then the second, and a push constant gives the
draw its first entry. Off-screen grids remain in the world volume and grid
table so they can cast shadows into the view; visibility rays run from visible
surfaces rather than from every grid.

| # | Pass | Kind | Reads | Writes |
| --- | --- | --- | --- | --- |
| 1 | Upload | Host | `RenderFrame` | Frame uniforms, lights, grid table, voxels, palettes |
| 1b | World volume | Compute | Grid table, voxels | World ids and occupancy, only where a grid changed |
| 1c | Cloud shadow | Compute, 8x8 groups, 256x256, only with clouds enabled; the first frame also generates the cloud noise | Cloud noise, set 0 | Cloud shadow map |
| 1d | Cover map | Compute, 8x8 groups, 256x256, only while wetness, puddles or snow are set or a field particle effect stops at cover | World volume, set 0 | Cover map |
| 2 | Primary | Fragment, own rendering scope | Set 0, cover map | G-buffer position, albedo, surface and material, depth |
| 3 | Lighting | Compute, 8x8 groups, full resolution | G-buffer, set 0 | Unshadowed irradiance and specular |
| 3b | Visibility | Compute, 8x8 groups, half resolution | G-buffer, set 0 | Noisy visibility |
| 4 | Temporal | Compute, half resolution | Noisy visibility, previous history, G-buffer, set 0 | Current visibility history and metadata, filter input |
| 5 | À-trous, twice | Compute, half resolution | Filter images, G-buffer | Filtered visibility |
| 5a | Fog shadow | Compute, 4x4x4 groups, one thread per 0.5 m cell | Set 0 | Sun visibility volume |
| 5b | Fog march | Compute, 8x8 groups, quarter resolution | G-buffer position, sun visibility volume, set 0 | Noisy in-scattering and transmittance |
| 5c | Fog resolve | Compute, quarter resolution | Noisy fog, previous fog history, G-buffer position, set 0 | Current fog history, resolved fog |
| 5c2 | Clouds, march and resolve | Compute, 8x8 groups, half resolution, only with clouds enabled | Cloud noise, previous cloud history, set 0 | Cloud light and sky visibility, current history, resolved clouds |
| 5d | Particle lighting | Compute, 64 particles per group, skips unlit and analytic particles | Sorted particles, density volume, set 0 | One SH lighting record per particle |
| 5e | Particles | Vertex and fragment, own rendering scope; simulated particles of the `scene` layer, then each field effect's particles and impacts | Particle buffers, field records, cover map, G-buffer position, depth | Particle radiance and transmittance |
| 5e2 | Reflections | Compute, 8x8 groups, half resolution, only while surface weather is set | G-buffer position, surface and material, world volume, set 0 | Mirror radiance for glossy pixels |
| 5f | HDR composite | Compute, full resolution | Unshadowed lighting, filtered visibility, resolved fog, particles, G-buffer, set 0 | Current HDR colour |
| 5g | Temporal antialiasing | Compute, full resolution | Current HDR colour, previous colour and metadata, G-buffer, particles, set 0 | Current colour history and metadata |
| 5h | Exposure meter | Compute, one 8x8 group, only in `Auto` exposure mode | Current HDR colour history, set 0 | Log-average luminance, read by the host after the next fence wait |
| 5i | Bloom | Compute, half resolution down to 1/32 | Current HDR colour history and bloom levels | Five downsample levels and four upsample levels |
| 5j | Sharp particles | Vertex and fragment, own rendering scope, only while a particle effect draws in the `sharp` layer | Particle buffers, field records, cover map, depth, set 0 | Sharp layer radiance and transmittance |
| 6 | Tone map | Fragment, swapchain pass | Current colour history, bloom, sharp layer, set 0 | Swapchain colour |
| 7 | Debug lines | Fragment, swapchain pass | Vertex buffer, set 0 | Swapchain colour |
| 8 | User interface | Fragment, swapchain pass | Interface draw data, glyph atlas | Swapchain colour |

The temporal pass writes the filter input into filter B, and the à-trous
iterations use step sizes 1 and 2 and ping-pong
`filter B -> filter A -> filter B`, so the HDR composite reads filter B. Diffuse visibility, specular visibility and occlusion travel
together in one image, so the denoiser is one chain whatever the material.

The full resolution HDR composite is accumulated before exposure and tone
mapping, while the game interface and editor UI are drawn after tone mapping.
When `Environment::taa_enabled()` is true, the camera projection and ray
origins use the same eight sample Halton jitter sequence, covering subpixel
positions over successive frames. The TAA pass
reprojects opaque pixels through each grid's previous transform and the
previous jittered camera projection; sky pixels reproject by view direction.
It bilinearly gathers valid history using surface identity and view distance,
clamps it to the current 3x3 colour range, and blends in at least 5% of the
new sample. `taa_history_weight` can lower the retained history further.
Silhouette pixels admit a smaller amount of cross-surface
history to smooth coverage without keeping long ghost trails. Particle opacity,
additive particle radiance and glass coverage increase the new sample's weight
because those surfaces do not provide independent motion vectors. Resize
clears history. The previous colour is stored in HDR with a
sample count; metadata stores its surface and view distance. Disabling TAA
removes projection jitter and outputs the current HDR sample.

Bloom extracts bright pixels with a soft knee at the scene's linear HDR
threshold, then builds five half-resolution levels by 2x2 downsampling.
Upsampling blends each level with a filtered coarser level. The final pass
bilinearly samples the half-resolution bloom image, adds it to the resolved HDR
colour using the scene's intensity, and applies exposure and tonemapping.
Bloom stays outside TAA history. Disabling it or setting intensity to zero
skips the pyramid.
The lower-resolution wide blur follows the performance approach described in
[Unreal Engine's bloom documentation](https://dev.epicgames.com/documentation/unreal-engine/bloom-in-unreal-engine).

`Environment::shadow_softness()` scales the light disc sampled by the visibility
pass. Zero, or disabling soft shadows, sends shadow rays toward the light's
centre. The per-light angular size or emitter size still supplies the base
radius; direct light shading and the sun disc keep that authored size.

The method follows the sample jitter and history validation approach described
by [Karis's temporal supersampling talk](https://advances.realtimerendering.com/s2014/)
and the [NVIDIA TAA survey](https://research.nvidia.com/labs/rtr/publication/yang2020survey/).
Its particle handling follows [AMD's reactive mask guidance](https://gpuopen.com/manuals/fidelityfx_sdk/techniques/super-resolution-temporal/).

## Particle passes

`ParticlePassVulkan` draws [particles](particles.md) in two steps, after the
denoiser and before the composite. The upload, on the host, sorts the frame's
particles back to front by camera distance, keeps the nearest
`particle_render_limit` (131072), packs them into 64-byte records beside one
48-byte record per effect style, and splats every self-shadowing volumetric
particle into a density grid of at most 32 cells per axis fitted around them.

`particle_light.comp.hlsl` then lights each particle once: the ambient term,
attenuated by the density above it, plus every light's unshadowed contribution
towards its centre, times one `world_trace_any` shadow ray and, for volumetric
effects, the density volume's transmittance along the same direction, marched a
cell at a time for up to 48 cells. It stores the result as an order-1 spherical
harmonic per channel, so the fragment shader can light any normal from it with
four multiply-adds.

The draw expands each particle into a quad in `particle.vert.hlsl` from
`SV_VertexID`, with no vertex buffer, and shades it in `particle.frag.hlsl`.
It renders into `particles`, cleared to `(0, 0, 0, 1)`, with the primary pass's
depth attached for testing (`GreaterOrEqual`, reversed Z) but not writing. The
one pipeline blends colour as `src + dst * (1 - src.a)` and alpha as
`dst * (1 - src.a)`, so the image holds premultiplied radiance and the
transmittance of everything drawn. An additive particle writes an alpha of zero,
which is why alpha and additive particles share one sorted stream. Soft
particles read `gbuffer_position.w` and fade within their soft distance of it.

Set 1 of both particle pipelines holds the particle, style and lighting
buffers at bindings 0 to 2 and `gbuffer_position` at binding 4; a 16-byte push
constant carries the particle count. The density volume is not theirs: it is
binding 11 of set 0, with its origin, cell size, dimensions and
`volume_shadows` in `FrameUniforms`, because the world passes read it too.

## Smoke shadows

When at least one volumetric effect has `draw.cast_shadows` set and a positive
density, `volume_shadows` is set and the density volume darkens the world. The
visibility pass multiplies every shadow ray's result by
`particle_transmittance` along the same direction, so smoke between a surface
and the sun shades the surface, and adds `1 - T` of a short march along each
ambient-occlusion ray to its occlusion, so the ground under a thick cloud goes
dark even in shade. The denoiser treats that like any other visibility, which is
what keeps a moving cloud's shadow smooth. The fog march reads the same volume
through `particle_transmittance_coarse`, twelve nearest-cell steps two cells
apart, so a shaft of light is cut off by smoke in front of it.

## Fog passes

Volumetric height fog is described by `Environment::fog`. Its extinction at a
point is `density * exp(-max(y - height, 0) * falloff)`, it scatters with a
Henyey-Greenstein phase of `anisotropy`, and it is marched only up to
`distance` metres or the surface, whichever is nearer. The three passes run
after the denoiser and before the particles, and cost nothing when fog is
disabled beyond a clear.

The fog shadow pass bakes the visibility of the first shadowed, scene-lighting
directional light into a 3D `R32_SFLOAT` image over the world volume, at
`fog_shadow_cell_meters` (0.5 m) per cell and at most 256 cells per axis: one
`world_trace_any` ray and one coarse smoke transmittance per cell, refreshed in
slabs of whole 4-cell layers so that about `fog_shadow_cells_per_frame` cells
(2^20) are traced per frame, at most `fog_shadow_max_phases` (8) frames per full
refresh: a breaking wall opens a shaft within a few frames, and a freshly created
volume is filled in one frame. `FogVolumeVulkan`
recreates the image when the world volume's size changes, and the fog march's
set 1 is rebuilt with it.

`fog_march.comp.hlsl` runs at quarter resolution (`fog_scale`), one ray per fog
pixel through the full-resolution pixel at the centre of its 4x4 block, in six jittered steps. At each step it picks one light among those whose
range the view ray passes through, with probability proportional to the
luminance of its unshadowed, phase-weighted contribution, and divides by that
probability, so the sun, a lamp and a fire each get samples where they matter.
The sun's visibility comes from the baked volume when its eight surrounding
cells agree to within 0.1, which is everywhere except the edge of a shadow; on
an edge, and for every other light, the step traces its own shadow ray. One random number picks the light for every step of a ray,
so the light rarely changes along it and the shadow ray is reused for up to
`fog_trace_period` (6) steps; which step traces is offset per 8x8 block and per
frame, so a wave traces together or not at all. The ambient term
is `frame.ambient * ambient / pi`. The pass writes in-scattered radiance and
transmittance.

`fog_resolve.comp.hlsl` clamps the history, reprojected through the previous
view-projection at the midpoint of the fog ray, to the minimum and maximum of
the 3x3 neighbourhood of this frame's result, and blends 12% of the new result
into it. The composite upsamples the resolved image bilinearly and applies it
as `color * fog.a + fog.rgb` before the particles, so particles in front of fog
are not fogged twice and fog stays HDR like the rest of the image.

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
| `irradiance` | `R16G16B16A16_SFLOAT` | Unshadowed direct diffuse irradiance, noise-free |
| `specular` | `R16G16B16A16_SFLOAT` | Unshadowed direct specular, demodulated by the specular tint, noise-free |
| `visibility_noisy` | `R16G16B16A16_SFLOAT`, quarter resolution | This frame's diffuse visibility, specular visibility and ambient occlusion |
| `history_visibility[2]` | `R16G16B16A16_SFLOAT`, quarter resolution | Accumulated visibility, fast diffuse visibility in `a`, ping-pong by frame parity |
| `history_meta[2]` | `R32G32B32A32_UINT`, half resolution | View distance bits, sample count as float bits, surface id, fast specular visibility and occlusion as two halves |
| `filter_a`, `filter_b` | `R16G16B16A16_SFLOAT`, quarter resolution | À-trous ping-pong for visibility, `1 / sample count` in `a` |
| `particles` | `R16G16B16A16_SFLOAT` | Premultiplied particle radiance, transmittance of the particles in `a` |
| `reflection` | `R16G16B16A16_SFLOAT`, quarter resolution | Radiance seen along the mirror ray of each glossy pixel, 1 in `a` where traced |
| `weather_layer` | `R16G16B16A16_SFLOAT` | Premultiplied radiance of the particles in the `sharp` layer, transmittance in `a`; read by the tone map only while such particles are drawn |
| `fog_noisy` | `R16G16B16A16_SFLOAT`, quarter resolution | This frame's fog in-scattering, transmittance in `a` |
| `fog_history[2]` | `R16G16B16A16_SFLOAT`, quarter resolution | Accumulated fog, ping-pong by frame parity |
| `fog_resolved` | `R16G16B16A16_SFLOAT`, quarter resolution | The fog the composite upsamples |
| `cloud_light`, `cloud_sky_visibility` | `R16G16B16A16_SFLOAT`, quarter resolution | This frame's cloud march |
| `cloud_history_light[2]`, `cloud_history_visibility[2]` | `R16G16B16A16_SFLOAT`, quarter resolution | Accumulated clouds, ping-pong by frame parity |
| `cloud_resolved_light`, `cloud_resolved_visibility` | `R16G16B16A16_SFLOAT`, quarter resolution | The clouds the composite upsamples |
| `color_current` | `R16G16B16A16_SFLOAT` | Current frame's pre-exposure HDR colour, glass reactivity in `a` |
| `color_history[2]` | `R16G16B16A16_SFLOAT` | Accumulated HDR colour and sample count in `a`, ping-pong by frame parity |
| `color_meta[2]` | `R32G32_UINT` | View distance bits and surface id; zero depth bits mark invalid history |
| Sun visibility | `R32_SFLOAT`, 3D, owned by `FogVolumeVulkan` | Baked sun visibility for the fog march |
| Cover map | `R32_SFLOAT`, 256x256, owned by `CoverMapVulkan` | Height of the highest solid voxel over each column near the camera |

Non-attachment images stay in the general layout and are read by subscript on
an `RWTexture2D`, so the renderer uses no samplers. The G-buffer flips between
colour-attachment and general layout around the primary pass.

## Descriptor layout

Set 0 is shared by every pass and owned by `FrameResourcesVulkan`:

| Binding | Type | Contents |
| --- | --- | --- |
| 0 | Uniform buffer | `FrameUniforms`, 928 bytes, std140 |
| 1 | Storage buffer | `GpuLight[]`, 64 bytes each, up to 64 lights |
| 2 | Storage buffer | `GridRecord[]`, 80 bytes each, one per grid: origin, dims, buffer offsets, the three basis columns and each column's inverse square length |
| 3 | Storage buffer | Per grid, packed voxel material bytes four per 32-bit word, then the grid's brick and block occupancy bits |
| 4 | Storage buffer | Palettes, 256 entries per grid, two `vec4` each: `(rgb, emissive)` then `(roughness, metallic, transmission, _)` |
| 7 | Storage buffer | `GridRecord[]` as each grid stood in the previous frame, in this frame's order |
| 10 | Storage buffer | Grid indices the world volume gathers from, one list per dirty region |
| 11 | Storage buffer | The particle density volume, one float per cell |
| 12 | Storage buffer | Indices of the grids that contain transmissive voxels and intersect the view, rebuilt every frame |
| 15 | Storage buffer | The exposure meter: log-average luminance and a written flag |
| 16 | Storage image | The cloud shadow map, `R16_SFLOAT`, 256x256 over 4096 m around the camera, owned by `CloudsVulkan`. Declared read-only in every shader but the one that writes it |
| 17 | Storage image | The cover map, `R32_SFLOAT`, 256x256 over the weather's cover extent around the camera, owned by `CoverMapVulkan`. Declared read-only in every shader but the one that writes it, so the vertex and fragment stages may read it without `vertexPipelineStoresAndAtomics` |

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
Every frame the previous frame's records are written to binding 7, matched to
this frame's grids by handle, and a grid that did not exist last frame gets its
current record, so it reads as not having moved.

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
normal with `grid_to_world_normal`, the inverse transpose, which keeps a
non-uniform scale from tilting a face's shading. On a miss it writes zeroes and
depth zero, so the G-buffer is fully defined.

Transmission comes from the palette's second vector. Primary rays skip
transmissive voxels, including glass, so the nearest opaque surface behind them
reaches the G-buffer. Shadow and ambient-occlusion rays skip them as well.

## Lighting pass

Per pixel and per light the lighting pass culls on range, cone angle and
`N·L`, then adds the light's unshadowed contribution to `irradiance` and
`specular` analytically, towards the light's centre, so neither image carries
any noise. The GGX lobe is widened by the light's angular radius,
`alpha' = saturate(alpha + angular_radius / 2)`, which stands in for the
highlight an area light spreads and keeps a smooth surface from showing a
point-sized spike. It traces nothing.

## Visibility pass

The visibility pass runs at half resolution, `ceil(width / 2)` by
`ceil(height / 2)`. Each of its pixels stands for the full-resolution pixel at
twice its coordinate, whose G-buffer entry it reads, so every half-resolution
sample is one real surface point rather than an average of four, and the
denoiser can keep comparing surface ids and planes. Tracing a quarter of the
rays is most of the frame's saving. Both passes find their lights through
`light_sample.hlsli`, so the unshadowed lighting and the visibility weights
agree on range, cone and attenuation.

Ray origins are offset half a voxel along the face normal to avoid
self-intersection. Per light the pass traces at most one shadow ray:

- A directional light jitters its direction inside a disc of radius
  `tan(angular_size / 2)`, which is what makes the penumbra widen with angular
  size.
- A point or spot light picks a point on a disc of radius `size` facing the
  shaded point and traces a segment to it.
- `trace_any` exits on the first solid voxel.

The ray's result goes into two ratio estimates: diffuse visibility, each
light weighted by its luminance, attenuation and `N·L`, and specular
visibility, weighted by the same times its GGX lobe. Both are the weighted
fraction of light that got through, in `[0, 1]` whatever the light units, and
a pixel no light reaches reads as fully visible. Denoising a bounded
visibility rather than HDR radiance is what lets the filters use fixed,
scale-free thresholds, and keeps a noisy light from disturbing the history of
every other light on the same pixel. Where several lights overlap, the ratio
is an approximation: it spreads the shadow of one light over all of them in
proportion to their weight.

Ambient occlusion traces two cosine-weighted hemisphere rays, limited to
`ambient_occlusion_distance` metres, and writes the unoccluded fraction as the
third visibility channel.

Random numbers come from a rank-1 R2 lattice over the pixel coordinate,
advanced per frame along the R2 sequence, so every pixel walks a
low-discrepancy sequence of its own over time while each frame stays blue
across the screen. Each light and each occlusion ray offsets both the lattice
and the frame by a salt. There is no noise texture to load.

## World volume

Shadow and occlusion rays are traced through a world volume rather than grid
by grid: one 32-bit grid id per voxel-sized cell and four occupancy levels,
each a 2x2x2 reduction of the one below, which let a ray skip 2, 4, 8 or 16
empty cells at a time.

Grids whose bounds extend outside the volume are kept in a per-frame fallback
index. The world volume is at most 1024 cells along an axis, so a scene larger
than 102.4 m puts most of its grids here. `build_fallback_index` buckets the
grids' world bounds, grown by 0.2 m, into a uniform grid of cells 3.2 m wide
(wider only to stay under 128 cells an axis) and writes it into the fallback
buffer (binding 13): eight header words holding the cell counts, the cell width
and the origin, then an offset and count per cell, then the grid indices.
After tracing the volume, `fallback_trace` walks the cells a ray crosses with a
3D DDA and tests only the grids listed in each, remembering the last four it
tested, so a ray costs the grids near it and not every grid in the scene. The
result is the same as testing every grid. This preserves shadows across the
whole scene while keeping the dense volume small. Primary rendering already draws each grid's bounding box, so
boxes outside the view produce no fragments; shadow casters remain available
even when they are behind the camera.

Inside a grid, `trace_grid` skips empty space with two occupancy levels stored
in the voxel buffer straight after the grid's material words: one bit per 4x4x4
brick and one per 16x16x16 block, set when any voxel in it is non-empty, sized by
`grid_occupancy_words`. On entering a new brick the ray reads its bit; an empty
brick, or the empty block that holds it, is left at the far face in one step
instead of one voxel at a time. `FrameResourcesVulkan` builds the bits when a
grid's `version()` changes and keeps them per handle otherwise.

`WorldVolumeTracker` compares each frame's grids with the last frame's by
handle, `version()` and `transform_version()`, and rebuilds only what changed.
A grid that moved or was edited marks the cell box it covered last frame and
the one it covers now, each grown by a cell; overlapping boxes are merged. For
each box the gather shader, `world_gather.comp.hlsl`, clears every cell and
writes the highest id among the grids whose own box overlaps it and which hold
a solid voxel at the cell's centre, and the downsample then rebuilds only the
matching boxes of each occupancy level. A frame in which nothing moved touches
the volume not at all.

The whole volume is rebuilt instead, by clearing it and splatting every grid's
voxels with `world_build.comp.hlsl`, on the first frame, when the volume is
created or resized, when its origin, size or enablement changes, when the list
of grid handles differs in any way, since ids are grid indices and shift with
it, and when the dirty boxes exceed 16 or an eighth of the volume.

## Temporal pass

The temporal, à-trous and visibility passes share one half-resolution grid,
and each reads the G-buffer at the full-resolution pixel its sample stands
for. The world position is first carried back to where its grid stood in the
previous frame, through the grid's current and previous records, so a surface
on a moving grid finds its own history rather than whatever the camera saw
there before. That position is then reprojected through the previous frame's
view-projection. A history tap is rejected when the reprojected `w` is
non-positive, when the tap falls off screen, when the surface id differs, or
when the stored view distance differs by more than
`0.02 * expected + half a voxel`. Surviving taps are combined with 2x2
bilinear weights, each raised by a small floor so that a thin face whose only
matching tap lands at a bilinear weight near zero keeps its history.

Moving shadows have no motion vectors, so a shadow that moved is caught by
clamping the long history against a second, fast one. The fast history blends
the 3x3 same-surface mean of this frame's samples in at `1/2`, so it follows a
moving shadow within a frame or two while averaging far less noise than a
single sample. The long history is clamped to the fast one plus or minus
`2.5` times the fast history's expected noise, `sqrt(m (1 - m) / (3 taps))`
for a mean `m` of bounded visibility, plus `0.02`. That box is tight where the
surface is fully lit or fully shadowed, which is where a moving shadow's edge
would otherwise trail, and wide only in a penumbra, where the noise is. When the
3x3 samples all agree and the clamped history disagrees with them by more than
`0.75`, both histories take the samples outright, so a hard shadow sweeping
over a lit surface is replaced at once. The history is never reset by the
clamp: the sample count is scaled by `exp(-2 d^2)`, where `d` is how far
outside the box the history lay in deviations, so a small disagreement
shortens the history a little and a large one almost entirely.

The count then rises by one to at most `history_limit`, 32, and the blend is
`1 / count`. There is no global reset when lights change: their colour and
intensity live in the unshadowed images, not the history, and a light that
moves is handled by the clamp where its shadows are. Resizing recreates the
history images and clears the metadata to zero, so every pixel starts fresh.

## À-trous pass

Each iteration is a 3x3 kernel with B-spline weights `1/2` and `1/4`, spaced
by the step size. A tap contributes only when its surface id matches, and is
weighted by world-space distance to the centre and, per channel, by
`exp(-|v_tap - v_centre| / sigma)`. `sigma` runs from `0.15` for a converged
pixel to `1.5` for one with a single sample, from the `1 / count` the temporal
pass stores, so a pixel that has just lost its history is blurred harder and a
converged one keeps its contact shadows sharp. Because visibility is bounded,
the same thresholds hold in any scene.

## Presentation

The offscreen passes, the G-buffer and the history targets are all sized by the
render extent, which is the window's size unless `set_render_resolution` asks
for another (see [Desktop](api/desktop.md)). The composite pass is the only one
that writes the swapchain: it draws a fullscreen triangle into the largest
rectangle of the window that has the render extent's aspect ratio, centred, and
samples the tonemapped result with a bilinear filter of four taps, or one tap
when the rectangle is the window and the sizes match. The swapchain is cleared
black first, so the rest of the window is bars. The user interface and Dear
ImGui draw afterwards at the window's own resolution. When the render extent
differs from the window's, the offscreen passes use their own depth image and the
swapchain pass a cleared one of its own; a screenshot captures what was
presented, bars included.

## Composite

Visibility is upsampled per pixel from the 3x3 half-resolution samples around
it. A sample counts only when its surface id matches the pixel's, and is
weighted by its distance in the half-resolution grid and by how far its
surface point lies off the pixel's plane, so a shadow never bleeds across a
face edge or between two parallel faces at different depths. A pixel with no
matching sample, such as a face one pixel wide that no sample landed on, takes
the nearest sample.

Misses take the sky or the flat background colour depending on
`BackgroundMode`. Hits compute
`diffuse * (irradiance * V_d / pi + ambient) + tint * (specular * V_s + ambient) + albedo * emissive`,
where `V_d` and `V_s` are the filtered diffuse and specular visibility,
`ambient` is `frame.ambient * occlusion`, `tint` is roughness-aware Schlick
Fresnel from `mix(0.04, albedo, metallic)` and the view-normal angle, and
`diffuse` is `albedo * (1 - metallic) * (1 - tint)`. Direct diffuse irradiance
is divided by `pi`; the authored ambient setting is used as given.
The ambient term is reflected by the specular tint as well as the diffuse
colour, which is what stops metals from reading as black without an
environment probe.
When any grid contains transmissive voxels, the composite traces those grids
for the nearest glass surface in front of the opaque G-buffer hit. It blends
the background with a light colour tint and adds sky and direct-light
reflections weighted by Schlick Fresnel. This handles one visible glass layer
per pixel; it does not refract the view or model thickness-dependent absorption.
Fog is laid over the result first, as `color * fog.a + fog.rgb`, then
particles, as
`color * particles.a + particles.rgb`, so they are HDR and share the world's
exposure and tone curve.
Particles of the `sharp` layer are applied in the tone map, after TAA, so they are read from
`weather_layer` and multiplied by the same exposure. The temporally resolved result is multiplied by exposure and tonemapped with the ACES fit, which
scales its input by 0.6 as the Narkowicz fit expects, applied to the brightest channel so
the pixel keeps its hue, rolling towards the per-channel fit over the five stops above
the display range so the brightest highlights still burn to white, or left linear, then
written to the sRGB swapchain, which applies the transfer function.

The gradient sky blends horizon to top above the horizon and horizon to ground
below it, scaled by sky energy. The physical sky marches the view ray in 16
quadratically spaced steps through an atmosphere 100 km deep over a 6360 km
planet, in kilometres so the planet's radius keeps float precision, with
Rayleigh scattering, Cornette-Shanks Mie scattering scaled by haze and an ozone
absorption layer. Each step marches six steps towards every sky light for its
transmittance, and a ray that meets the planet ends on the ground, lit through
the air with the ground colour as albedo. The single-scattering result is
scaled by a fixed gain of 6 that stands in for multiple scattering in the
engine's artistic light units. Both skies then add a disc for every sky light
and the star field, a hashed jittered point per cell of a 160-cell lattice on
the sphere, turned by `star_rotation` about `star_axis`, both dimmed by the view ray's
transmittance.

`FrameUniforms` carries up to four sky lights, their direction, angular radius
and unattenuated radiance, separately from the light buffer. On the host,
`build_render_frame` multiplies each sky light's scene radiance by the same
atmosphere's transmittance from the camera's height towards it, faded over its
disc as it crosses the horizon, and drops its scene lighting when that reaches
zero, and `make_frame_uniforms` averages the physical sky over 32 directions
for the sky ambient. The CPU and shader models share their constants and are
kept in step by `engine/tests/test_atmosphere.cpp`.

In `Auto` exposure mode, `exposure_meter.comp.hlsl` averages the log luminance
of a 64x64 grid of samples of the resolved HDR colour in one workgroup and
writes it to a host-visible buffer. The renderer reads it at the start of the
next frame, adapts its exposure towards `0.18 / exp(average)` within the
scene's limits over `RenderFrame::delta_seconds`, and multiplies the authored
exposure by the result. The bloom threshold is divided by the same factor.

## Clouds

The atmosphere and cloud constants below are the defaults of `Atmosphere`
and `Clouds`; every one of them reaches the shaders through `FrameUniforms`,
so a scene can change them.

`CloudsVulkan` generates three tileable noise textures once, on the first
frame, in `cloud_noise.comp.hlsl`: a 128³ `RGBA8` shape noise whose red channel
is Perlin-Worley and whose other channels are Worley fBm at rising
frequencies, a 32³ detail noise of three Worley fBms, and a 512² weather map
of coverage and cloud type. When the environment carries a weather map, it is
copied into the weather texture instead, through a host-visible staging buffer,
the texture being recreated at the map's size; setting it back to `nullptr`
regenerates the procedural map. They are sampled through one linear, repeating
sampler; every other pass in the renderer uses storage images. Lattice cells
are wrapped with unsigned arithmetic, because a signed remainder of a negative
cell gives a different hash on the GPU and breaks the tiling.

The density follows Schneider's Nubis model. The weather map, scrolled with
the wind over 40 km, is mostly Worley cells, so the coverage it gives comes in
islands: a cell becomes cloud where its value rises over a threshold set by
the scene's coverage raised to the power 0.65, ramping to full over the next
0.7. Above a coverage of 0.75 the threshold is lowered further, by up to 0.8 at
1, so that coverage 1 is a full sheet that no cell escapes: without it a weather
map's low cells would leave holes in an overcast sky. That coverage times a height profile, which ramps up at the base and
tapers towards a top that rises with the cloud type, is the dimensional
profile. The shape noise, over 6 km, remapped by its own fBm and eroded by the
detail noise, over 1.5 km and drifting 1.6 times faster (wispy at the base,
billowy at the top), is the noise composite. The density is
`saturate((composite - (1 - profile)) * 1.2)`, so the profile decides where a
cloud can be and the noise carves its billows everywhere inside it, not only at
its rim.

`cloud_march.comp.hlsl` traces one ray per half-resolution pixel through
the spherical shell between `bottom` and `bottom + thickness` over the 6360 km
planet, out to 60 km, where the density has faded to zero. It takes 96 steps
at the horizon down to 48 overhead, jittered per pixel and frame, and stops
once transmittance is below 1%. Each sample with density marches six steps
towards every sky light for its optical depth, and sums three of Wrenninge's
multiple-scattering octaves, each halving the scattering, the optical depth
and the eccentricity of a two-lobe Henyey-Greenstein phase function (0.7
forward, -0.25 back, weighted 0.3), with the sun term doubled and the ambient
scaled by 0.7 to stand in for the multiple scattering the octaves miss. The sky
lights' radiance is attenuated once per ray by the atmosphere from the layer
entry to the light, which is what reddens the clouds at sunset and lights their
undersides after the sun has set. Ambient is the frame's ambient graded from
the base of the layer to the top. The integration is Hillaire's
energy-conserving form.

The march writes two images. The first holds the cloud's radiance, attenuated by
the air between the camera and the transmittance-weighted cloud depth, and the
cloud's transmittance. The second holds the sky's visibility through the cloud:
its transmittance plus the fraction of the physical sky's in-scattering that
lies in front of the cloud, so that distant clouds sink into the haze. The
composite shades a sky pixel as
`scattered * visibility + light.rgb + space * light.a`, where `space` is the
light discs and stars, so the clouds cover them.

The sky visibility image carries the transmittance-weighted cloud distance in
its alpha. `cloud_resolve.comp.hlsl` takes the farthest distance in the 3x3
neighbourhood, moves that point back by the wind drift of this frame
(`FrameUniforms::cloud_motion`) and reprojects the direction to it through the
previous view-projection, so history follows clouds that move fast, as a
time-lapse does; a clear pixel reprojects by view direction alone, which is
exact at infinity. It clamps the history to the 3x3 range of the current
samples and keeps 90% of it. History is dropped when the clouds were
off last frame or the resolution changed. The composite upsamples the resolved
images bilinearly; they depend only on the view direction, so geometry edges
never bleed.

`cloud_shadow.comp.hlsl` marches 24 steps from each texel of a 256x256 ground
map spanning `Clouds::shadow_extent` (4096 m by default) around the camera and
snapped to its texels, towards the brightest scene-lighting sky light that
allows cloud shadows. `sample_light` multiplies that light's attenuation
by the map, looked up where the ray to the light from the shaded point meets
the ground, so lighting, shadow rays, fog and particles all see the same cloud
shadows.

## Weather

`Scene::weather()` carries the state the game sets ([Weather](api/scene/weather.md));
`build_render_frame` copies it into `RenderFrame::weather` and
`make_frame_uniforms` writes it after the cloud block of `FrameUniforms`.
Nothing below runs, and no image is read, while the state is at rest.

**Cover map.** `cover_map.comp.hlsl` shoots one ray straight down, from 96 m above
the camera's height snapped to 16 m and over 192 m, for each texel of a 256x256
map snapped to its texel size, and stores the height of the first solid voxel it
meets, or -10000 where there is none. `world_trace_first` is the world volume
traversal of `world_trace_any` that returns the hit distance instead of a
flag, and takes the nearest hit of the grids that lie outside the volume. It
runs before the primary pass, so a roof placed or destroyed this frame is in it.
A point is covered when it lies below the height stored for its column;
`cover_exposure` probes 12 cm out along the surface normal, so the face of a
wall is judged by the column beside it, and allows 6 cm of slack, so a roof's own
top face is open. Columns outside the map are open. `cover.hlsli` holds the
lookups: `cover_height`, `cover_exposure` and `cover_blocks_path`, which marches
back up along a falling particle's velocity one texel at a time so a steep wind
slant cannot step over a wall. The march stops at `FrameUniforms::cover_ceiling`,
the top of the highest grid, so a particle in open air costs a few reads, not 96.

**Surfaces.** `primary.frag.hlsl` applies `apply_surface_weather` to the albedo
and the roughness and metallic pair it writes. Nothing downstream needs to know:
the lighting pass reads the changed roughness, and the composite the changed
albedo. Porosity is not stored; it is `(1 - metallic) * saturate(roughness *
1.25)`, so plaster, concrete and brick darken to half their albedo when soaked,
plastic a little and metal not at all. Every wet surface drops towards a
roughness of 0.1. Puddles are the two-octave value noise of the world's XZ
position over 2 m and 0.6 m cells, thresholded by the puddle fraction, on
exposed faces whose normal is within 45 degrees of up, and take the roughness to
0.02. Snow picks whole voxels by a hash of the voxel's grid coordinates, so it
stays put on a moving grid, and paints them the snow colour with roughness 0.85.

**Field particles.** A [particle effect](particles.md#field-effects) in field mode
is drawn from a stateless closed form. One record per emitter, `GpuParticleField`
(672 bytes, pinned by `static_assert`), is uploaded per frame into set 1, binding
3, and holds the box, the velocity, the integrated travel, wind drift and sway
phases the CPU keeps per emitter, and the effect's look. Nothing scales with the
particle count on the CPU: no simulation, sort, copy or upload. `particle_field.vert.hlsl`
derives every particle from its index, four vertices to the quad through a
static index buffer, `particle_field.hlsli` hashes and `vfx/particle_field.cpp`
mirrors the maths for tests and tools.

A particle's place is a hash of its index in the box, plus its own speed times
the travel, plus the wind drift and a sway, wrapped into the periodic image
nearest the box centre, so a box parented to the camera follows it without any
particle being reassigned. The per-particle speed is quantised to 1/1024 and the
travel wraps at a whole number of 1024 boxes, so the wrap of the accumulated
travel moves no particle. The particle fades at the box edge, close to the
camera and with a twinkle, is culled when it lies below the cover of its column
(`cover: stop`), and is expanded in screen space to at least `minimum_pixels`
wide with its opacity scaled by the width it would really have. A streak, with
the `velocity` billboard, is the segment from the particle back along its
velocity by `velocity_stretch` seconds. `analytic` shading lights it with a share
of the ambient light plus, for every light in the light buffer that lights the
scene, a Henyey-Greenstein lobe towards the camera scaled by its attenuation, so
streaks flash against the sun, show in a lamp's cone and vanish in the dark.

**Impacts.** A field effect with `cover: stop` and a sub emitter at collision
draws `impact_ratio` of its particles' count in short-lived quads at the height of
the cover map. `particle_impact.vert.hlsl` needs no feedback from the particles:
each candidate is an independent periodic event, its period drawn near four
times the sub effect's lifetime and quantised so that it repeats exactly when the
emitter's clock wraps at 4096 s; each cycle it picks a new column of the box, reads
the cover height there and, if there is one within the box, draws the sub effect's
sprite lying on it, sized, coloured and faded by the sub effect's scale curve,
colour ramp and alpha curve baked at eight samples. The highest solid voxel of a
column is where rain lands, so impacts appear on ground and roofs and never
indoors.

Fields and impacts draw after the simulated particles of the same layer. The
`scene` layer draws into `particles`, before temporal antialiasing; the `sharp`
layer into `weather_layer` after it, so fast streaks do not smear or ghost. A
simulated particle of the `sharp` layer is drawn there too, in the same
back-to-front order.

**Reflections.** `reflection.comp.hlsl` runs at half resolution while surface weather is set. For the representative pixel of each 2x2 block whose roughness is under 0.3 it traces `world_trace_closest`, the world volume traversal that returns the hit itself, along the mirror direction for up to 60 m and writes the radiance. `shade_pixel` upsamples it with the plane and surface weights of the visibility upsample, and adds `reflectance * (reflection - ambient)` weighted by a smoothstep of the roughness, so the ambient term it replaces is not counted twice. `reflectance` is the roughness-aware Fresnel of the shader, raised to at least 0.12 as the surface gets glossy. A hit is shaded as its palette colour times the light on it: the sky lights that reach the scene (the same attenuated lights the lighting pass uses, so a sun under the horizon lights nothing), the cloud shadow, the ambient light and the emissive. A miss takes the sky, blended towards the ambient light as the cloud coverage rises, since the screen-space clouds cannot be sampled from another direction. A hit fades into that with the fog density and distance.

**Lightning** is nothing but ambient light: `make_frame_uniforms` adds
`flash * color` to `FrameUniforms::ambient`, which the lighting, the fog march
and the cloud march all read.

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

Binding 9 of set 0 is the ray statistics buffer the visibility shader adds its
shadow and occlusion ray and step counts to while `FrameUniforms::profile_rays`
is set, which it is only for frames being [profiled](profiling.md). The
renderer reads and clears it after the next fence wait. `trace_steps`, a
static in `trace.hlsli`, counts traversal steps for it and is dead code in
every shader that does not read it.

| File | Role |
| --- | --- |
| `fullscreen.vert.hlsl` | Three-vertex triangle, outputs clip-space xy |
| `grid_box.vert.hlsl` | One box per grid, bounding the primary pass |
| `primary.frag.hlsl` | Camera rays into the G-buffer |
| `lighting.comp.hlsl` | Unshadowed light falloff and GGX specular, full resolution |
| `visibility.comp.hlsl` | Shadow and occlusion rays into diffuse, specular and ambient visibility, half resolution |
| `light_sample.hlsli` | Light culling, attenuation and jittered sample direction shared by both |
| `light_cluster.comp.hlsl` | Per-tile bounds and the light bitmask |
| `temporal.comp.hlsl` | Grid-motion reprojection, moment clamping and accumulation of visibility |
| `atrous.comp.hlsl` | Edge-aware visibility filter, step in a push constant |
| `composite.hlsli` | Sky, albedo, glass, fog and particle shading |
| `composite.comp.hlsl` | Full resolution HDR composite |
| `taa.comp.hlsl` | Colour reprojection and accumulation |
| `composite.frag.hlsl` | The sharp layer, exposure, tone map and a dither of half a display step into the swapchain |
| `weather.hlsli` | Hashes and noise, and the wetness, puddle and snow response applied to a surface |
| `cover.hlsli` | The cover map lookup, the covered test along a falling path and the exposure of a surface |
| `reflection.hlsli`, `reflection.comp.hlsl` | Half-resolution mirror rays and the shading of what they hit |
| `cover_map.comp.hlsl` | One downward ray per texel into the cover map |
| `particle_field.hlsli`, `particle_field.vert.hlsl`, `particle_field.frag.hlsl` | Stateless field particles as quads: place, fade, cover, streak and flake sprites |
| `particle_impact.vert.hlsl` | Impacts of a field effect on the cover map, drawn with `particle_field.frag.hlsl` |
| `particle_analytic.hlsli` | Ambient share and forward-scatter lobe of every light, for `analytic` shading |
| `particle_light.comp.hlsl` | Per-particle SH lighting, world shadows and volumetric self-shadowing |
| `particle.vert.hlsl` | One billboard quad per sorted particle |
| `particle.frag.hlsl` | Procedural sprites, the cube sprite's ray test, soft fade and shading |
| `particle.hlsli` | Particle records, style constants and the harmonic evaluation |
| `particle_volume.hlsli` | Density volume lookups and smoke transmittance, fine and coarse |
| `fog.hlsli` | Fog extinction, phase function and view ray |
| `fog_shadow.hlsli` | Fog shadow push constants, the baked light's choice and shadow visibility |
| `fog_shadow.comp.hlsl` | Sun visibility baked per cell |
| `fog_march.comp.hlsl` | Quarter-resolution fog in-scattering |
| `fog_resolve.comp.hlsl` | Temporal accumulation of the fog |
| `world_build.comp.hlsl` | Grid voxels into the world id volume |
| `world_downsample.comp.hlsl` | One occupancy level, or a box of it, from the one below |
| `world_gather.comp.hlsl` | A box of world ids from the grids overlapping it |
| `world_pass.hlsli` | Push constants the world volume passes share |
| `frame.hlsli` | Set 0 declarations, camera ray, face id helpers |
| `trace.hlsli` | `trace_grid` over one grid, skipping empty bricks and blocks |
| `world_trace.hlsli` | `world_trace_any` over the world volume and the fallback index |
| `noise.hlsli` | R2 lattice sampler, disc and hemisphere sampling |
| `lighting.hlsli` | Windowed inverse square, spot cone, luminance, GGX and lobe widening |
| `sky.hlsli` | Gradient and physical sky, light discs and stars |
| `atmosphere.hlsli` | Atmospheric density, transmittance and single scattering |
| `exposure_meter.comp.hlsl` | Log-average luminance for auto exposure |
| `clouds.hlsli` | Cloud density, height profiles, weather and phase functions |
| `cloud_noise.comp.hlsl` | Tileable shape, detail and weather noise, generated once |
| `cloud_march.comp.hlsl` | Half-resolution cloud march and lighting |
| `cloud_resolve.comp.hlsl` | Temporal accumulation of the clouds |
| `cloud_shadow.comp.hlsl` | Cloud shadow map from the brightest sky light |
| `tonemap.hlsli` | ACES fit, and its hue-preserving use on the brightest channel |

See [Conventions](conventions.md) for the coordinate, depth and light-unit
conventions these passes assume, and [Architecture](architecture.md) for the
recorder boundary the renderer plugs into.
