// The per-frame block every world shader reads, and the helpers that turn a
// grid record into transforms. Layout matches `FrameUniforms` in Rust.

struct FrameUniforms {
    view_projection: mat4x4<f32>,
    prev_view_projection: mat4x4<f32>,
    camera_position: vec3<f32>,
    z_near: f32,
    camera_right: vec3<f32>,
    near_half_width: f32,
    camera_up: vec3<f32>,
    near_half_height: f32,
    camera_forward: vec3<f32>,
    orthographic: u32,
    prev_camera_position: vec3<f32>,
    frame_index: u32,
    ambient: vec3<f32>,
    light_count: u32,
    sky_top: vec3<f32>,
    sky_energy: f32,
    sky_horizon: vec3<f32>,
    exposure: f32,
    sky_ground: vec3<f32>,
    tonemapper: u32,
    extent: vec2<u32>,
    grid_count: u32,
    history_limit: u32,
    voxel_size: f32,
    ao_distance: f32,
    ao_rays: u32,
    background_mode: u32,
    background_color: vec3<f32>,
    ao_intensity: f32,
    world_origin: vec3<f32>,
    fallback_base: u32,
    world_dims: vec3<u32>,
    density_base: u32,
    tile_count_x: u32,
    tile_pad: u32,
    index_pad: u32,
    fallback_grid_count: u32,
    volume_origin: vec3<f32>,
    volume_cell: f32,
    volume_dims: vec3<u32>,
    volume_shadows: u32,
    fog_color: vec3<f32>,
    fog_density: f32,
    fog_height: f32,
    fog_falloff: f32,
    fog_anisotropy: f32,
    fog_distance: f32,
    fog_ambient: f32,
    fog_enabled: u32,
    jitter: vec2<f32>,
    shadow_softness: f32,
    taa_history_weight: f32,
    taa_enabled: u32,
    particles_enabled: u32,
    bloom_enabled: u32,
    bloom_threshold: f32,
    bloom_intensity: f32,
    gamma_power: f32,
    sky_model: u32,
    sky_haze: f32,
    star_energy: f32,
    sky_light_count: u32,
    star_rotation_cos: f32,
    star_rotation_sin: f32,
    sky_altitude: f32,
    sky_pad: u32,
    sky_light_direction: array<vec4<f32>, 4>,
    sky_light_radiance: array<vec4<f32>, 4>,
    star_axis: vec3<f32>,
    star_pad: u32,
    clouds_enabled: u32,
    cloud_coverage: f32,
    cloud_density: f32,
    cloud_type: f32,
    cloud_bottom: f32,
    cloud_thickness: f32,
    cloud_erosion: f32,
    cloud_shadow_strength: f32,
    cloud_offset: vec3<f32>,
    cloud_shadow_extent: f32,
    cloud_shadow_origin: vec2<f32>,
    cloud_history_valid: u32,
    cloud_shadow_enabled: u32,
    cloud_shadow_direction: vec3<f32>,
    cloud_pad: u32,
    cloud_motion: vec3<f32>,
    cloud_motion_pad: u32,
    atmosphere_rayleigh: vec3<f32>,
    atmosphere_rayleigh_height: f32,
    atmosphere_ozone: vec3<f32>,
    atmosphere_mie_scattering: f32,
    atmosphere_ground: f32,
    atmosphere_top: f32,
    atmosphere_mie_height: f32,
    atmosphere_mie_extinction: f32,
    atmosphere_mie_g: f32,
    cloud_shape_scale: f32,
    cloud_detail_scale: f32,
    cloud_weather_scale: f32,
    cloud_extinction_scale: f32,
    cloud_forward_g: f32,
    cloud_back_g: f32,
    cloud_back_weight: f32,
    cloud_sun_scale: f32,
    cloud_ambient_scale: f32,
    cloud_look_pad: vec2<u32>,
    weather_wind: vec3<f32>,
    wetness: f32,
    snow_color: vec3<f32>,
    puddles: f32,
    snow_amount: f32,
    covered_wetness: f32,
    cover_extent: f32,
    cover_base: f32,
    cover_origin: vec2<f32>,
    cover_range: f32,
    weather_flags: u32,
    lightning_radiance: vec3<f32>,
    cover_ceiling: f32,
    world_offsets: vec4<u32>,
    world_enabled: u32,
    profile_rays: u32,
    light_words: u32,
    cluster_pad: u32,
    prev_jitter: vec2<f32>,
    fog_history_valid: u32,
    fog_pad: u32,
    water_absorption: vec3<f32>,
    water_ripples: f32,
    water_scatter: vec3<f32>,
    water_foam: f32,
    sky_base: array<vec4<i32>, 3>,
    sky_cell: f32,
    sky_cascades: u32,
    sky_light_pad: vec2<u32>,
    color_balance: vec3<f32>,
    saturation: f32,
}

struct Light {
    position: vec3<f32>,
    kind: u32,
    direction: vec3<f32>,
    range: f32,
    radiance: vec3<f32>,
    inv_range_sq: f32,
    spot_scale: f32,
    spot_offset: f32,
    source_radius: f32,
    flags: u32,
}

struct GridRecord {
    origin: vec3<f32>,
    voxel_word_offset: u32,
    dims: vec3<u32>,
    palette_offset: u32,
    basis_x: vec3<f32>,
    inverse_x: f32,
    basis_y: vec3<f32>,
    inverse_y: f32,
    basis_z: vec3<f32>,
    inverse_z: f32,
    dissolve: u32,
}

@group(0) @binding(0)
var<uniform> frame: FrameUniforms;
@group(0) @binding(1)
var<storage, read> lights: array<Light>;
@group(0) @binding(2)
var<storage, read> grids: array<GridRecord>;
@group(0) @binding(3)
var<storage, read> voxels: array<u32>;
@group(0) @binding(4)
var<storage, read> palettes: array<vec4<f32>>;
@group(0) @binding(5)
var<storage, read> aux_words: array<u32>;

@group(0) @binding(6)
var cloud_shadow_map: texture_2d<f32>;
@group(0) @binding(7)
var cover_map: texture_2d<f32>;

const KIND_DIRECTIONAL: u32 = 0u;
const KIND_POINT: u32 = 1u;
const KIND_SPOT: u32 = 2u;
const FLAG_SHADOW: u32 = 1u;
const FLAG_LIGHTS_SCENE: u32 = 2u;
const FLAG_IN_SKY: u32 = 4u;
const FLAG_CLOUD_SHADOW: u32 = 8u;
const CLOUD_SHADOW_SIZE: u32 = 256u;
const CLOUD_SCALE: u32 = 2u;
const WEATHER_FLAG_SURFACE: u32 = 1u;
const WEATHER_FLAG_SHARP: u32 = 2u;
const WEATHER_FLAG_COVER: u32 = 4u;
const BACKGROUND_SKY: u32 = 1u;
const SKY_MODEL_PHYSICAL: u32 = 1u;
const PALETTE_ENTRY_VEC4S: u32 = 2u;
const NO_GRID: u32 = 0xFFFFFFFFu;
const FALLBACK_HEADER_WORDS: u32 = 8u;
const FALLBACK_NEAR_WORD: u32 = 7u;
const TONEMAPPER_ACES: u32 = 1u;
const TONEMAPPER_EXPONENTIAL: u32 = 2u;
const FADE_LEVELS: u32 = 256u;
const DISSOLVE_LEVEL_MASK: u32 = 0x1FFu;
const DISSOLVE_COMPLEMENT: u32 = 0x10000u;
const DISSOLVE_NO_CAST: u32 = 0x20000u;
const WORLD_CELL_EXACT: u32 = 0x80000000u;
const WORLD_CELL_OPAQUE: u32 = 0x40000000u;
const WORLD_CELL_ID_MASK: u32 = 0x3FFFFFFFu;
// Cells from its origin within which a ray that asks only whether anything is
// in the way still walks the grid of an inexact cell, and beyond which an
// opaque cell stops it.
const WORLD_NEAR_CELLS: f32 = 2.0;
const PI: f32 = 3.14159265358979;

fn face_normal(face: u32) -> vec3<f32> {
    var normal = vec3<f32>(0.0);
    normal[face >> 1u] = select(-1.0, 1.0, (face & 1u) == 0u);
    return normal;
}

fn grid_to_world(rec: GridRecord, v: vec3<f32>) -> vec3<f32> {
    return rec.basis_x * v.x + rec.basis_y * v.y + rec.basis_z * v.z;
}

fn world_to_grid(rec: GridRecord, v: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(
            dot(rec.basis_x, v) * rec.inverse_x,
            dot(rec.basis_y, v) * rec.inverse_y,
            dot(rec.basis_z, v) * rec.inverse_z,
        );
}

fn grid_to_world_normal(rec: GridRecord, n: vec3<f32>) -> vec3<f32> {
    return normalize(
            rec.basis_x * rec.inverse_x * n.x + rec.basis_y * rec.inverse_y * n.y
            + rec.basis_z * rec.inverse_z * n.z,
        );
}

fn palette_color(palette_offset: u32, material: u32) -> vec4<f32> {
    return palettes[(palette_offset + material) * PALETTE_ENTRY_VEC4S];
}

fn palette_surface(palette_offset: u32, material: u32) -> vec4<f32> {
    return palettes[(palette_offset + material) * PALETTE_ENTRY_VEC4S + 1u];
}

const SURFACE_GLASS: u32 = 8u;

fn encode_surface(grid: u32, face: u32, glass: bool) -> u32 {
    return grid * 16u + select(0u, SURFACE_GLASS, glass) + face;
}

fn surface_face(surface: u32) -> u32 {
    return surface & 7u;
}

fn surface_grid(surface: u32) -> u32 {
    return surface >> 4u;
}

fn surface_is_glass(surface: u32) -> bool {
    return (surface & SURFACE_GLASS) != 0u;
}

// Whether the primary ray of `px` stops at glass: one pixel of each
// checkerboard pair sees the glass surface and the other what lies behind it.
fn glass_sample(px: vec2<i32>) -> bool {
    return ((px.x + px.y) & 1) == 1;
}

// The dither level of `px`, in `[0, FADE_LEVELS)`: interleaved gradient
// noise, the same every frame.
fn dither_level(px: vec2<i32>) -> u32 {
    let noise = fract(52.9829189 * fract(0.06711056 * f32(px.x) + 0.00583715 * f32(px.y)));
    return min(u32(noise * f32(FADE_LEVELS)), FADE_LEVELS - 1u);
}

// Whether a grid's fade leaves it out of the primary pass at `px`. A grid
// missing from `n` levels is drawn on the levels below `FADE_LEVELS - n`, and
// a complementary one on the levels from `n` up, so two grids whose drawn
// levels add up to `FADE_LEVELS` or more leave no pixel to neither.
fn grid_dissolved(dissolve: u32, px: vec2<i32>) -> bool {
    let missing = dissolve & DISSOLVE_LEVEL_MASK;
    if missing == 0u {
        return false;
    }
    let level = dither_level(px);
    if (dissolve & DISSOLVE_COMPLEMENT) != 0u {
        return level < missing;
    }
    return level + missing >= FADE_LEVELS;
}

// Whether secondary rays and the world volume count a grid as there.
fn grid_casts(dissolve: u32) -> bool {
    return (dissolve & DISSOLVE_NO_CAST) == 0u;
}

fn previous_position(position: vec3<f32>, surface: u32) -> vec3<f32> {
    let index = surface_grid(surface);
    let current = grids[index];
    let previous = grids[frame.grid_count + index];
    let local = world_to_grid(current, position - current.origin);
    return previous.origin + grid_to_world(previous, local);
}

fn surface_normal(surface: u32) -> vec3<f32> {
    return grid_to_world_normal(grids[surface_grid(surface)], face_normal(surface_face(surface)));
}

// Whether two surfaces lie the same way: the same face of one grid, or faces
// of two grids whose world normals agree. Glass lies only with glass, which
// keeps the two halves of its checkerboard apart.
fn surfaces_aligned(surface: u32, normal: vec3<f32>, other: u32) -> bool {
    if other == surface {
        return true;
    }
    if surface_is_glass(other) != surface_is_glass(surface)
        || surface_grid(other) >= frame.grid_count {
        return false;
    }
    return dot(surface_normal(other), normal) > 0.9;
}

// Whether a tap on `tap_surface` at `tap_position` may share its lighting
// with a point on `surface` at `position` whose world normal is `normal`: a
// surface that lies the same way within half a voxel of its plane. Grids that
// adjoin and the fragments of a broken one so filter as the one surface they
// look like, and two faces of one grid that lie the same way at different
// depths, as a wall and the curtain behind its window, keep their own light.
fn shares_surface(
    surface: u32,
    normal: vec3<f32>,
    position: vec3<f32>,
    tap_surface: u32,
    tap_position: vec3<f32>,
) -> bool {
    return surfaces_aligned(surface, normal, tap_surface)
        && abs(dot(tap_position - position, normal)) < 0.5 * frame.voxel_size;
}

fn cloud_shadow_at(position: vec3<f32>) -> f32 {
    let towards = frame.cloud_shadow_direction;
    let ground = position - towards * (position.y / max(towards.y, 0.05));
    let texel =
        (ground.xz - frame.cloud_shadow_origin) / frame.cloud_shadow_extent * f32(CLOUD_SHADOW_SIZE)
        - 0.5;
    let base = vec2<i32>(floor(texel));
    let f = texel - vec2<f32>(base);
    let last = vec2<i32>(i32(CLOUD_SHADOW_SIZE) - 1);
    let a = textureLoad(cloud_shadow_map, clamp(base, vec2<i32>(0), last), 0).x;
    let b = textureLoad(cloud_shadow_map, clamp(base + vec2<i32>(1, 0), vec2<i32>(0), last), 0).x;
    let c = textureLoad(cloud_shadow_map, clamp(base + vec2<i32>(0, 1), vec2<i32>(0), last), 0).x;
    let d = textureLoad(cloud_shadow_map, clamp(base + vec2<i32>(1, 1), vec2<i32>(0), last), 0).x;
    return mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
}

fn visibility_extent() -> vec2<u32> {
    return (frame.extent + 1u) / 2u;
}

fn representative_pixel(visibility_pixel: vec2<i32>) -> vec2<i32> {
    return visibility_pixel * 2;
}
struct Ray {
    origin: vec3<f32>,
    direction: vec3<f32>,
}

// The camera ray through `ndc`, with x to the right and y up, undoing the
// projection jitter.
fn camera_ray(ndc_in: vec2<f32>) -> Ray {
    let ndc = ndc_in - vec2<f32>(frame.jitter.x, -frame.jitter.y);
    let offset = frame.camera_right * (ndc.x * frame.near_half_width)
        + frame.camera_up * (ndc.y * frame.near_half_height);
    var ray: Ray;
    if frame.orthographic != 0u {
        ray.origin = frame.camera_position + offset;
        ray.direction = frame.camera_forward;
    } else {
        ray.origin = frame.camera_position;
        ray.direction = normalize(frame.camera_forward * frame.z_near + offset);
    }
    return ray;
}

// The camera ray through the centre of the pixel `px`.
fn pixel_ray(px: vec2<i32>) -> Ray {
    let ndc = (vec2<f32>(px) + 0.5) / vec2<f32>(frame.extent) * 2.0 - 1.0;
    return camera_ray(vec2<f32>(ndc.x, -ndc.y));
}

fn luminance(color: vec3<f32>) -> f32 {
    return dot(color, vec3<f32>(0.2126, 0.7152, 0.0722));
}

const COVER_MAP_SIZE: u32 = 256u;
const NO_COVER_HEIGHT: f32 = -1.0e4;
