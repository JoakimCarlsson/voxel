// Stateless particle fields (rain, snow, dust) and the splashes where they
// land, expanded from the vertex index. Needs frame.wgsl, cover.wgsl, fog.wgsl,
// light_sample.wgsl, particle.wgsl and particle_analytic.wgsl.

struct ParticleField {
    center: vec3<f32>,
    seed: u32,
    extents: vec3<f32>,
    count: u32,
    velocity: vec3<f32>,
    speed_random: f32,
    travel: vec3<f32>,
    size_random: f32,
    drift: vec3<f32>,
    size: f32,
    wind: vec3<f32>,
    stretch: f32,
    sway: vec3<f32>,
    alpha: f32,
    color: vec3<f32>,
    energy: f32,
    phase: vec3<f32>,
    twinkle: f32,
    edge_fade: f32,
    near_start: f32,
    near_end: f32,
    minimum_pixels: f32,
    sprite: u32,
    billboard: u32,
    flags: u32,
    emission: f32,
    ambient_share: f32,
    anisotropy: f32,
    scatter_floor: f32,
    clock: f32,
    impact_count: u32,
    impact_lifetime: f32,
    impact_size: f32,
    impact_scale_minimum: f32,
    impact_scale_maximum: f32,
    impact_sprite: u32,
    impact_billboard: u32,
    impact_flags: u32,
    impact_energy: f32,
    impact_emission: f32,
    impact_ambient_share: f32,
    impact_anisotropy: f32,
    impact_scatter_floor: f32,
    pad0: f32,
    pad1: f32,
    pad2: f32,
    palette: array<vec4<f32>, 16>,
    impact_color: array<vec4<f32>, 8>,
    impact_scale: array<vec4<f32>, 2>,
}

@group(1) @binding(3) var<storage, read> particle_fields: array<ParticleField>;

const FIELD_RAMP_SAMPLES: u32 = 16u;
const IMPACT_SAMPLES: u32 = 8u;
const FIELD_CLOCK_WRAP: f32 = 4096.0;
const FIELD_SPEED_STEPS: f32 = 1024.0;
const FIELD_TWO_PI: f32 = 6.28318530718;
const IMPACT_DUTY: f32 = 0.25;
const IMPACT_LIFT: f32 = 0.01;

const FIELD_FLAG_ADDITIVE: u32 = 1u;
const FIELD_FLAG_COVER_STOP: u32 = 2u;
const FIELD_FLAG_ANALYTIC: u32 = 4u;

const SHAPE_SOFT: u32 = 0u;
const SHAPE_DISC: u32 = 1u;
const SHAPE_STREAK: u32 = 2u;
const SHAPE_RING: u32 = 3u;
const SHAPE_ADDITIVE_BIT: u32 = 256u;

const SALT_POSITION: u32 = 1u;
const SALT_SPEED: u32 = 4u;
const SALT_SIZE: u32 = 5u;
const SALT_SWAY: u32 = 6u;
const SALT_TWINKLE: u32 = 7u;
const SALT_COLOR: u32 = 8u;
const SALT_PERIOD: u32 = 16u;
const SALT_PHASE: u32 = 17u;
const SALT_SITE: u32 = 18u;
const SALT_SCALE: u32 = 22u;
const SALT_ANGLE: u32 = 23u;

const FOG_SAMPLES: u32 = 4u;

struct FieldVertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) shade: vec4<f32>,
    @location(2) @interpolate(flat) shape: u32,
}

fn field_culled() -> FieldVertexOut {
    var output: FieldVertexOut;
    output.position = vec4<f32>(2.0, 2.0, 2.0, 1.0);
    output.uv = vec2<f32>(0.0);
    output.shade = vec4<f32>(0.0);
    output.shape = 0u;
    return output;
}

fn field_unit(seed: u32, index: u32, salt: u32) -> f32 {
    let mixed = index * 0x9e3779b1u + salt * 0x85ebca6bu + seed * 0x27d4eb2fu;
    return f32(particle_hash(mixed) >> 8u) / 16777216.0;
}

fn field_unit3(seed: u32, index: u32, salt: u32) -> vec3<f32> {
    return vec3<f32>(field_unit(seed, index, salt), field_unit(seed, index, salt + 1u), field_unit(seed, index, salt + 2u));
}

fn field_edge_fade(field: ParticleField, offset: vec3<f32>) -> f32 {
    let reach = abs(offset) / (field.extents * 0.5);
    return 1.0 - smoothstep(1.0 - field.edge_fade, 1.0, max(reach.x, max(reach.y, reach.z)));
}

fn field_near_fade(field: ParticleField, distance: f32) -> f32 {
    return smoothstep(field.near_start, field.near_end, distance);
}

fn field_wrap(path: vec3<f32>, center: vec3<f32>, box_size: vec3<f32>) -> vec3<f32> {
    return path + box_size * round((center - path) / box_size);
}

fn field_pixels_per_world(w: f32) -> f32 {
    return abs(frame.view_projection[1][1]) / w * f32(frame.extent.y) * 0.5;
}

fn field_fog_transmittance(world: vec3<f32>) -> f32 {
    if (frame.fog_enabled == 0u || frame.fog_density <= 0.0) {
        return 1.0;
    }
    var optical_depth = 0.0;
    for (var index = 0u; index < FOG_SAMPLES; index++) {
        let t = (f32(index) + 0.5) / f32(FOG_SAMPLES);
        optical_depth += fog_sigma(mix(frame.camera_position, world, vec3<f32>(t)));
    }
    return exp(-optical_depth * length(world - frame.camera_position) / f32(FOG_SAMPLES));
}

// Whether anything in the cover map lies on the path a falling particle took
// to reach `position`, found by marching back up along its velocity one cover
// texel at a time so a steep wind slant cannot step over a wall.
fn cover_blocks_path(position: vec3<f32>, velocity: vec3<f32>) -> bool {
    let speed = length(velocity);
    let upwind = select(vec3<f32>(0.0, 1.0, 0.0), -velocity / speed, speed > 1e-4);
    let texel = frame.cover_extent / f32(COVER_MAP_SIZE);
    for (var index = 0u; index < COVER_PATH_STEPS; index++) {
        let probe = position + upwind * (texel * f32(index));
        if (probe.y > frame.cover_ceiling) {
            break;
        }
        if (probe.y < cover_height(probe.xz) - COVER_TOLERANCE) {
            return true;
        }
    }
    return false;
}

fn palette_sample(field: ParticleField, unit: f32) -> vec4<f32> {
    let scaled = unit * f32(FIELD_RAMP_SAMPLES - 1u);
    let lower = min(u32(scaled), FIELD_RAMP_SAMPLES - 2u);
    return mix(field.palette[lower], field.palette[lower + 1u], scaled - f32(lower));
}

@vertex
fn vs_drop(@builtin(vertex_index) vertex_index: u32, @builtin(instance_index) field_index: u32) -> FieldVertexOut {
    let field = particle_fields[field_index];
    let id = vertex_index / 6u;
    let corner = QUAD_CORNERS[vertex_index % 6u];

    let unit = field_unit3(field.seed, id, SALT_POSITION);
    let speed = round((1.0 + field.speed_random * (2.0 * field_unit(field.seed, id, SALT_SPEED) - 1.0)) * FIELD_SPEED_STEPS) / FIELD_SPEED_STEPS;
    let phases = field_unit3(field.seed, id, SALT_SWAY) * FIELD_TWO_PI;
    let sway = vec3<f32>(
        field.sway.x * sin(field.phase.x + phases.x),
        field.sway.y * sin(2.0 * field.phase.x + phases.y),
        field.sway.z * cos(field.phase.y + phases.z),
    );
    let path = unit * field.extents + field.travel * speed + field.drift + sway;
    let world = field_wrap(path, field.center, field.extents);
    let velocity = field.velocity * speed + field.wind;
    if ((field.flags & FIELD_FLAG_COVER_STOP) != 0u && cover_blocks_path(world, velocity)) {
        return field_culled();
    }

    let offset = world - field.center;
    let to_camera = world - frame.camera_position;
    let camera_distance = length(to_camera);
    var fade = field_edge_fade(field, offset) * field_near_fade(field, camera_distance);
    fade *= mix(1.0, 0.5 + 0.5 * sin(field.phase.z + field_unit(field.seed, id, SALT_TWINKLE) * FIELD_TWO_PI), field.twinkle);
    if (fade <= 0.0) {
        return field_culled();
    }

    let tail = world - velocity * field.stretch;
    let head_clip = frame.view_projection * vec4<f32>(world, 1.0);
    let tail_clip = frame.view_projection * vec4<f32>(tail, 1.0);
    if (head_clip.w < 0.1 || tail_clip.w < 0.1) {
        return field_culled();
    }
    let head = head_clip.xy / head_clip.w;
    let back = tail_clip.xy / tail_clip.w;
    let half_extent = vec2<f32>(frame.extent) * 0.5;
    let span = (head - back) * half_extent;
    let span_length = length(span);
    let axis = select(vec2<f32>(0.0, 1.0), span / span_length, span_length > 1e-3);
    let side = vec2<f32>(-axis.y, axis.x);
    let size = field.size * (1.0 + field.size_random * (2.0 * field_unit(field.seed, id, SALT_SIZE) - 1.0));
    let width_pixels = size * field_pixels_per_world(head_clip.w);
    let drawn_width = max(width_pixels, field.minimum_pixels);
    var coverage = 1.0;
    if (field.minimum_pixels > 0.0) {
        coverage = saturate(width_pixels / field.minimum_pixels);
    }
    let t = corner.y * 0.5 + 0.5;
    let centre = mix(back, head, t);
    let pixel_offset = side * (corner.x * drawn_width * 0.5) + axis * (corner.y * drawn_width * 0.5);

    let ramp = palette_sample(field, field_unit(field.seed, id, SALT_COLOR));
    var radiance = field.color * ramp.rgb;
    if ((field.flags & FIELD_FLAG_ANALYTIC) != 0u) {
        let lit = particle_analytic_radiance(world, to_camera / camera_distance, field.ambient_share, field.anisotropy, field.scatter_floor);
        radiance *= lit + field.emission;
    }
    radiance *= field.energy;

    var output: FieldVertexOut;
    let depth = mix(tail_clip.z / tail_clip.w, head_clip.z / head_clip.w, t);
    output.position = vec4<f32>(centre + pixel_offset / half_extent, depth, 1.0);
    output.uv = corner;
    output.shape = field.sprite | select(0u, SHAPE_ADDITIVE_BIT, (field.flags & FIELD_FLAG_ADDITIVE) != 0u);
    output.shade = vec4<f32>(radiance, field.alpha * ramp.a * fade * coverage * field_fog_transmittance(world));
    return output;
}

@vertex
fn vs_impact(@builtin(vertex_index) vertex_index: u32, @builtin(instance_index) field_index: u32) -> FieldVertexOut {
    let field = particle_fields[field_index];
    let id = vertex_index / 6u;
    let corner = QUAD_CORNERS[vertex_index % 6u];

    let period = (field.impact_lifetime / IMPACT_DUTY) * (0.75 + 0.5 * field_unit(field.seed, id, SALT_PERIOD));
    let cycles = max(round(FIELD_CLOCK_WRAP / period), 1.0);
    let duty = min(field.impact_lifetime * cycles / FIELD_CLOCK_WRAP, 1.0);
    let turns = (field.clock / FIELD_CLOCK_WRAP) * cycles + field_unit(field.seed, id, SALT_PHASE);
    let whole = floor(turns);
    let within = turns - whole;
    if (within >= duty) {
        return field_culled();
    }
    let cycle = u32(whole % cycles);
    let site = id ^ (cycle * 0x632be5abu);
    let unit = field_unit3(field.seed, site, SALT_SITE);
    let lattice_xz = vec2<f32>(unit.x * field.extents.x, unit.z * field.extents.z);
    let xz = lattice_xz + field.extents.xz * round((field.center.xz - lattice_xz) / field.extents.xz);
    let ground = cover_height(xz);
    if (ground <= NO_COVER_HEIGHT) {
        return field_culled();
    }
    let world = vec3<f32>(xz.x, ground + IMPACT_LIFT, xz.y);
    let offset = world - field.center;
    let to_camera = world - frame.camera_position;
    let camera_distance = length(to_camera);
    let fade = field_edge_fade(field, offset) * field_near_fade(field, camera_distance);
    if (fade <= 0.0) {
        return field_culled();
    }

    let progress = within / duty;
    let scaled = progress * f32(IMPACT_SAMPLES - 1u);
    let lower = min(u32(scaled), IMPACT_SAMPLES - 2u);
    let blend = scaled - f32(lower);
    let color = mix(field.impact_color[lower], field.impact_color[lower + 1u], blend);
    let scale_a = field.impact_scale[lower / 4u][lower % 4u];
    let scale_b = field.impact_scale[(lower + 1u) / 4u][(lower + 1u) % 4u];
    let size = field.impact_size
        * mix(field.impact_scale_minimum, field.impact_scale_maximum, field_unit(field.seed, site, SALT_SCALE))
        * mix(scale_a, scale_b, blend);
    if (size <= 0.0) {
        return field_culled();
    }
    var right = frame.camera_right;
    var up = frame.camera_up;
    if (field.impact_billboard == BILLBOARD_HORIZONTAL) {
        let angle = field_unit(field.seed, site, SALT_ANGLE) * FIELD_TWO_PI;
        right = vec3<f32>(cos(angle), 0.0, sin(angle));
        up = vec3<f32>(-sin(angle), 0.0, cos(angle));
    }
    let corner_world = world + (right * corner.x + up * corner.y) * (size * 0.5);

    var radiance = color.rgb;
    if ((field.impact_flags & FIELD_FLAG_ANALYTIC) != 0u) {
        let lit = particle_analytic_radiance(
            world, to_camera / camera_distance, field.impact_ambient_share, field.impact_anisotropy, field.impact_scatter_floor);
        radiance *= lit + field.impact_emission;
    }
    radiance *= field.impact_energy;

    var output: FieldVertexOut;
    output.position = frame.view_projection * vec4<f32>(corner_world, 1.0);
    output.uv = corner;
    output.shape = field.impact_sprite | select(0u, SHAPE_ADDITIVE_BIT, (field.impact_flags & FIELD_FLAG_ADDITIVE) != 0u);
    output.shade = vec4<f32>(radiance, color.a * fade * field_fog_transmittance(world));
    return output;
}

const RING_RADIUS: f32 = 0.72;
const RING_WIDTH: f32 = 0.22;

fn shape_alpha(uv: vec2<f32>, shape: u32, radius_width: f32) -> f32 {
    let r2 = dot(uv, uv);
    if (shape == SHAPE_STREAK) {
        let across = 1.0 - uv.x * uv.x;
        let along = saturate((uv.y + 1.0) * 0.5);
        return across * along * along;
    }
    if (shape == SHAPE_DISC) {
        let r = sqrt(r2);
        return saturate((1.0 - r) / max(radius_width * 1.5, 1e-4));
    }
    if (shape == SHAPE_RING) {
        let r = sqrt(r2);
        let band = saturate(1.0 - abs(r - RING_RADIUS) / RING_WIDTH);
        return band * band * (3.0 - 2.0 * band) * saturate((1.0 - r) * 8.0);
    }
    let falloff = saturate(1.0 - r2);
    return falloff * falloff;
}

@fragment
fn fs_field(input: FieldVertexOut) -> @location(0) vec4<f32> {
    let additive = (input.shape & SHAPE_ADDITIVE_BIT) != 0u;
    let radius_width = fwidth(length(input.uv));
    let alpha = saturate(input.shade.a * shape_alpha(input.uv, input.shape & 255u, radius_width));
    return vec4<f32>(input.shade.rgb * alpha, select(alpha, 0.0, additive));
}
