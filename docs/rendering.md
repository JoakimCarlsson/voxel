# Rendering

The renderer raymarches voxels rather than meshing them. Every frame traces
primary rays into a G-buffer, evaluates lighting analytically and without noise
at full resolution, then traces one jittered shadow ray per light and two
ambient rays at every other pixel on each axis. The ambient rays gather the
sky's light from the [sky light volume](#sky-light-volume), which holds how
much of it reaches every point around the camera, so a cave is dark. Only the
visibility those rays measure is noisy, so only that is denoised, at the same
half resolution, before the composite upsamples it and multiplies it back in.

The renderer is the Rust crate `crates/voxel_render`, built on wgpu with
shaders in WGSL. Everything here is internal. Games see only the
[Scene](api/scene/scene.md) and [Environment](api/scene/environment.md).

## Frame structure

`Stage::render_frame` flattens the scene: the frame assembly in
`voxel_scene::frame` decides what the `RenderFrame` holds. `WorldRenderer::record_frame`
uploads the frame and records every world pass, ending with the tone map into
the output rectangle. It submits the passes that read nothing the frame before
measures, from the world volume to the water, at once, and
`WorldRenderer::submit_frame` submits the rest once the frame before is off the
GPU (see [Presentation](#presentation)); `draw_overlays` then draws the
interface over the same image in one render pass, before the frame is captured,
when asked, and presented. The table lists the passes by what they produce;
the fog, the clouds, the particles and the water are recorded ahead of the
diffuse light, in the first of the two submissions.

`voxel_render::Renderer` owns the `Gpu`, the swapchain of a window or an
offscreen image, the `WorldRenderer` and the `UiPass`, and `Renderer::draw`
takes one `FrameDraw`: the `RenderFrame` (or none, to draw only a backdrop and
the interface), what lies under the world (`Backdrop`), the `PresentRect` of the
target the world goes into, debug lines, and the window's drawable size. The game
and the editor draw through this one code path. The editor renders its Scene view
at the size of the viewport's rectangle straight into the window's image with
`placed`, then draws the interface over the whole target, so its panels and
popups cover the world where they overlap it and the dock's central node is left
open. `Renderer::headless` makes an offscreen target with no window, and
`request_capture` and `take_capture` read a drawn frame back as tightly packed
RGBA8, which is what `voxel_editor --capture` writes to a PNG.

`Stage::render_frame` only collects grids, lights and a current camera whose
owning entity is active in the hierarchy, so an inactive branch of the scene
never reaches the GPU: it costs no grid slot, no light slot and no trace time,
and it casts and receives nothing. Nothing about it is discarded, so
reactivating the branch puts it back in the next frame unchanged. See
[Entity](api/scene/entity.md).

The primary pass draws only grids whose transformed bounds intersect the camera
frustum, chosen on the host by `culling::visible_grids`. Its visible-grid index
buffer preserves the full grid table indices stored in the G-buffer. Grids away
from the camera are drawn first, nearest first, as the front faces of their
boxes with the `fs_front` entry point of `primary_front.wgsl`, which declares
`@early_depth_test(less_equal)` so the depth test can reject a box that lies
behind what is already drawn before its fragment shader traces anything. Grids
within two near-plane distances and a quarter metre of the camera, whose front
faces would be clipped, follow as back faces with `fs_main` of `primary.wgsl`.
The front-face pipeline exists only when the device offers
`SHADER_EARLY_DEPTH_TEST`; without it, and for an orthographic camera, every
grid is drawn as back faces. The visible-grid buffer holds the first group and
then the second, and each draw's instance range selects its entries, 36
vertices a box generated from the vertex index. Off-screen grids remain in the
world volume and grid table so they can cast shadows into the view; visibility
rays run from visible surfaces rather than from every grid.

| # | Pass | Kind | Reads | Writes |
| --- | --- | --- | --- | --- |
| 1 | Upload | Host | `RenderFrame` | Frame uniforms, lights, grid table, voxels, palettes, cell indexes, smoke densities, visible grids |
| 1b | World volume | Compute: `gather` and `downsample` in 4x4x4 groups over lists of boxes, `splat` in groups of 256 threads, one, eight or sixty-four a grid | Grid table, voxels, palettes | World ids and occupancy, only where a grid changed |
| 1b2 | Sky light | Compute, 16x2x2 groups of one ray per thread, only while the ambient light is the sky's | World volume, cell indexes, group 0 | Sky light volume: the cells that entered a cascade, the cells around what the world volume patched, then a share of the cells of each |
| 1c | Cloud shadow | Compute, 8x8 groups, 256x256, only with clouds enabled; the first frame also generates the cloud noise | Cloud noise, group 0 | Cloud shadow map |
| 1d | Cover map | Compute, 8x8 groups, 256x256, only while wetness, puddles or snow are set or a field particle effect stops at cover | World volume, group 0 | Cover map |
| 2 | Primary | Vertex and fragment, own render pass | Group 0, cover map | G-buffer position, albedo, surface and material, depth |
| 2a | Foliage | Vertex and fragment, in the primary render pass, only while a foliage patch is in view | Per-patch blade buffers, group 0 | G-buffer position, albedo, surface and material, depth |
| 2b | Light clusters | Compute, one 8x8 group per 8x8 tile | G-buffer position, group 0 | One bit per light that reaches the tile |
| 3 | Diffuse light | Compute, 8x8 groups, half resolution | G-buffer, light clusters, world volume, group 0 | Noisy light: the direct light with its shadows in `rgb`, the share of the ambient light that arrives in `a` |
| 4 | Denoise | Compute, 8x8 groups, half resolution | Noisy light, previous light history and metadata, G-buffer, group 0 | Current light history and metadata, denoised light |
| 5b | Fog light | Compute, 8x8 groups, half resolution, only with fog enabled | G-buffer position, light clusters, world volume, group 0 | Noisy fog light and the reach of each ray |
| 5c | Fog denoise | Compute, 8x8 groups, half resolution, only with fog enabled | Noisy fog light, previous fog history, G-buffer, group 0 | Current fog history, denoised fog light |
| 5c2 | Clouds: mask, march and resolve | Compute, 8x8 groups, half resolution, the mask one group per 8x8 cells; only with clouds enabled | G-buffer position, cloud noise, previous cloud history, group 0 | Cloud mask, cloud light and sky visibility, current history, resolved clouds |
| 5d | Particle lighting | Compute, 64 particles per group, skips unlit particles | Sorted particles, density volume, sky light volume, group 0 | One SH lighting record per particle, or the sky share of an analytic one |
| 5e | Particles | Vertex and fragment, own render pass; simulated particles of the `scene` layer, then each field effect's particles and impacts | Particle buffers, field records, cover map, G-buffer position, depth | Particle radiance and transmittance |
| 5e2 | Reflections | Compute, 8x8 groups, half resolution | G-buffer position, surface and material, denoised light, previous reflection history, world volume, group 0 | What each pixel mirrors and how much of it shows, current reflection history |
| 5e3 | Water | Vertex and fragment, own render pass against the G-buffer depth | Per-patch water columns, group 0 | Water surface and water flow images |
| 5f | HDR composite | Compute, 8x8 groups, full resolution | Denoised light, reflections, denoised fog light, particles, water surface and flow, G-buffer, group 0 | Current HDR colour |
| 5g | Glass resolve, disocclusion and temporal antialiasing | Compute, 8x8 groups, full resolution, three dispatches | Current HDR colour, glass tint and front light, previous colour and metadata, G-buffer, particles, group 0 | Resolved colour, disocclusion mask, current colour history and metadata |
| 5h | Exposure meter | Compute, one 8x8 group, only in `Auto` exposure mode, recorded behind the other passes once the reading of the frame before is in | Current HDR colour history, group 0 | Weighted brightness of five patches, mapped by the host and adopted by the next frame |
| 5h2 | Motion blur | Compute, 8x8 groups, full resolution, only with motion blur enabled | Current HDR colour history, G-buffer position and surface, group 0 | Post colour |
| 5h3 | Depth of field | Compute: the focus range as one 8x8 group when auto focus is enabled, then preparation and gather in 8x8 groups at full resolution, only with depth of field enabled | Post colour or current HDR colour history, G-buffer position, auto focus | Auto focus, DOF input, post colour |
| 5i | Bloom | Compute, 8x8 groups, half resolution down to 1/32, then the streak at half resolution | Finished colour and bloom levels | Five downsample levels, four upsample levels and the bloom with its streak |
| 5j | Sharp particles | Vertex and fragment, own render pass, only while a particle effect draws in the `sharp` layer | Particle buffers, field records, cover map, depth, group 0 | Sharp layer radiance and transmittance |
| 6 | Tone map | Fragment, output render pass, inside the present rectangle | Finished colour, bloom with its streak, sharp layer, group 0 | Output colour |
| 7 | Debug lines | Vertex and fragment, the tone map's render pass | Line segments, G-buffer position, group 0 | Output colour |
| 8 | User interface | Vertex and fragment, one overlay render pass | Interface draw data, its textures | Output colour |

Light is traced, not looked up: the diffuse light pass sends one ray toward
every light that reaches a surface and two over the hemisphere for the ambient
light, each either blocked or not, and the denoiser smooths the result in
space over one spiral of taps and in time over four fifths of the last frame. The
direct light travels as a colour with its shadows in it and the ambient light
as the share of it that arrives, in one image, so the composite only
multiplies by the surface colour. The history is short on purpose: a shadow
follows what casts it within a few frames, and the grain that is left the
antialiasing takes out.

The full resolution HDR composite is accumulated before exposure and tone
mapping, while the interface is drawn after tone mapping.
When `Environment::taa_enabled()` is true, the camera projection and ray
origins use the same eight sample Halton jitter sequence, covering subpixel
positions over successive frames. The TAA pass first
fetches the current colour bilinearly where the jitter drew each pixel's
centre, half the jitter in clip units times the extent away, so every frame
offers the same unjittered sample and edges, distant detail most of all, hold
still. `reproject.wgsl` carries what the pixel's jittered sample hit through
its grid's previous transform and the previous camera, then takes the
previous frame's jitter, `prev_jitter`, back out and adds this frame's back
in, so a still pixel maps exactly onto itself; sky pixels reproject by view
direction. History is fetched with a Catmull-Rom filter over sixteen texels,
kept within the range of the four around the position (`sharp_in` in
`taa.wgsl`), with no surface test: a bilinear fetch softens the history a
little every frame the image moves, until thin things such as a drain pipe
fade into the wall behind them. It is clamped to the range of the current cross of five taps
only by a factor that follows the pixel's motion: the accumulated velocity,
the larger of last frame's less 0.1 and this frame's speed in pixels capped at
one, raised where the current and history ranges stop overlapping. A still
image therefore keeps its history unclamped. The disocclusion pass, run just
before, marks a pixel new where it reprojects off screen, where the history
metadata at the nearest previous pixel saw sky against a surface or the
reverse, or where its view distance differs from the reprojected one by more
than 5%, widening to 10% as the surface turns edge-on. TAA treats a pixel as
disoccluded only where it and its four neighbours are all new, so a feature
thinner than a pixel, which the jitter hits only on some frames, keeps its
history. The new sample's share is
`1 - taa_history_weight` while moving slowly and half of that once the pixel
has stood still for the ten frames its velocity takes to decay
(`STILL_NEW_SHARE`), so the bright edge of a sign or a far window, which the
jitter catches differently every frame, does not glitter; it rises to one half at a speed of 30
pixels at 1080p, and nine tenths where disoccluded; particle opacity and
additive particle radiance raise it further, since particles have no motion of
their own. The history stores HDR colour with the accumulated velocity in `a`;
metadata stores the view distance and the surface. Resize clears history.
Disabling TAA removes projection jitter and outputs the current sample.

The finished colour is the post colour when motion blur or depth of field ran
and the current colour history otherwise; the bloom and tone map groups are
built three times, for either parity of the history and for the post colour.
Motion blur reprojects each pixel as TAA does, through its grid's previous
transform and the previous camera, scales the motion by the shutter, caps it
at 4% of the image height, and averages up to eight tent-weighted taps each way
along it. Depth of field is a spiral gather: the preparation pairs each
colour with a signed blur radius in pixels, negative in front of the range of
distances in focus, positive behind it and zero within, from the auto focus
or the manual distance; the gather walks a golden angle
spiral out to the largest radius found among eight rim taps, admitting a tap
only where its own radius reaches the pixel. A tap behind the pixel is limited
to twice the pixel's own radius, so the far field never bleeds over what is in
focus while the near field spreads over what lies behind it. The auto focus
measures two harmonic mean distances in the middle of the view, of a small
disc and of one of 15% of the image height around it (`dof_focus.wgsl`), and
the range in focus runs from the nearer of the two to the farther: what the
camera looks at is sharp, and so is everything between it and what surrounds
it. The two inverse distances are kept in a sixteen-byte storage buffer, and
the distances they stand for are eased toward each new measure by the frame's
`delta_seconds`, twelve times a second, so the focus leaves a thing the camera
brushed past as fast as it came to it. A manual focus
is one distance. Both effects run after TAA and stay outside its history.

Bloom takes the brightest pixel of each block of four of the finished colour
and keeps of it what its strongest channel lies over the threshold, the
scene's `bloom_threshold` divided by the exposure, by no more than half an
exposed unit (`BLOOM_CEILING`), times three: a lamp blooms as much as a white
wall in the sun and no light source floods the image however bright it is. It
then builds five half-resolution levels by 2x2 downsampling, and upsampling
blends each level with a filtered coarser level. `bloom_streak.wgsl` smears
the result sideways over eight taps, the red less far than the green and the
blue further, and mixes that half and half with the bloom it came from. The
tone map bilinearly samples that image and adds it to the resolved HDR colour
times the scene's intensity before exposure. Bloom stays outside TAA history.
Disabling it or setting intensity to zero skips all of it.

`Environment::shadow_softness()` scales how far the diffuse light pass moves
the point of a light it aims at: within the emitter's size for a point or spot
light, within the angular radius for a directional one. Zero, or disabling
soft shadows, sends every shadow ray toward the light's centre and gives hard
shadows.

The method follows the sample jitter and history validation approach described
by [Karis's temporal supersampling talk](https://advances.realtimerendering.com/s2014/)
and the [NVIDIA TAA survey](https://research.nvidia.com/labs/rtr/publication/yang2020survey/).
Its particle handling follows [AMD's reactive mask guidance](https://gpuopen.com/manuals/fidelityfx_sdk/techniques/super-resolution-temporal/).

## Particle passes

`ParticlePass` draws [particles](particles.md) in two steps, after the
denoiser, fog and clouds and before the composite. `ParticleBatch::build`, on
the host, sorts the frame's particles back to front by camera distance, keeps
the nearest `RENDER_LIMIT` (131072), packs them into 64-byte `GpuParticle`
records beside one 64-byte `GpuStyle` record per effect style, and splats every
self-shadowing volumetric particle into a density grid of at most 32 cells per
axis fitted around them.

`particle_light.wgsl` then lights each particle once: the ambient term,
scaled by the sky light volume at the particle and
attenuated by the density above it, plus every light's unshadowed contribution
towards its centre, times one `world_trace_any` shadow ray and, for volumetric
effects, the density volume's transmittance along the same direction, marched a
cell at a time for up to 48 cells. It stores the result as an order-1 spherical
harmonic per channel, so the fragment shader can light any normal from it with
four multiply-adds.

The draw expands each particle into a quad of six vertices in the `vs_main`
entry point of `particle_draw.wgsl`, from the vertex index, with no vertex or
index buffer, and shades it in its `fs_main`.
It renders into `particles`, cleared to `(0, 0, 0, 1)`, with the primary pass's
depth attached for testing (`GreaterEqual`, reversed Z) but not written. The
one pipeline blends colour as `src + dst * (1 - src.a)` and alpha as
`dst * (1 - src.a)`, so the image holds premultiplied radiance and the
transmittance of everything drawn. An additive particle writes an alpha of zero,
which is why alpha and additive particles share one sorted stream. Soft
particles read the G-buffer position's `w` and fade within their soft distance of it.

Group 1 of the draw pipelines holds the particle, style and lighting buffers at
bindings 0 to 2, the field records at binding 3 and the G-buffer position at
binding 4. The lighting pass has its own group 1: particles and styles at
bindings 0 and 1, the lighting records it writes at 2, and a 16-byte uniform
holding the particle count at 3. The density volume is not theirs: it follows
the cell indexes in the auxiliary words of group 0, binding 5, at
`FrameUniforms::density_base`, with its origin, cell size, dimensions and
`volume_shadows` in `FrameUniforms`, because the world passes read it too.

## Smoke shadows

When at least one volumetric effect has `draw.cast_shadows` set and a positive
density, `volume_shadows` is set and the density volume darkens the world. The
diffuse light pass multiplies every shadow ray's result by
`particle_transmittance` along the same direction, so smoke between a surface
and the sun shades the surface, and dims the ambient share by the transmittance
of a march along each ambient ray that ends in open space, so the ground
under a thick cloud goes dark even in shade. The denoiser treats that like any other visibility, which is
what keeps a moving cloud's shadow smooth. The fog inject pass's shadow rays
read the same volume through `particle_transmittance_coarse`, twelve
nearest-cell steps two cells apart, so a shaft of light is cut off by smoke in
front of it.

## Fog passes

Height fog is described by `Environment::fog`. Its extinction at a point is
`density * exp(-max(y - height, 0) * falloff)`, it scatters with a
Henyey-Greenstein phase of `anisotropy`, and it reaches `distance` metres from
the camera or the surface, whichever is nearer; the sky is fogged over the
full `distance`. It is split in two.

The fog itself is closed form. `fog_optical_depth` in `fog.wgsl` integrates the
extinction along a straight path exactly: the part below `height` at full
density, the part above as the density at its lower end times the mean of the
exponential over the height it spans, with the series `1 - x / 2` near level,
splitting the path where it crosses `height`. The composite fades each pixel
toward `fog_radiance()`, the fog colour under `frame.ambient * ambient / pi`,
by that transmittance at full resolution, so silhouettes stay sharp and the
ambient part of the fog has no noise at all.

The light the fog scatters from lights is traced along the view rays at half
resolution, with no volume between. The ray of a half-resolution pixel is that
of the pixel of its checkerboard pair that stops at glass (`fog_pixel` in
`fog.wgsl`), so the fog ends at a window pane. For every light of the pixel's tile,
`fog_light.wgsl` picks one point of the ray where that light is likely to be
bright, traces one shadow ray from it, and weighs the result by how unlikely
the pick was. For a directional light the picks thin out along the ray as the
fog at full density dims what lies behind it, which is how much a point adds
where the fog is even, so every pick counts alike and the haze carries no
sparkle, only the grain of its shadows; the phase function is
Henyey-Greenstein. For a point or spot light the pick follows the inverse
square falloff along the stretch of the ray that lies within the light's
range, so the glow beside a lamp is found and not lost between samples; its
phase is isotropic, and the light moves about by half its size to keep the
glow quiet. The falloff is that of the surfaces, softened beside the light. A
lamp therefore shows as a soft glow that the things around it cut shafts
into, and the sun as shafts between the buildings. A light whose share of the
pixel falls under `FOG_SURE_LIGHT` is traced for the share of the pixels its
brightness is of that and counts as much more where it is, so the many lamps
whose glow barely reaches a ray cost a ray only now and then; under
`FOG_FAINT_LIGHT`, a quarter of that, it is left out, so a traced light never
counts for more than four times itself. Shadow rays are cut by voxel grids and
dimmed by smoke through `particle_transmittance_coarse`. The pass writes the
sum times the fog colour and, beside it, how far the ray reaches.

`fog_denoise.wgsl` gives each pixel the mean of sixteen taps on a spiral six
half-resolution pixels wide whose rays reach about as far as its own, within a
tenth of the reach, and then 0.88 of what the same place held a frame ago
(`FOG_HISTORY_SHARE`), since fog has no edges of its own,
found through the previous view projection among the four pixels there whose
reach is alike. The reach travels with the light, for the next frame and for
the composite, which upsamples the four samples around a pixel by how alike
their reach is to the pixel's own, so the glow in front of a wall does not
spill past its edge. The composite adds the light after fading toward the fog
colour, before the particles. The two passes run after the denoiser and
before the particles, only while fog is enabled. Reflections and field
particles fade through the same closed-form transmittance.

## User interface pass

`UiPass` draws the [control tree](ui.md) after the tone map, in the overlay
render pass. A game's interface sits over the scene; the editor's interface is
drawn through the same pass, from `voxel_gui` draw data, over the whole target.
The editor's viewport is the scene rendered into a rectangle of that target,
and its panels are painted around and over it.

The control tree's draw list (`voxel_ui::drawlist`) produces one vertex buffer,
one 32-bit index buffer and a list of draw commands, each carrying a clip
rectangle and a texture. `UiPass::prepare` takes them as `UiDrawData`,
uploads both buffers, growing them when a frame needs more, and resolves each clip against the target; `UiPass::render`
issues one `draw_indexed` per command with the clip applied as a
scissor. There is one pipeline: alpha blended with premultiplied output, no
depth test or write, the screen transform in a 16-byte uniform at group 1 and
the command's texture with a shared linear, clamped sampler at group 0.

The `fragment` entry point of `ui.wgsl` branches on a per-vertex mode. A textured quad samples the bound
image; a glyph samples the atlas's alpha channel and tints it; a rounded fill or
stroke ignores the texture and evaluates a rounded-box signed distance field
from the rectangle's centre, half extents and radius, antialiased with
`fwidth`. Rounded corners are therefore resolution-independent and cost no
extra geometry, which is why the quad is grown by a pixel and a half before it
is emitted.

Glyphs are rasterised by the `voxel_ui` crate's own TrueType reader, cached per
codepoint and size, and packed into an RGBA atlas that doubles when it fills; a
white block in its corner is what untextured geometry samples. The atlas is
re-uploaded only on the frames that baked something new.

## Render targets

`Targets` owns every offscreen image of the world passes and is recreated when
the render extent changes; `Bindings`, the per-pass bind groups over it, is
rebuilt with it. New textures start zeroed. Every format is one wgpu supports
for its usage on any device, so nothing is queried.

| Image | Format | Contents |
| --- | --- | --- |
| `position` | `Rgba32Float` | World hit position, view distance in `w`, 0 means miss |
| `albedo` | `Rgba16Float` | Linear albedo, emissive in `a` |
| `surface` | `R32Uint` | Surface id, `grid * 16 + glass * 8 + face` |
| `material` | `Rg8Unorm` | Roughness in `r`, metallic in `g` |
| `depth` | `Depth32Float` | Reversed-Z depth of the primary surface |
| `light_noisy` | `Rgba16Float`, half resolution | This frame's traced light: the direct light with its shadows, the share of the ambient light that arrives in `a` |
| `light_history` pair | `Rgba16Float`, half resolution | The denoised light of this frame and the last, ping-pong by frame parity |
| `light_history_meta` pair | `Rgba32Uint`, half resolution | View distance bits, a valid marker and the surface id of the light history |
| `light` | `Rgba16Float`, half resolution | The denoised light the composite and the reflections read |
| `particles` | `Rgba16Float` | Premultiplied particle radiance, transmittance of the particles in `a` |
| `reflection` | `Rgba16Float`, half resolution | Radiance seen along the mirror ray of each pixel, how much of it shows in `a` |
| `reflection_history` pair | `Rgba16Float`, half resolution | The reflections of this frame and the last, ping-pong by frame parity |
| `weather_layer` | `Rgba16Float` | Premultiplied radiance of the particles in the `sharp` layer, transmittance in `a`; read by the tone map only while such particles are drawn |
| `fog_noisy` | `Rgba16Float`, half resolution | This frame's traced fog light, the reach of the ray in `a` |
| `fog_history` pair | `Rgba16Float`, half resolution | The denoised fog light of this frame and the last, ping-pong by frame parity |
| `fog_light` | `Rgba16Float`, half resolution | The denoised fog light the composite reads, the reach of the ray in `a` |
| `cloud_mask` | `R32Uint`, one texel per 8x8 cells of the cloud images | One where a pixel under the tile shows sky |
| `cloud_light`, `cloud_sky_visibility` | `Rgba16Float`, half resolution | This frame's cloud march |
| `cloud_history_light`, `cloud_history_visibility` pairs | `Rgba16Float`, half resolution | Accumulated clouds, ping-pong by frame parity |
| `cloud_resolved_light`, `cloud_resolved_visibility` | `Rgba16Float`, half resolution | The clouds the composite upsamples |
| `color_current` | `Rgba16Float` | Current frame's pre-exposure HDR colour |
| `glass_tint` | `Rgba16Float` | The share of what lies behind a glass sample that passes through it, one in `a` on glass samples |
| `glass_front` | `Rgba16Float` | The fog and particle light in front of a glass sample |
| `color_resolved` | `Rgba16Float` | The current colour with the glass checkerboard resolved |
| `disocclusion` | `R32Uint` | One where the history holds nothing of what the pixel sees |
| `color_history` pair | `Rgba16Float` | Accumulated HDR colour and accumulated velocity in `a`, ping-pong by frame parity |
| `color_meta` pair | `Rg32Uint` | View distance bits and surface id; zero depth bits mark invalid history |
| `dof_input` | `Rgba16Float` | The colour with its signed depth of field blur radius in pixels in `a` |
| `post_color` | `Rgba16Float` | The colour after motion blur and depth of field |
| `bloom_down`, `bloom_up` | `Rgba16Float`, 1/2 down to 1/32 | Five downsample levels and four upsample levels |
| `bloom_streak` | `Rgba16Float`, half resolution | The bloom with its streak, which the tone map adds |
| Cloud shadow map | `R32Float`, 256x256, owned by `FrameBuffers` | Sun transmittance through the clouds over the ground around the camera |
| Cover map | `R32Float`, 256x256, owned by `FrameBuffers` | Height of the highest solid voxel over each column near the camera |

A pass reads an image as an unfilterable sampled texture with `textureLoad`
and writes one as a write-only storage texture, never both in one dispatch;
wgpu tracks the usages and places the barriers. The world passes use no
samplers apart from the cloud noise. The G-buffer images are render attachments
of the primary pass and sampled textures afterwards, and `particles` and
`weather_layer` the same for the particle passes.

## Bind groups

Group 0 is shared by every world pass and owned by `FrameBuffers`. Each buffer
is visible only to the stages that read it, which keeps every pipeline within
wgpu's default limit of storage buffers per stage:

| Binding | Type | Contents |
| --- | --- | --- |
| 0 | Uniform buffer | `FrameUniforms`, 1088 bytes |
| 1 | Storage buffer | `GpuLight[]`, 64 bytes each, one per light |
| 2 | Storage buffer | `GridRecord[]`, 96 bytes each: one per grid for this frame and the foliage record after them, then the same as they stood in the previous frame, from index `grid_count`, which counts the foliage record; each holds origin, dims, buffer offsets, the three basis columns, each column's inverse square length and the grid's fade as `dissolve` |
| 3 | Storage buffer | Per grid, packed voxel material bytes four per 32-bit word, then the grid's brick and block occupancy bits |
| 4 | Storage buffer | Palettes, 256 `PaletteEntry` per grid, two `vec4` each: `(rgb, emissive)` then `(roughness, metallic, transmission, _)` |
| 5 | Storage buffer | Auxiliary words: the shadow cell index at `fallback_base`, then the particle density volume, one float per cell, at `density_base` |
| 6 | Sampled texture | The cloud shadow map, `R32Float`, 256x256 over 4096 m around the camera |
| 7 | Sampled texture | The cover map, `R32Float`, 256x256 over the weather's cover extent around the camera |
| 8 | Storage buffer, read-write | The world volume: grid ids, then the six occupancy levels, the first four at `FrameUniforms::world_offsets` and each of the others straight after the one below it |
| 9 | Storage buffer, read-write | The light clusters: per 8x8 tile, `light_words` words of one bit per light |
| 10 | Storage buffer | Grid table indices the primary pass draws, far grids first |
| 11 | Storage buffer, read-write | The sky light volume: two words per cell, three cascades of 64x32x64 cells |

The cloud shadow and cover maps are written by their own passes, which bind
`FrameBuffers::blank_group` instead: the same buffers with a one-texel map at
bindings 6 and 7, since a texture cannot be sampled and written in one
dispatch. A buffer that has to grow is replaced, and the group is rebuilt with
it. The voxel and palette buffers keep their contents when they grow:
`GrowBuffer::reserve_keeping` copies the old buffer into the new one on the
GPU, so one more grid never means writing every grid again.

`FrameUniforms`, `GridRecord`, `GpuParticle`, `GpuStyle` and `GpuField` are
pinned by `const _: () = assert!(size_of::<...>() == ...)` beside their
definitions. They, `GpuLight` and `PaletteEntry` are `#[repr(C)]` and derive
`bytemuck::Pod`, which refuses implicit padding, so each is laid out field for
field like its WGSL struct. `GridRecord` had no spare word for the fade, so it
ends with `dissolve` and three words of explicit padding, the 16 bytes WGSL
rounds the struct up by.

Group 1 belongs to each pass and holds its images and its own buffers;
`Bindings` builds it, one per frame parity where the pass ping-pongs, and
rebuilds it whenever the targets or the cloud noise are replaced. There are no push constants: a pass that needs parameters reads a
16-byte uniform in group 2, such as the bloom level's
threshold, ceiling and mode or the cloud noise kind, and the motion blur and depth of field passes read
the 32-byte `PostParams`. The world volume passes have a group 1 of their
own: a uniform block per dispatch at a 256-byte dynamic offset, and the pass
list of grids and boxes the dispatches work through.

All grids live in one voxel buffer and one palette buffer, indexed through the
grid table, so a shadow or occlusion ray started in one grid can hit any other.
Each grid owns a slot in the voxel buffer that stays put between frames: a new grid
or one whose `version()` changed has only its own slot written, a grid that
goes away returns its slot to a free list, and a buffer that has to grow
carries what it held over on the GPU. A grid of 65536 voxels or more whose
owner names the boxes of voxels written since the last frame
(`frame::Grid::changed`, which the stage fills from
`Grid::cells_changed_since`) has only those boxes written, and the occupancy
bits of the bricks they touch redone and the stretch of occupancy words their
layers take written, so a crater in a terrain chunk uploads the crater.

The upload is in two parts (`GridStore::plan` and `GridStore::write`). The
plan gives every grid its place and returns the records, which is all the
rest of the upload needs; the write copies the voxels. When a frame has half
a megabyte of voxels or more to copy, as when a blast makes hundreds of
pieces, the write runs on a thread of its own beside the grid table, the
world volume, the cell index and the culling, and is waited for before
anything is submitted. The many small writes go through a staging belt
(`wgpu::util::StagingBelt`) and not the queue, which makes a staging buffer
for each. The occupancy bits of a grid whose boxes hold 4096 rows or more
are redone on another thread while its voxels are written, since both read
the same rows. From 1024 grids on, the grid table and the list of the grids
in view, which follow from the records alone, are worked out on a thread
beside the world volume and the cell index as well.

The boxes of a large grid are not written as boxes when they hold 256 rows
or more. A hole in a building changes a few dozen voxels in each of tens of
thousands of rows: a write for every row costs more than the voxels it
carries, and one write over all the rows sends megabytes that did not
change. The changed voxels of each row are packed end to end instead
(`grid_table::pack_rows`), four to a word, with a list of where each stretch
of at most 256 words goes, and one compute pass (`voxel_scatter.wgsl`,
`world::scatter`) puts them in place, a thread a stretch; rows whose words
overlap or follow each other are one stretch, so no two stretches name the
same word. Grids whose palettes hold the same materials read one palette
between them: a palette is written when the first grid takes it and freed when
the last lets go, so the fragments of a wall cost their voxels and no palette
room of their own. Streaming grids in and out therefore costs the
grids that moved, not the whole scene. A buffer grows to the next power of two,
clamped to the largest size the device binds: the smaller of its
`max_storage_buffer_binding_size` and `max_buffer_size`, rounded down to a
multiple of 4, which is a little under 2 GiB on many GPUs. The voxel buffer
holds one byte per voxel and the occupancy bits of every grid, so it is the
one a large world fills. A grid that fits neither a free range nor the room
left below that limit gets no slot: it is left out of the grid table, the
world volume and the cell index for the frame, so it is neither drawn nor
traced, the grids that have slots keep them, and it is tried again every frame
until room is freed. The renderer says so once on the standard error, with the
bytes needed and the limit, and again only after every grid fitted in between.
A game reads the bytes in use and the limit from `Scene::voxel_memory`
([Voxel memory](api/scene/voxel-memory.md)). The grid table is laid out every
frame, which is what a
moving rigid body needs: this frame's records, then the previous frame's,
matched to this frame's grids by handle, and a grid that did not exist last
frame gets its current record, so it reads as not having moved. Only the
stretch of records that differs from what the buffer holds is written, so a
scene whose grids rest uploads none of it.

## Primary pass

Each visible grid's box is drawn, and every fragment generates a camera ray
through its pixel from the frame uniforms, then `trace_grid` walks that grid
with an Amanatides-Woo DDA; the depth test keeps the closest hit. The ray is carried into the
grid's space by `world_to_grid` before the DDA, so a grid attached to a rotating
rigid body renders without any change to the traversal. A record's basis columns
may be scaled, so the transpose is not the inverse: each record also carries
`1 / dot(column, column)` per column, and `world_to_grid` scales the transposed
product by it, which inverts a rotation-and-scale basis exactly. Origin and
direction take the same map, so `t` still needs no rescaling. On a hit the
pass writes the world position, the view distance, the palette colour and
emissive, the roughness and metallic pair, and the surface id
`grid * 16 + glass * 8 + face`, and sets the fragment depth from the view-projection. The face id
stays in grid space; later passes turn `face_normal(face)` into a world
normal with `grid_to_world_normal`, the inverse transpose, which keeps a
non-uniform scale from tilting a face's shading. A fragment whose ray misses is
discarded; the G-buffer is cleared to zero and the depth to zero first, so it
is fully defined.

Transmission comes from the palette's second vector. Glass is a checkerboard:
on pixels whose `x + y` is odd, `glass_sample`, the primary
ray stops at the first voxel whatever its transmission and flags a
transmissive one as glass in the surface id; on the other pixels it skips
transmissive voxels and reaches the nearest opaque surface behind. Shadow and
ambient-occlusion rays skip transmissive voxels on every pixel.

### Grid fade

A game cross-fades two grids that cover the same ground, a coarse terrain
grid and the finer ones that replace it, with `Scene::set_voxel_grid_fade`
([Grid fade](api/scene/grid-fade.md)): a fade in `[0, 1]` per grid, one by
default, and whether the grid takes the complementary pattern. The fade is
render state held beside the grid's frame palette in the scene; it reaches the
frame as `Grid::fade` and never touches the grid's cells or versions.

`dissolve_of` packs it into `GridRecord::dissolve`: in the low nine bits, how
many of the 256 dither levels the grid is missing from, `256 - ceil(fade *
256)`, so zero is a grid that is fully there; bit 16 for the complementary
pattern; bit 17 when the grid is left out of secondary rays. The first thing
`shade_primary` does is `grid_dissolved`: `dither_level` turns the pixel
coordinate into a level from 0 to 255 by interleaved gradient noise, and a grid
missing from `n` levels is discarded on the levels from `256 - n` up, or, when
complementary, on the levels below `n`. A grid of fade `f` and a complementary
one of fade `1 - f` thus split the levels between them, and because the drawn
levels are rounded up, rounding in either fade can only make one level belong
to both, where the depth test picks one, and never to neither. The pattern is
the same every frame: a pattern that moved would have to be resolved by the
denoiser, whose history is keyed by surface id and would be rejected on
every pixel that changed hands, so it stays put and the anti-aliasing softens
it. A discarded fragment traces nothing, and `visible_grids` leaves a grid at
fade zero out of the draw list altogether, so it costs the pass nothing. Such a
grid keeps its slot in the voxel and palette buffers, which lets a game upload
a grid a frame or more before it starts to fade in.

The other consumers of grids follow one rule each:

| Consumer | A fading grid |
| --- | --- |
| Primary pass | Dithered by its fade; not drawn at zero. |
| Shadow, ambient occlusion and contact rays, the sky light volume, reflections, water reflections and shadows, fog and particle shadows, the cover map | There in full from a fade of `GridFade::CAST_THRESHOLD`, one half, and absent below it. |
| World volume and cell indexes | Hold the grid from one half up, and not below: this is how the rule above is enforced. |
| Denoise and anti-aliasing passes | Unchanged. A pixel that passes from one grid to the other changes surface id and starts its light history afresh. |
| Glass, weather on surfaces, motion reprojection | Unchanged: they read the record of the grid the pixel shows. |
| Physics, `Scene` ray casts, picking, particle collision, destruction, saving | Ignore the fade entirely. |

Every secondary ray reaches grids through the world volume or the cell indexes
and never by walking the grid table, so the half-way rule lives where those two
are built. `volume::Tracker` gives a grid that does not cast an empty cell box
and never names it a candidate, and marks the grid's box dirty on the frame its
fade crosses one half, so the volume gains or loses it in one patch; `splat`
and `gather` in `world_volume.wgsl` skip such a record as well.
`FrameBuffers::indexed_members` leaves it out of the cell indexes, which are
rebuilt when their layout changes. In a cross-fade whose fades add up to one,
exactly one side casts at a time, so a shadow is never cast twice and never
dithers; the price is one step in the shadows half-way through, between two
grids that describe the same ground. A ray that starts on the pixels of the
side that does not cast is tested against the side that does, like any other
surface.

## Foliage pass

[Foliage](api/scene/foliage.md) is the one thing in the G-buffer that is not
traced: `FoliagePass` rasterises every blade as a box, in the primary render
pass after the grids, so the depth test settles blades against voxels and
against each other. The pipeline writes the same four attachments with the
same reversed depth test, culls back faces and takes its geometry from the
vertex index, 30 vertices a blade for its four sides and its top, with one
56-byte instance record per blade: the base position and width, then the
height, taper, lift and sway, then the lean at rest, roughness and emissive
as three `Float32x4`, and the base and tip colours as two `Unorm8x4` holding
the square roots of the linear channels, which the vertex stage squares.

Every patch owns a vertex buffer that is written only when the patch appears
or its version changes, and dropped when the patch is gone. On the host,
`drawn_blades` skips a patch whose box, grown by 0.75 m, lies outside the view
or beyond `FoliageSettings::distance`, and otherwise draws the leading
`FoliageSettings::drawn_share` of the patch's instances: all of them within
the detail distance, then `detail_distance / distance` of them, down to one in
`widen_limit`. The vertex stage widens each blade by the reciprocal, from its
own distance, so a thinned field keeps its cover, and scales its height down
to nothing over the last fifth of the draw distance.

The top of a blade is narrowed by its taper and moved by its lean at rest and
by the wind. The bend is computed per vertex in `wind_lean` of `foliage.wgsl`
from `FrameUniforms::weather_wind` and the pass's own 48-byte block in group
1: how far the wind has carried the gust pattern, which the pass integrates
from the wind and each frame's `delta_seconds`, a clock for the flutter, the
sway and flutter scales, the detail distance and widening limit, the fade
distances, the index of the foliage record and the colour step. A vertex
moves sideways by the lean times its plant's sway times two and a half times
the square of its height above the root, capped at 60% of that height.

The fragment stage colours a blade from its base colour to its tip colour by
the height of the fragment along it. With a colour step set, that height is
quantised to steps of the step's size, widened with the blade, and each step
is brightened or darkened by a hash of the blade and the step, so the blade
shows as a stack of small voxels; each of the five faces is also drawn at a
fixed brightness of its own.

A foliage pixel has to look like a voxel surface to every later pass, which
find a surface's normal and its previous position through the grid its surface
id names. `FrameBuffers::upload` therefore appends one record after the frame's
grids in both halves of the grid table: an empty grid at the origin with an
identity basis. Every face of a blade writes
`encode_surface(foliage record, +Y, false)`, so foliage is lit, shadowed and
occluded as an upward facing surface where it stands, which keeps a field as
bright as the ground under it instead of half of every blade facing away from
the sun; its history is reprojected as if it stood still, and the denoiser
shares visibility between blades as it does across one flat surface. The
record has no voxels and is listed in neither the world volume nor the cell
index, so no ray ever hits it: foliage receives shadows and occlusion and casts
none. The sway is not carried into the reprojection, which the neighbourhood
clamp of the antialiasing absorbs.

## Water pass

[Water](api/scene/water.md) is drawn in two steps: a raster pass that says
where its surface is, and the composite, which shades it.

`WaterPass` draws every water patch of the frame as a height field. A patch is
a grid of 16-byte columns, surface height, depth and velocity, in a storage
buffer written only when the patch's version changes, beside a 48-byte block
with its origin, cell size and dimensions, the ripple clock and the rectangle a
finer patch covers. The vertex stage of `water.wgsl` builds two triangles a
cell from the vertex index, reads the heights of the four neighbours for the
slope, and the pass tests against the G-buffer depth without writing it, so
the ground hides the water where it rises through the surface. A fragment is
discarded where its column holds no water, a depth far below zero, and where
a patch with smaller cells covers it, drawn in by a cell and a half so the two
overlap; patches are drawn coarsest first. The pass writes two full-resolution
`Rgba16Float` images, cleared each frame: the water surface, holding the view
distance, the X and Z of the surface normal and the depth of the column, and
the water flow, holding the velocity and the ripple clock.

The HDR composite shades every opaque or sky pixel as before and then, where
the water surface image holds a distance, calls `shade_water` of
`water_shade.wgsl` with the pixel's colour as what lies behind:

- The normal is the surface's own slope plus small ripples: five summed sine
  waves, evaluated twice at positions carried along by the flow for 2.6 s each
  and cross-faded half a period apart, so the pattern drifts downstream
  without stretching; they fade with distance.
- The reflection is one ray traced through the world with
  `world_trace_closest`, up to 90 m: a hit is lit by the directional lights and
  the ambient light and fogged, a miss is the sky. The directional lights add a
  glint through the specular lobe, behind one shadow ray each.
- What lies behind is dimmed by `exp(-absorption * path)`, where the path is
  the distance from the surface to it along the view ray, limited by the
  column's depth over the cosine of the view angle, and the water adds its own
  scattered colour as the path grows. Nothing is refracted: the view ray goes
  straight on.
- Fresnel, with a normal reflectance of 0.02, mixes the two, and foam is laid
  over where the column is shallower than 0.14 m or the water faster than
  2.2 m/s.

Fog and particles are then applied for the distance of the water instead of
what is behind it. Water is not shaded over glass samples, casts no shadow and
does not appear in the reflections of other surfaces. `FrameUniforms` carries
the absorption, scatter, ripple and foam settings.

## Diffuse light pass

The light cluster pass first reduces each 8x8 tile of the G-buffer to the box
around its visible surfaces and sets a tile's bit for every light whose range
touches that box, and for every directional light.

`diffuse_light.wgsl` runs at half resolution, `ceil(width / 2)` by
`ceil(height / 2)`. Each of its pixels stands for the full-resolution pixel at
twice its coordinate, whose G-buffer entry it reads, so every half-resolution
sample is one real surface point rather than an average of four, and the
denoiser can keep comparing surface ids and planes. It writes the direct light
that arrives at the point, per unit of surface colour, in `rgb`, and the share
of the ambient light that arrives in `a`.

Ray origins are offset a thousandth of a voxel along the face normal, which
lies in the empty cell in front of the face. A grid whose voxels do not
coincide with cells of the [world volume](#world-volume), a turned or moving
body, is walked voxel by voxel from an origin half a voxel out instead when it
is the grid the ray leaves, to avoid self-intersection.

Per light of the pixel's tile the pass traces at most one shadow ray, with
`world_trace_any`, which exits on the first solid voxel:

- `light_toward` in `light_sample.wgsl` aims at a point moved at random within
  the light's size, or tilts a directional light by its angular radius, which
  spreads the edge of a shadow into a penumbra over the frames. The falloff
  and the cone are those of the moved point.
- The light counts by the cosine to the normal, its falloff and `1 / pi`, in
  full or not at all by the ray, dimmed by smoke.
- The shadow ray of a point or spot light ends twice the light's size short of
  it, so a light may sit inside the voxels of its own lamp.
- A light that adds less than `FAINT_LIGHT_HIGH` to the pixel, as the exposure
  shows it, is traced for the share of the pixels its brightness is of that,
  and counts as much more where it is, so a traced light adds that brightness
  and no more however faint it is. The mean is unchanged, a pixel far from a
  lamp, or under a faint moon, seldom traces a ray for it, and no light is cut
  off at a brightness the eye can tell, so none pops in as the camera nears it
  or as the lamps come on at dusk.

The falloff of a point or spot light is `window^2 / (d^2 + 0.25)`
(`windowed_inverse_square` in `lighting.wgsl`): the inverse square of the
distance, softened half a metre from the light so that a surface a hand
from a lamp is bright and not blown out, times a window that reaches zero at
the light's range.

The light is weighed along a smoothed normal, not the face's own.
`smoothed_normal` adds to the face normal the normals
of the surfaces at eight taps of a fixed golden angle spiral around the pixel,
each weighted less the further out it lies, and normalizes the sum. A tap
counts only when its view distance is within half a voxel of the pixel's, so
the two faces of an edge blend into each other and a silhouette does not blend
with what lies behind it. The spiral is three pixels wide at 1080 lines, scales
with the height of the target, and shrinks to nothing at 5 m, where a voxel is
too small for its edges to show; glass keeps its face normal. The edges of
voxels near the camera therefore catch the light as if they were rounded,
instead of the light stepping from one face to the next. A light still counts
only where the face itself is turned to it, so a smoothed normal never lights
a face from behind.

The ambient share (`ambient_share`) is one ray, spread by the
cosine about the smoothed normal, of how far each gets before something stops
it, as a share of `ambient_occlusion_distance`: a crease is dark, a wall a few
metres off dims a little and open ground is fully lit, scaled by the
ambient-occlusion intensity. A ray counts for 0.6 from straight below and for
one from straight above (`AMBIENT_FROM_BELOW`), since the sky is brighter than
the ground under it, and a ray that points into the face gets nowhere. With
ambient occlusion off the share is that tilt alone.

Random numbers come from a rank-1 R2 lattice over the pixel coordinate,
advanced per frame along the R2 sequence, so every pixel walks a
low-discrepancy sequence of its own over time while each frame stays blue
across the screen. Each light and each ambient ray offsets both the lattice
and the frame by a salt. There is no noise texture to load.

## Sky light volume

The ambient light of the sky is occluded by the world, not only in creases.
`SkyVolume` in `world/sky_volume.rs` keeps, for the space around the camera,
the share of the sky's ambient light that reaches each point, straight from
the sky or bounced off surfaces. The passes that light what no ambient ray is
traced for multiply the ambient light by `sky_light(p)` from `sky_light.wgsl`:
the particle lighting, and the glass and the water of the composite. Opaque
surfaces take their ambient share from the rays of the diffuse light pass. The volume is on while `ambient_source` is `Sky`,
rays trace the world and the frame has a camera. Otherwise
`FrameUniforms::sky_cascades` is zero, `sky_light` is one, and a flat ambient
colour stays as flat as it was authored.

The volume is three cascades of 64x32x64 cells centred on the camera, with
cells of 0.5 m, 2 m and 8 m, so they span 32 m, 128 m and 512 m across. A cell
is two words of the storage buffer at group 0, binding 11. The first holds the
share in twenty-four bits, fine enough for the faint light deep in a cave, a bit
that is set while the cell lies in open space and has been traced, and six bits
for the sides on which the cell beside it lies open to it. The second holds
what the cell's own rays brought. Cells are addressed by their world cell coordinates
wrapped to the size of a cascade, so moving the camera moves no data. A cascade
is placed on multiples of four cells, and `entering_cells` lists the slabs of
cells that entered it, which are traced before anything reads them.

`sky_update.wgsl` traces sixteen rays per cell, a fixed spiral over the upper
hemisphere in which each direction stands for the same solid angle. Every cell
traces the same directions in every update, so nothing in a cell is left to
chance: a still world gives a still volume, and neighbouring cells, which see
nearly the same things along the same directions, hold nearly the same light.
Random directions leave each cell with an estimate of its own that wanders
from update to update, and deep in a cave, where the light comes in along a
few directions only, that shows as blobs of light that come and go.

A ray travels sixteen cells of its cascade. One that gets that far brings what
the next cascade holds where it ends, or one in the last cascade, where it has
reached the sky. One that hits a surface brings its bounce: the luminance of
its palette colour times the share that reaches the surface. The fine cascades
so trace short rays and the light is handed down from the coarse cascades to
the fine ones. The finest cascade traces voxels with `world_trace_closest`;
the others trace voxels over their first 0.8 m and bricks from there on with
`world_trace_bricks`, in a quarter of the steps; the brick walk passes over the
brick a ray starts in, where a thin roof right over the probe may lie.
The mean of the rays is what the cell's rays bring. A cell
whose probe lies inside a voxel is marked closed and left out of every lookup.

Sixteen directions miss the mouth of a tunnel from a few metres inside it, and
what they bounce off fades within a metre or two, so light also spreads from
cell to cell: a cell holds what its rays bring, or `SKY_SPREAD` of what the
brightest cell open to it holds if that is more. Which of the six cells beside
a cell lie open to it is found with six short rays when the cell is traced
and kept in its word. The light of a tunnel therefore falls smoothly with its
length, to a tenth five metres in and a hundredth ten metres in, goes round
corners and holds no noise; a coarser cascade loses as much over the same
distance.

The spread is a pass of its own, the `spread` entry point, which traces
nothing and so runs over every cell of every cascade every frame. Light
crosses a cell a frame, thirty metres a second at sixty frames, however seldom
a cell is traced: a wall opened onto a dark tunnel lights the tunnel within a
few frames, and light that is cut off drains at the same pace, since every
frame a cell falls back to its own rays or a share of its neighbours.

Every frame one cell in eight of the finest cascade and one in sixty-four of
the others is updated, 327 680 rays, in one dispatch whose parts, one per
cascade, are stacked along z. A thread traces one ray, and the sixteen threads
of a cell add their rays up in workgroup memory. A dispatch takes as long as
its slowest thread, not as long as its rays put end to end, so running the
rays of a cell side by side and the cascades in one dispatch is what keeps the
pass to a fraction of a millisecond whatever the size of the target.

A hole blown into a wall does not wait for its cells' turn. The world volume
reports the bounds of what it patched in a frame (`Cells::changed`), and
`dirty_cells` turns them into the cells of the finest cascade within a cell of
them, which are traced again in that frame, before the rolling update, like any
other update. More than 4096 cells (`DIRTY_CELL_LIMIT`), as when debris flies
all over a street, are left to the rolling update, and so are the coarser
cascades, whose cells are too large for a hole to change much.

`sky_light` reads the finest cascade that holds the point, interpolated between
the open cells around it, and fades into the next cascade over the two cells at
the border of a cascade; outside the last cascade it is one. A point with no
open cell around it reads as dark. `sky_surface_light` reads it for a surface,
half a cell in front of it, and counts only the cells on the surface's side, by
how far in front of it they are, so the light on the other side of a thin wall
or floor does not show through. The cascades are read by a function each
rather than in a loop, which compiled to code several times slower.

## World volume

Shadow, ambient and sky light rays are traced through a world volume rather than grid
by grid: one 32-bit grid id per voxel-sized cell and six occupancy levels,
each a 2x2x2 reduction of the one below, which let a ray skip 2, 4, 8, 16, 32
or 64 empty cells at a time. All of it lives in one storage buffer, the ids first.

A cell is exact when it is one opaque voxel of its grid: the grid's basis
columns lie along the world's axes at unit length, its origin lies a whole
number of cells from the volume's, as static buildings and terrain do, and the
voxel lets no light through. `cell_value` in `world_volume.wgsl` sets the top
bit of such a cell's id, `WORLD_CELL_EXACT`, and a cell holds the highest value
among the grids that cover it, so an exact one wins. A word of the lowest
occupancy level holds a bit for each of the eight cells under it that is
occupied and, eight bits up, a bit for each that is exact; a word of the
levels above holds a bit for each of the eight cells of the level below that
holds anything. A ray that enters an exact cell has
hit that voxel, at the distance it entered the cell, so `world_trace_volume_hit`
stops there instead of walking the grid with `trace_grid`: a shadow or ambient
ray, which asks only whether anything is in the way, reads no id at all, and a
ray that wants the hit reads the id and the voxel's material and turns the
face it entered by into the grid's axes (`exact_cell_hit`). A cell that is not
exact, of a turned or moving body or of glass, names its grid, which is walked
as before, with one exception. A cell whose centre lies in an opaque voxel
carries `WORLD_CELL_OPAQUE`, and the lowest occupancy level a bit for it
sixteen bits up; a ray that asks only whether anything is in the way stops at
such a cell of another grid than the one it starts on once it is two cells
(`WORLD_NEAR_CELLS`) from its origin, without walking the grid. A heap of
rubble shades and occludes by its cells there, to within half a voxel, and a
ray through it walks none of its pieces; next to its origin the grids are
still walked, so contact shadows stay sharp. The walk remembers the blocks of sixteen and of eight cells it
found occupied, with their words, and the last word of the lowest level, so
the steps from cell to cell inside them read nothing, and an empty block of
eight or of four cells beside one it remembers is told by the bit of the word
over it (`world_child_bit`), without a read. Holding the word of every level
the same way was tried and is slower: what a step costs is its branches more
than its reads.
A shadow ray starts in the empty cell in front of its surface, so exact cells
need no offset for the grid the ray leaves, and a ledge shades the wall right
under it.

Grids whose bounds extend outside the volume are kept in a shadow cell index.
The world volume is at most 1024 cells along an axis, so a scene larger
than 102.4 m puts most of its grids here. A volume whose buffer would exceed
the device's storage binding size keeps its ground and is lowered from the
top, 32 cells at a time, until it fits (`Cells::fitted`); what lies above it
goes through the index. `cell_index::build` buckets the
grids' world bounds, grown by 0.2 m, into a uniform grid of cells 3.2 m wide
(wider only to stay under 48 cells an axis, since the index is laid out and
sent again in every frame in which a grid changes cell) and writes it into the auxiliary
words: eight words of header holding the cell counts, the cell width, the
origin and where the near index starts, then an offset and count per cell,
then the grid indices.

A scene too large for 3.2 m cells would put a pile of small bodies in one
wide cell, and every ray through that cell would test each of them. Such a
scene gets a second, near index after the first: 40 by 24 by 40 cells of
3.2 m around the camera, its corner snapped to 12.8 m so it stays put while
the camera moves a little. A grid wholly inside that box is listed in the near
index alone, one that straddles it in both, and the header of the spanning
index holds the word the near one starts at, zero when there is none.

`cell_index::layouts` works out, every frame, which cells each grid touches,
and the indexes are built and uploaded again only when that differs from the
frame before: a body that moves without leaving its cells costs nothing.
After tracing the volume, `indexes_trace` walks the near index and then the
spanning one; `index_trace` crosses the cells of one with a
3D DDA and tests only the grids listed in each. A grid spans many cells, so it
is traced in one of them only: the cell the ray enters the grid's bounds in,
which `grid_entry` finds, or the first cell of the walk when the ray is inside
them by then. The last four grids dealt with are remembered, so the cells that
list them again skip them outright. A ray therefore costs the grids near it,
once each, and not every grid in the scene; tracing a grid again in every cell
that lists it, as a short memory alone allows wherever more grids than it
holds share cells, was most of the cost of a long ray over crowded ground. The
result is the same as testing every grid. `trace_grid_bricks` is the cheaper
walk of one grid for rays that ask how open a place is: it steps through the
4x4x4 bricks described below instead of voxels, passes over the brick it
starts in and stops at the first brick that holds a voxel. This preserves shadows across the
whole scene while keeping the dense volume small. Primary rendering already draws each grid's bounding box, so
boxes outside the view produce no fragments; shadow casters remain available
even when they are behind the camera.

Inside a grid, `trace_grid` skips empty space with two occupancy levels stored
in the voxel buffer straight after the grid's material words: one bit per 4x4x4
brick and one per 16x16x16 block, set when any voxel in it is non-empty, sized by
`occupancy_words`. On entering a new brick the ray reads its bit; an empty
brick, or the empty block that holds it, is left at the far face in one step
instead of one voxel at a time. `OccupancyCache` builds the bits when a
grid's `version()` changes and keeps them per handle otherwise. The bits
stored beside a grid's voxels in the voxel buffer are built by
`frame::grid_occupancy` when the grid is first uploaded or its `version()`
changes, unless the frame's `Grid::occupancy` already holds them: a grid made
from a [voxel body blueprint](api/voxel/voxel-body-blueprint.md) carries them
from the thread that built the blueprint until it is edited. The voxels
themselves are written to the buffer as they are, one byte each.

`volume::Tracker` compares each frame's grids with the last frame's by
handle, place in the grid table, `version()` and `transform_version()`, and
rebuilds only what changed. A grid that moved or was edited marks the cell box
it covered last frame and the one it covers now, each grown by a cell; a grid
that appeared marks its box, one that is gone marks the box it had, one whose
[fade](#grid-fade) crossed one half marks its box as if it had appeared or
gone, and one
that took another place in the table marks its own, because the volume stores
a cell's grid as its table index. For
each box the `gather` entry point of `world_volume.wgsl` clears every cell and
writes the highest id among the grids whose own box overlaps it and which hold
a solid voxel at the cell's centre, and `downsample` then rebuilds only the
matching boxes of each occupancy level. A frame in which nothing moved touches
the volume not at all, and neither does a grid that comes or goes outside it.

A grid of at most 32768 voxels, a fragment or a prop, is treated otherwise,
so that thousands of pieces in flight cost the volume nothing. It keeps the
cells it was written with while it stays within the cell of padding around
them. Once it leaves them it is taken out of the volume, its cells cleared,
and listed in the cell index instead (`Tracker::holds`), and it is written
back when it has stayed within a cell of one place for three frames. A crumb
of at most 512 voxels is not listed in the cell index while it is out of the
volume (`FrameBuffers::indexed_members`): a blast throws thousands of them, a
ray that crosses their cloud would try them one by one, and the shadow of a
crumb in flight is not seen; it casts again once the volume holds it. A frame
takes out and writes back 96 such grids at most, under the 128 boxes below,
so their boxes are patched one by one; a grid that waits its turn to leave
keeps its cells a few frames more, and one that waits to return is traced
through the index meanwhile. The grids that touch a region are found through
bins of 32 cells across the ground, not by trying every grid.

An edited grid whose owner names the boxes of voxels that changed
(`frame::Grid::changed`) marks the cells of those boxes and not its whole box,
so a crater in a building dirties the crater. More than 128 boxes are united
by the block of the volume their lowest corner lies in, blocks of 16 cells
first and then of twice that until 128 are left, and boxes that touch are
united while their union has no more cells than the two together, which
unites the box a body left with the one it entered and never adds work; a
looser rule compounds until a cloud of debris is one box around all of it. A
region is then filled the cheaper of two ways: `gather`, which costs its cells
times the grids that touch it and suits the small box around a moving body, or
a clear followed by `splat`, which writes every voxel of those grids and suits
a large region full of fragments. A grid is splatted once however many regions
name it, so a region counts a grid another region already splats as paid for.

However many regions a frame patches, it records a handful of dispatches in
one compute pass (`volume::plan`): one `gather` that clears the regions to be
splatted, one that gathers the others, up to three `splat` dispatches and one
`downsample` per occupancy level. Each works through a run of the pass list,
a storage buffer beside the uniform block the dispatch reads at its own
dynamic offset: the candidate grids of each gather, the grids of each splat,
and tables of boxes, twelve words a box. A dispatch over boxes is laid out as
rows of workgroups; a thread finds its box by a binary search of the
workgroups before each box in its table and its cell from what is left
(`box_cell`). A splat gives each grid one workgroup of 256 threads when it has
under 16384 voxels, eight up to 262144 and sixty-four above, so a fragment of
a few voxels does not start the sixteen thousand threads that write a
building.

The whole volume is rebuilt instead, by clearing the buffer and splatting every
grid's voxels the same way, on the first frame, when the buffer is
replaced, when the volume's origin, size or enablement changes, and when
filling the dirty regions would cost about as much as the rebuild.

A grid is held by the volume, and kept out of the cell indexes, when its
bounds lie inside the volume give or take a thousandth of a voxel
(`volume::grid_fits`), so a slab laid out to end on a face of the volume is
not traced through the index for the rounding of its origin.

## Denoise pass

`denoise.wgsl` shares the half-resolution grid of the diffuse light pass and
reads the G-buffer at the full-resolution pixel its sample stands for. It
first gathers the light around the pixel on a golden angle spiral of sixteen
taps, turned by a random angle per pixel, from two to twelve half-resolution
pixels out; the direct light is gathered from three quarters as far as the
ambient share, whose shade is soft anyway, so the edge of a
shadow stays an edge. A tap counts only when it lies the way the pixel's
surface does: two surfaces lie the same way (`surfaces_aligned` in
`frame.wgsl`) when they are the same face of one grid or faces of two grids
whose world normals agree to within a cosine of 0.9, glass only with glass.
For the direct light the tap must also lie within half a voxel of the pixel's
plane (`DIRECT_PLANE_REACH`), the same face of the same grid included, so a
wall and the lit curtain behind its window keep their own light and no glow
spreads around the window. For the ambient share it may lie three voxels off
(`AMBIENT_PLANE_REACH`), from a sill or a moulding to the wall it stands out
of, since such faces are too narrow to find enough taps of their own. Grids
that adjoin and the fragments of a broken wall filter as the one surface they
look like. The summed weight of the taps that counted, as a share of five
(`FULL_NEIGHBOURHOOD`), is the pixel's company.

The world position is then carried back to where its grid stood in the
previous frame, through the grid's current and previous records, so a surface
on a moving grid finds its own history rather than whatever the camera saw
there before, and reprojected through the previous frame's view-projection. A
history tap is rejected when it falls off screen or when its surface does not
lie the way the pixel's does; a tap of the same grid must lie in the same
voxel layer along the face normal, which the history keeps beside the light
(`surface_layer`), so a pipe never takes over the light of the wall a hand
behind it, and a tap of another grid must hold the expected view distance.

The direct light of a pixel with full company is pulled into the range the
spiral found and blended in at four fifths (`HISTORY_SHARE`), falling to a
tenth at a speed of 30 pixels a frame at 1080 lines, so a shadow follows what
casts it within a few frames. The ambient share stays what it was on its
surface however the camera moves and is far noisier, one ray over a
hemisphere, so it is kept long: 0.98 a frame (`AMBIENT_HISTORY_SHARE`), 0.93
at speed, which leaves a single frame clean where the antialiasing has no
history to hide behind, as on everything that moves across the screen. Where
the ambient share the spiral finds this frame lies further from the history
than a frame's noise explains, by more than 0.2 and in full from 0.45
(`AMBIENT_SURPRISE_FLOOR`), the history is kept only as long as that of the
direct light, so the shade follows a wall blown away within a quarter of a
second. Its
history is first averaged with that of the pixels one and two steps to each
side of where the surface point was, as far as they show its plane
(`history_around`), which spreads the light along a surface a little further
every frame. A pixel with little company, as on a face a voxel wide, has no
range worth pulling its history into, since the range would be its own noisy
sample: by what its company lacks it keeps 0.98 of its history unclamped
(`LONE_HISTORY_SHARE`) and takes the averaged history for its direct light as
well. Without that such faces showed as specks that came and went with the
jitter. A pixel with no history of its own, as a strip of wall that comes
into view between the bars of a railing, takes most of what the pixels two,
four and six steps to each side of where it would have been hold of its plane
(`history_nearby`), and does not show one frame's rays while its own history
grows. There is no global reset when lights change. Resizing recreates the
history images, which start zeroed, so every pixel starts fresh.

## Presentation

The world passes, the G-buffer and the history targets are all sized by the
render extent, which is the window's size unless `set_render_resolution` asks
for another (see [Desktop](api/desktop.md)); a headless renderer renders at its
offscreen image's size. The target is the swapchain image, in
`Bgra8UnormSrgb` or another sRGB format whenever the surface offers one, or the
headless `Rgba8UnormSrgb` image. The tone map's render pass, which also draws
the debug lines, is the only world pass that writes it: `PresentRect::fitted` picks the largest rectangle of the target that
has the render extent's aspect ratio, centred, and the tone map draws a
fullscreen triangle with the viewport and scissor set to it, sampling the
tonemapped result with a bilinear filter of four taps, or one tap when the
rectangle is the whole target and the sizes match. The target is cleared black
first when the sizes differ, so the rest of it is bars, and to the frame's clear
colour otherwise. The user interface draws afterwards at the
target's own resolution. A capture copies the target after the overlays and
before the present, so it holds what was presented, bars and overlays
included; a swapchain that cannot be copied from yields an empty capture.

wgpu orders every host write, `Queue::write_buffer` and `write_texture`, before
the work submitted after it, so the renderer rewrites its buffers every frame
without fences of its own. `Renderer::draw` keeps one frame in flight: it
uploads the frame and records every world pass first
(`WorldRenderer::record_frame`), which needs nothing of the frame before and
so runs while the GPU still draws it, then waits for that frame
(`WorldRenderer::wait_for_frame`, which waits for the submission of its
passes and nothing submitted since) and submits
(`WorldRenderer::submit_frame`). Only what a frame takes from the one before
is left for after the wait. In `Auto` exposure the meter is copied into a
mappable buffer and mapped asynchronously after the submit; the next frame
adopts the reading once the wait has completed that mapping, and then writes
the frame block and the bloom thresholds, which hold the exposure, and records
its own meter into a short second command buffer submitted behind the first.
The GPU would stand idle while that is done, so the passes that read no
exposure, the world volume, the sky light, the cloud shadow, the cover map,
the primary rays, the light clusters, the fog, the clouds, the particles and
the water, are submitted by `record_frame` itself, behind the frame before
and with a frame block that holds the exposure as it stood: the GPU goes on
with them the moment that frame is done, and the block is written again with
the new exposure before the diffuse light, the reflections, the composite and
what follows are submitted.
A frame that builds the images anew, the first or one of another size, reads
the meter before it does. A profiled frame
writes a timestamp around every pass when the device offers timestamp queries,
and its timestamps and ray counters are copied into one of three readback
buffers that are collected a frame or two later without waiting.

## Composite

The denoised light and the reflections are upsampled per pixel, in one walk
(`upsampled` in `composite.wgsl`), from the 3x3 half-resolution samples
around it. A sample counts only when it shares the pixel's surface, as in the
denoiser, and is
weighted by its distance in the half-resolution grid and by how far its
surface point lies off the pixel's plane, so a shadow never bleeds across a
face edge or between two parallel faces at different depths. A pixel with no
matching sample, such as a face one pixel wide that no sample landed on,
takes the ambient share of the samples of the other surfaces around it, which
holds for the pixel as well, and traces its own direct light
(`orphan_light`): one shadow ray toward the middle of every light of its tile
that adds more than a hundredth, so the result is the same every frame and
such a face is neither a dark speck nor lit through a wall.

Misses take the sky or the flat background colour depending on
`BackgroundMode`. Hits compute
`albedo * (direct + frame.ambient * share + constant + emissive)`, where
`direct` and `share` are the two parts of the denoised light and `constant` is
a faint light every surface receives whatever hides the sky from it
(`CONSTANT_LIGHT`), so a closed room is dim and not black. A surface that
reflects is then mixed toward what it mirrors, tinted by its colour by its
metallic share, by how much of the reflection shows, both from the
[reflections](#weather) pass.
A glass sample is shaded as its surface alone: sky and direct-light
reflections weighted by Schlick Fresnel and its own diffuse share. Beside the
colour it writes `glass_tint`, the share of what lies behind that passes
through, `tint * transmission * (1 - fresnel)` with one in `a`, and
`glass_front`, the fog and particle light in front of the glass. The glass
resolve, run just before TAA, combines each sample with its four neighbours,
which are of the other kind: a glass sample adds its tint times the mean of the
neighbours that lie farther than it, less its own front light, since theirs
already holds it; a sample that lies farther than a glass neighbour is seen
through the mean of those neighbours; a sample beside glass but not behind it,
such as a window frame, keeps its colour. Glass is one layer per pixel at half
the resolution behind it; it does not refract the view or model
thickness-dependent absorption.
Fog is laid over the result first, as
`mix(fog_radiance(), color, transmittance) + fog_light`, then
particles, as
`color * particles.a + particles.rgb`, so they are HDR and share the world's
exposure and tone curve.
Particles of the `sharp` layer are applied in the tone map, after TAA, so they are read from
`weather_layer` and multiplied by the same exposure. The tone map adds the bloom, multiplies by the exposure, mixes the colour
toward or away from its grey by `saturation`, multiplies by `color_balance`,
applies the tone curve and raises the result to `1 / gamma`. The default curve
is `Exponential`, `1 - exp(-c)` per channel: linear near black, with a shoulder
that nears one and never clips, so a bright surface fades toward white instead
of holding a neon hue. `Aces` is the Narkowicz fit, which
scales its input by 0.6, applied to the brightest channel so
the pixel keeps its hue even at high brightness; `Linear` applies none. The result is
dithered by up to half a display step and written to the sRGB target, which
applies the transfer function. On a target that is not sRGB the
`ENCODE_SRGB` override constant of `tonemap.wgsl` makes the shader encode it.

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
`voxel_scene::frame::light::apply_atmosphere` multiplies each sky light's scene radiance by the same
atmosphere's transmittance from the camera's height towards it, through
`AtmosphereParameters::sun_transmittance` in `atmosphere.rs`, faded over its
disc as it crosses the horizon, and drops its scene lighting when that reaches zero, and
`FrameUniforms::new` averages the physical sky over 32 directions with
`AtmosphereParameters::ambient` in `atmosphere.rs` for the sky ambient. The
CPU model and `atmosphere.wgsl` share their constants. The depth correction applied
to the camera's view projection, which flips Y and remaps depth to `[0, 1]`, is
`voxel_math::projection::vulkan_depth_correction`.

In `Auto` exposure mode, `exposure.wgsl` meters the brightness of the resolved
HDR colour over five patches of a quarter of the image each way, 32x32 samples
each: the one in the middle counts for 0.4 and those in the middles of the
four quarters for 0.15 each, so what the camera looks at decides. The mean is
of the brightness itself, not of its logarithm, with a sample capped at 64: a
night lit by a few lamps meters as its lamps, and the exposure does not lift
the dark between them to daylight. It is written, with a written flag, to an
8-byte buffer the host maps. The next frame moves its exposure toward
`clamp(key / brightness, minimum, maximum)` by `1 - exp(-speed * delta_seconds)`
and multiplies the authored exposure by the result. The bloom threshold is
divided by the same factor.

## Clouds

The atmosphere and cloud constants below are the defaults of `Atmosphere`
and `Clouds`; every one of them reaches the shaders through `FrameUniforms`,
so a scene can change them.

`CloudNoise` holds three tileable noise textures that `cloud_noise.wgsl`
generates once, on the first frame with clouds: a 128³ `Rgba8Unorm` shape noise whose red channel
is Perlin-Worley and whose other channels are Worley fBm at rising
frequencies, a 32³ detail noise of three Worley fBms, and a 512² weather map
of coverage and cloud type. When the environment carries a weather map, it is
copied into the weather texture instead with `Queue::write_texture`,
the texture being recreated at the map's size; setting it back to `None`
regenerates the procedural map. They are sampled through one linear, repeating
sampler; every other world pass reads its images unfiltered. Lattice cells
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

`cloud_mask.wgsl` first marks the tiles of eight by eight cloud cells under
which a pixel shows sky, a workgroup a tile. A cell with no marked tile among
its own and the eight around it lies at least eight cells from the nearest
sky: nothing the resolve or the composite reads for a pixel of sky comes from
it, and the march leaves it clear, which is most of the image between
buildings and all of it indoors. A still image is what marching every cell
gives; sky that comes into view more than those eight cells from where sky
was has no history yet and settles over the frames the resolve blends.

`cloud_march.wgsl` traces one ray per half-resolution pixel that is left through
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
its alpha. `cloud_resolve.wgsl` takes the farthest distance in the 3x3
neighbourhood, moves that point back by the wind drift of this frame
(`FrameUniforms::cloud_motion`) and reprojects the direction to it through the
previous view-projection, so history follows clouds that move fast, as a
time-lapse does; a clear pixel reprojects by view direction alone, which is
exact at infinity. It clamps the history to the 3x3 range of the current
samples and keeps 90% of it. History is dropped when the clouds were
off last frame or the resolution changed. The composite upsamples the resolved
images bilinearly; they depend only on the view direction, so geometry edges
never bleed.

`cloud_shadow_pass.wgsl` marches 24 steps from each texel of a 256x256 ground
map spanning `Clouds::shadow_extent` (4096 m by default) around the camera and
snapped to its texels, towards the brightest scene-lighting sky light that
allows cloud shadows. `sample_light` multiplies that light's attenuation
by the map, looked up where the ray to the light from the shaded point meets
the ground, so lighting, shadow rays, fog and particles all see the same cloud
shadows.

## Weather

`Stage::weather()` carries the state the game sets ([Weather](api/scene/weather.md));
the frame assembly copies it into `RenderFrame::weather` and
`weather::write` writes it after the cloud block of `FrameUniforms`.
Nothing below runs, and no image is read, while the state is at rest.

**Cover map.** `cover_map_pass.wgsl` shoots one ray straight down, from 96 m above
the camera's height snapped to 16 m and over 192 m, for each texel of a 256x256
map snapped to its texel size, and stores the height of the first solid voxel it
meets, or -10000 where there is none. `world_trace_first` is the world volume
traversal of `world_trace_any` that returns the hit distance instead of a
flag, and takes the nearest hit of the grids that lie outside the volume. It
runs before the primary pass, so a roof placed or destroyed this frame is in it.
A point is covered when it lies below the height stored for its column;
`cover_exposure` probes 12 cm out along the surface normal, so the face of a
wall is judged by the column beside it, and allows 6 cm of slack, so a roof's own
top face is open. Columns outside the map are open. `cover.wgsl` holds the
lookups, `cover_height` and `cover_exposure`; `cover_blocks_path`, in
`particle_field.wgsl`, marches
back up along a falling particle's velocity one texel at a time so a steep wind
slant cannot step over a wall. The march stops at `FrameUniforms::cover_ceiling`,
the top of the highest grid, so a particle in open air costs a few reads, not 96.

**Surfaces.** `primary.wgsl` applies `apply_surface_weather` to the albedo
and the roughness and metallic pair it writes. Nothing downstream needs to know:
the diffuse light and reflection passes read the changed surface, and the composite the changed
albedo. Porosity is not stored; it is `(1 - metallic) * saturate(roughness *
1.25)`, so plaster, concrete and brick darken to half their albedo when soaked,
plastic a little and metal not at all. Every wet surface moves 85% of the way
towards a roughness of at most 0.2. Puddles are the two-octave value noise of the world's XZ
position over 2 m and 0.6 m cells, thresholded by the puddle fraction, on
exposed faces whose normal is within 45 degrees of up, and take the roughness to
0.06 (`PUDDLE_ROUGHNESS`), not quite a mirror, so a lamp shows in standing
water as a soft blur. Snow covers exposed faces where a mix of a value noise of the world
position and a hash of the voxel's grid coordinates falls under the snow
amount, tops first and sides once the amount passes 0.55, and paints them the
snow colour with roughness 0.85.

**Field particles.** A [particle effect](particles.md#field-effects) in field mode
is drawn from a stateless closed form. One record per emitter, `GpuField`
(672 bytes, pinned by a const assertion), is uploaded per frame into group 1, binding
3, and holds the box, the velocity, the integrated travel, wind drift and sway
phases the CPU keeps per emitter, and the effect's look. Nothing scales with the
particle count on the CPU: no simulation, sort, copy or upload. The `vs_drop`
entry point of `particle_field.wgsl` derives every particle from its index, six
vertices to the quad from the vertex index with the field as the instance.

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
the cover map. `vs_impact` in `particle_field.wgsl` needs no feedback from the particles:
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

**Reflections.** `reflection.wgsl` runs at half resolution in every frame, with or without surface weather. A surface reflects by what it is made of and, more, the flatter it is looked along, by the square of how glossy it is (`reflectivity_of`): wet ground at a distance is a mirror, while grass and dry stone mirror nothing at any angle. A surface rougher than 0.4 (`SHEEN_ROUGHNESS`), a painted pipe or a lamp post, is given no ray: one ray a pixel over so wide a lobe is grain that no history holds once the surface moves across the screen, so it takes the sky a little above the horizon along its mirror direction, fading over a wide band about the horizon into half the ambient light, times the share of the ambient light that reaches it (`blurred_environment`), which has no noise; the traced image fades in over the 0.15 of roughness below that. Where the reflectivity of the representative pixel of a 2x2 block is over 0.03 and the surface is smooth enough the pass traces `world_trace_closest`, the world volume traversal that returns the hit itself, for up to 32 m along the mirror direction turned aside at random by half the roughness (`ROUGH_DEVIATION`), so a rough surface shows a blurred image. A hit is shaded as its palette colour times the light on it: this frame's denoised light for that place where the screen shows it, fading at the edges of the screen into the directional lights a shadow ray finds and half of the ambient light, plus the constant light and the emissive, no brighter than 1.5 exposed units (`REFLECTION_CEILING`) so a lamp found by one ray in many does not sparkle. With fog on, a hit fades toward the fog colour by the closed-form transmittance along the mirror ray, and a far hit fades into the sky, which a miss shows, blended towards the ambient light as the cloud coverage rises, since the screen-space clouds cannot be sampled from another direction. A surface keeps twelve times its roughness, 0.92 at most, of what it mirrored a frame ago: a mirror none, and a surface a little rough, whose rays scatter into grain, already most. The pass writes the radiance and, in `a`, how much of it shows; `shade_surface` upsamples both with the plane and surface weights of the light upsample and mixes the surface colour toward the mirrored one.

**Lightning** is nothing but ambient light: `FrameUniforms::new` adds
`flash * color` to `FrameUniforms::ambient`, which the lighting, the fog colour
and the cloud march all read, and which the sky light volume keeps out of a
cave like the rest of the sky's light.

## Shaders

Sources live in `crates/voxel_render/src/shaders`, written in WGSL and
embedded in the library with `include_str!`, so there is no runtime file
loading and no build-time shader compiler. WGSL has no includes: a pipeline's
shader is the concatenation of shared parts, `frame.wgsl` first, that
`world::shader::module` joins when the pipeline is built, and each file's
header comment names the parts it needs before it. wgpu parses and validates
the joined source with naga when the module is created and translates it to
the backend's own shading language. Compute entry points are named `main`,
except the `gather`, `splat` and `downsample` entry points of
`world_volume.wgsl`; render pipelines name theirs, such as `vs_main` and
`fs_main`.

The world shaders are compiled with
`Device::create_shader_module_trusted` and without the iteration counter wgpu
adds to every loop of a shader it does not trust, which cost the ray walks
close to half their time; bounds checks stay on. Every loop in `shaders/`
therefore has to end by itself: it counts an integer up to a bound read
before it starts, clears one bit of a word a pass, or, in `dof_gather.wgsl`,
walks out to a radius the renderer keeps finite (`MAX_BLUR_RADIUS`). A loop
added to a shader must keep to that, or the backend's compiler is free to
make anything of it.

Groups and bindings are written as `@group(g) @binding(b)` and storage
formats are part of the WGSL type, as in
`texture_storage_2d<rgba16float, write>`; they must match the layouts
`world/layout.rs`, `world/pipelines.rs` and the passes that build their own
create, and wgpu rejects a pipeline whose shader disagrees with its layout.
Two override constants are set when a pipeline is built: `ENCODE_SRGB` in
`tonemap.wgsl` and `DECODE_SRGB` in `debug_lines.wgsl`, both from whether the
target format is sRGB.

The driver compiles the shaders that walk the world, the diffuse light, the
composite, the reflections, the fog light, the cover map, the primary pass and
the sky light update, for the better part of a second each when it has not
kept them from an earlier run. `WorldRenderer::new` therefore builds the frame
buffers, the pipelines and the particle, foliage and water passes side by
side, and `Pipelines::new` each of those pipelines on a thread of its own, so
a first start costs about the slowest of them rather than their sum.

Binding 3 of the diffuse light pass's group 1 is the ray statistics buffer it adds
its shadow and ambient ray and step counts to while `FrameUniforms::profile_rays`
is set, which it is only for frames being [profiled](profiling.md). The
renderer zeroes it at the start of a profiled frame and copies it out with the
frame's timestamps. `trace_steps`, a private variable in `trace.wgsl`, counts
world volume and grid traversal steps for it.

| File | Role |
| --- | --- |
| `frame.wgsl` | `FrameUniforms`, `Light` and `GridRecord`, group 0 declarations, camera ray, face id and grid transform helpers |
| `primary.wgsl` | One box per visible grid from the vertex index, and camera rays into the G-buffer |
| `primary_front.wgsl` | The `fs_front` entry point with the early depth test |
| `foliage.wgsl` | One tapering, leaning box per foliage blade from the vertex index and its instance record, the wind's bend, the stepped colour of the blade and its surface into the G-buffer |
| `water.wgsl` | Water patches as height fields from the vertex index and their columns, tested against the G-buffer depth, into the water surface and flow images |
| `water_shade.wgsl` | The colour of a water surface over a pixel: the traced mirror of the world, absorption and scatter of what lies behind, sun glints, ripples that drift with the flow and foam |
| `light_cluster.wgsl` | Per-tile bounds and the light bitmask |
| `diffuse_light.wgsl` | One shadow ray per light and the ambient rays of each half-resolution pixel, along the smoothed normal, into the direct light and the ambient share |
| `light_sample.wgsl` | Light culling, attenuation and jittered sample direction, and the tile lookup |
| `denoise.wgsl` | The spiral gather over a pixel's surface and the blend with its reprojected, clamped history |
| `composite.wgsl` | Sky, albedo, glass, reflection, fog and particle shading into the full resolution HDR composite |
| `glass_resolve.wgsl` | The glass checkerboard combined into one colour per pixel |
| `reproject.wgsl` | A pixel's unjittered previous position and the depth its history should hold, shared by the next two |
| `disocclusion.wgsl` | The disocclusion mask |
| `taa.wgsl` | Unjittered fetch, velocity-scaled clamp, neighbour-gated disocclusion and accumulation |
| `exposure.wgsl` | The weighted brightness of five patches for auto exposure |
| `post.wgsl` | `PostParams`, the group 2 block of the motion blur and depth of field passes |
| `motion_blur.wgsl` | Per-pixel screen motion from grid and camera reprojection, and the blur along it |
| `dof_focus.wgsl` | The auto focus measure and its easing |
| `dof_prepare.wgsl` | The colour with its signed blur radius |
| `dof_gather.wgsl` | The golden angle spiral gather of the depth of field |
| `bloom_down.wgsl`, `bloom_up.wgsl` | The bloom pyramid: capped extraction of the brightest of four pixels and 2x2 downsampling, then tent-filtered upsampling |
| `bloom_streak.wgsl` | The sideways, colour-fringed streak mixed into the bloom |
| `tonemap.wgsl` | The present rectangle, bloom, the sharp layer, exposure, saturation, colour balance, tone curve, gamma and a dither of half a display step into the target |
| `tonemap_curve.wgsl` | The exponential curve, the ACES fit and its hue-preserving use on the brightest channel, and the sRGB transfer function |
| `debug_lines.wgsl` | Debug line segments as screen-space quads over the tone mapped image |
| `weather.wgsl` | Hashes and noise, and the wetness, puddle and snow response applied to a surface |
| `cover.wgsl` | The cover map lookup and the exposure of a surface |
| `cover_map_pass.wgsl` | One downward ray per texel into the cover map |
| `reflection.wgsl` | Half-resolution mirror rays and the shading of what they hit |
| `particle_field.wgsl` | Stateless field particles and their impacts as quads: place, fade, cover, streak and flake sprites |
| `particle_analytic.wgsl` | Ambient share and forward-scatter lobe of every light, for `analytic` shading |
| `particle_light.wgsl` | Per-particle SH lighting, world shadows and volumetric self-shadowing |
| `particle_draw.wgsl` | One billboard quad per sorted particle; procedural sprites, the cube sprite's ray test, soft fade and shading |
| `particle.wgsl` | Particle records, style constants and the harmonic evaluation |
| `particle_volume.wgsl` | Density volume lookups and smoke transmittance, fine and coarse |
| `fog.wgsl` | Fog extinction, its closed-form optical depth and transmittance, the ambient-lit fog colour, the phase function and noise |
| `fog_light.wgsl` | The light the fog scatters along each half-resolution view ray: one importance-sampled point and one shadow ray per light |
| `fog_denoise.wgsl` | The spiral gather of the fog light over rays of like reach and the blend with its reprojected history |
| `world_volume.wgsl` | Grid voxels into the world id volume, a box of ids gathered from the grids overlapping it, the exact flag of a cell, and one occupancy level, or a box of it, from the one below |
| `voxel_scatter.wgsl` | The packed rows of an upload into the voxel buffer, a stretch of words a thread |
| `trace.wgsl` | `trace_grid` over one grid, skipping empty bricks and blocks, and `trace_grid_bricks`, a brick at a time; `world_trace_any`, `world_trace_any_hit`, `world_trace_closest`, `world_trace_bricks` and `world_trace_first` over the world volume, stopping at its exact cells, and the shadow cell index |
| `sky_light.wgsl` | The sky light volume at group 0, binding 11: cell addressing, the cascade lookups, `sky_light` and the bounce of a surface |
| `sky_update.wgsl` | Traces the rays of the cells of the sky light volume and blends them in |
| `noise.wgsl` | R2 lattice sampler, disc and hemisphere sampling |
| `lighting.wgsl` | Windowed inverse square, spot cone, GGX and lobe widening |
| `sky.wgsl` | Gradient and physical sky, light discs and stars |
| `atmosphere.wgsl` | Atmospheric density, transmittance and single scattering |
| `clouds.wgsl` | Cloud density, height profiles, weather and phase functions |
| `cloud_noise.wgsl` | Tileable shape, detail and weather noise, generated once |
| `cloud_mask.wgsl` | The tiles of the cloud image that show sky |
| `cloud_march.wgsl` | Half-resolution cloud march and lighting, of the cells with sky near them |
| `cloud_resolve.wgsl` | Temporal accumulation of the clouds |
| `cloud_shadow_pass.wgsl` | Cloud shadow map from the brightest sky light |
| `ui.wgsl` | The interface pass: textured quads, glyphs and rounded fills and strokes |

See [Architecture](architecture.md) for where the renderer sits between the
engine and the Rust crate.
