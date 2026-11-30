// Simulated particles: each is expanded into a quad from the vertex index and
// shaded from its harmonic lighting. Needs frame.wgsl, light_sample.wgsl,
// particle.wgsl and particle_analytic.wgsl.

@group(1) @binding(0) var<storage, read> particles: array<Particle>;
@group(1) @binding(1) var<storage, read> particle_styles: array<ParticleStyle>;
@group(1) @binding(2) var<storage, read> particle_lighting: array<ParticleLighting>;
@group(1) @binding(4) var gbuffer_position: texture_2d<f32>;

struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) world: vec3<f32>,
    @location(2) @interpolate(flat) index: u32,
    @location(3) @interpolate(flat) right: vec3<f32>,
    @location(4) @interpolate(flat) up: vec3<f32>,
    @location(5) extent: vec2<f32>,
    @location(6) @interpolate(flat) radiance: vec3<f32>,
}

@vertex
fn vs_main(@builtin(vertex_index) vertex_index: u32) -> VertexOut {
    let index = vertex_index / 6u;
    let corner = QUAD_CORNERS[vertex_index % 6u];
    let particle = particles[index];
    let style = particle_styles[particle.style];
    let view = particle_view_direction(particle.position);
    let c = cos(particle.angle);
    let s = sin(particle.angle);

    var right = frame.camera_right * c + frame.camera_up * s;
    var up = frame.camera_up * c - frame.camera_right * s;
    var half_width = particle.size * 0.5;
    var half_height = half_width;
    if (style.billboard == BILLBOARD_VELOCITY) {
        let flat_velocity = particle.velocity - view * dot(particle.velocity, view);
        let speed = length(flat_velocity);
        if (speed > 1e-4) {
            up = flat_velocity / speed;
            right = normalize(cross(up, view));
            half_height += 0.5 * length(particle.velocity) * style.velocity_stretch;
        }
    } else if (style.billboard == BILLBOARD_HORIZONTAL) {
        right = vec3<f32>(c, 0.0, s);
        up = vec3<f32>(-s, 0.0, c);
    }
    if (style.sprite == SPRITE_CUBE) {
        right = frame.camera_right;
        up = frame.camera_up;
        half_width = particle.size * CUBE_QUAD_SCALE;
        half_height = half_width;
    }

    var output: VertexOut;
    output.world = particle.position + right * (corner.x * half_width) + up * (corner.y * half_height);
    output.position = frame.view_projection * vec4<f32>(output.world, 1.0);
    output.uv = corner;
    output.index = index;
    output.right = right;
    output.up = up;
    output.extent = vec2<f32>(half_width, half_height);
    output.radiance = vec3<f32>(0.0);
    if (style.shading == SHADING_ANALYTIC) {
        output.radiance = particle_analytic_radiance(
            particle.position, -view, style.ambient_share * particle_lighting[index].red.x,
            style.anisotropy, style.scatter_floor);
    }
    return output;
}

const MINIMUM_ALPHA: f32 = 1.0 / 512.0;
const VOLUMETRIC_GAIN: f32 = 2.0;
const SMOKE_EROSION: f32 = 0.3;
const SMOKE_CONTRAST: f32 = 2.2;

fn lattice(cell: vec3<i32>, salt: u32) -> f32 {
    let hashed = particle_hash(u32(cell.x) * 73856093u ^ u32(cell.y) * 19349663u ^ u32(cell.z) * 83492791u ^ particle_hash(salt));
    return f32(hashed >> 8u) / 16777216.0;
}

fn value_noise(p: vec3<f32>, salt: u32) -> f32 {
    let cell = floor(p);
    let f = p - cell;
    let u = f * f * (3.0 - 2.0 * f);
    let base = vec3<i32>(cell);
    let x00 = mix(lattice(base, salt), lattice(base + vec3<i32>(1, 0, 0), salt), u.x);
    let x10 = mix(lattice(base + vec3<i32>(0, 1, 0), salt), lattice(base + vec3<i32>(1, 1, 0), salt), u.x);
    let x01 = mix(lattice(base + vec3<i32>(0, 0, 1), salt), lattice(base + vec3<i32>(1, 0, 1), salt), u.x);
    let x11 = mix(lattice(base + vec3<i32>(0, 1, 1), salt), lattice(base + vec3<i32>(1, 1, 1), salt), u.x);
    return mix(mix(x00, x10, u.y), mix(x01, x11, u.y), u.z);
}

fn smoke_noise(uv: vec2<f32>, seed: u32, age: f32) -> f32 {
    let offset = vec3<f32>(particle_unit(seed, 11u), particle_unit(seed, 12u), particle_unit(seed, 13u)) * 64.0;
    var p = vec3<f32>(uv * 1.6, age * 0.9) + offset;
    var sum = 0.0;
    var amplitude = 0.5;
    for (var octave = 0u; octave < 4u; octave++) {
        sum += value_noise(p, seed + octave) * amplitude;
        p = p * 2.03 + vec3<f32>(1.7, 9.2, 3.1);
        amplitude *= 0.5;
    }
    return sum / 0.9375;
}

// Noise for flames at a point of the world: four octaves, warped by a slower
// noise so that it folds and curls, rising and boiling with the age of the
// particle.
fn flame_noise(world: vec3<f32>, age: f32) -> f32 {
    let drift = vec3<f32>(0.0, -age * 1.4, age * 0.35);
    var p = world * 0.85 + drift;
    let warp = vec3<f32>(
        value_noise(p * 0.6 + vec3<f32>(11.3, 0.0, age * 0.5), 5u),
        value_noise(p * 0.6 + vec3<f32>(0.0, 37.1, age * 0.5), 6u),
        value_noise(p * 0.6 + vec3<f32>(71.7, age * 0.5, 0.0), 7u),
    ) - 0.5;
    p += warp * 1.6;
    var sum = 0.0;
    var amplitude = 0.5;
    for (var octave = 0u; octave < 4u; octave++) {
        sum += value_noise(p, 9u + octave) * amplitude;
        p = p * 2.11 + vec3<f32>(3.1, 1.7, 9.2);
        amplitude *= 0.5;
    }
    return sum / 0.9375;
}

// A broader, cheaper noise at a point of the world for the heat of a fire:
// three octaves that rise with the age of the particle.
fn flame_veins(world: vec3<f32>, age: f32) -> f32 {
    var p = world * 0.85 + vec3<f32>(0.0, -age * 1.4, age * 0.35);
    var sum = 0.0;
    var amplitude = 0.5;
    for (var octave = 0u; octave < 3u; octave++) {
        sum += value_noise(p, 17u + octave) * amplitude;
        p = p * 2.11 + vec3<f32>(3.1, 1.7, 9.2);
        amplitude *= 0.5;
    }
    return sum / 0.875;
}

// The glow of something burning at a heat from zero, soot, to one, white
// hot, as radiance before exposure.
fn flame_glow(heat: f32) -> vec3<f32> {
    let soot = vec3<f32>(0.012, 0.01, 0.009);
    let red = vec3<f32>(0.5, 0.035, 0.0);
    let orange = vec3<f32>(2.4, 0.55, 0.03);
    let yellow = vec3<f32>(5.5, 2.7, 0.45);
    let white = vec3<f32>(9.0, 7.0, 3.6);
    if (heat < 0.28) {
        return mix(soot, red, smoothstep(0.1, 0.28, heat));
    }
    if (heat < 0.52) {
        return mix(red, orange, (heat - 0.28) / 0.24);
    }
    if (heat < 0.78) {
        return mix(orange, yellow, (heat - 0.52) / 0.26);
    }
    return mix(yellow, white, saturate((heat - 0.78) / 0.22));
}

struct CubeHit {
    hit: bool,
    normal: vec3<f32>,
    point: vec3<f32>,
}

fn cube_hit(particle: Particle, world: vec3<f32>) -> CubeHit {
    let rotation = particle_rotation(particle.seed, particle.angle);
    var origin: vec3<f32>;
    var direction: vec3<f32>;
    if (frame.orthographic != 0u) {
        direction = frame.camera_forward;
        origin = world - direction * (particle.size * 4.0);
    } else {
        origin = frame.camera_position;
        direction = normalize(world - frame.camera_position);
    }
    let o = transpose(rotation) * (origin - particle.position);
    let d = transpose(rotation) * direction;
    let half_size = particle.size * 0.5;
    let dir = nonzero_direction(d);
    let t0 = (-half_size - o) / dir;
    let t1 = (half_size - o) / dir;
    let near_t = min(t0, t1);
    let far_t = max(t0, t1);
    let t_enter = max(max(near_t.x, near_t.y), near_t.z);
    let t_exit = min(min(far_t.x, far_t.y), far_t.z);
    var result = CubeHit(false, vec3<f32>(0.0, 0.0, 1.0), world);
    if (t_enter > t_exit || t_exit <= 0.0) {
        return result;
    }
    var local_normal: vec3<f32>;
    if (near_t.x >= near_t.y && near_t.x >= near_t.z) {
        local_normal = vec3<f32>(-sign(dir.x), 0.0, 0.0);
    } else if (near_t.y >= near_t.z) {
        local_normal = vec3<f32>(0.0, -sign(dir.y), 0.0);
    } else {
        local_normal = vec3<f32>(0.0, 0.0, -sign(dir.z));
    }
    result.hit = true;
    result.normal = rotation * local_normal;
    result.point = origin + direction * max(t_enter, 0.0);
    return result;
}

@fragment
fn fs_main(input: VertexOut) -> @location(0) vec4<f32> {
    let particle = particles[input.index];
    let style = particle_styles[particle.style];
    let uv = input.uv;
    let r2 = dot(uv, uv);
    let view = particle_view_direction(input.world);
    let radius_width = fwidth(sqrt(r2));
    var surface = input.world;
    var alpha = 1.0;
    var heat = vec3<f32>(1.0);
    var normal = normalize(input.right * uv.x + input.up * uv.y + view * sqrt(max(1.0 - r2, 0.0)));

    if (style.sprite == SPRITE_CUBE) {
        let cube = cube_hit(particle, input.world);
        if (!cube.hit) {
            discard;
        }
        normal = cube.normal;
        surface = cube.point;
    } else if (style.sprite == SPRITE_DISC) {
        let r = sqrt(r2);
        let edge = max(radius_width * 1.5, 1e-4);
        alpha = saturate((1.0 - r) / edge);
    } else if (style.sprite == SPRITE_STREAK) {
        let along = saturate((uv.y + 1.0) * 0.5);
        alpha = (1.0 - uv.x * uv.x) * along * along;
    } else if (style.sprite == SPRITE_RING) {
        let r = sqrt(r2);
        let band = saturate(1.0 - abs(r - 0.72) / 0.22);
        alpha = band * band * (3.0 - 2.0 * band) * saturate((1.0 - r) * 8.0);
    } else {
        if (r2 >= 1.0) {
            discard;
        }
        let falloff = 1.0 - r2;
        alpha = falloff * falloff;
        if (style.sprite == SPRITE_SMOKE) {
            let n = smoke_noise(uv, particle.seed, particle.age);
            alpha = saturate((falloff * (0.5 + n) - SMOKE_EROSION) * SMOKE_CONTRAST);
            normal = normalize(normal + (input.right * (n - 0.5) + input.up * (0.5 - n)) * 0.6);
        } else if (style.sprite == SPRITE_FLAME) {
            // The noise is laid in the world and not on the sprite, so the
            // sprites of one fire share its folds and read as one body and
            // not as a heap of balls. One noise tears the edge of the sprite,
            // further as the particle fades. A second, broader one is the
            // heat of the fire at that place: hot veins and sooty patches
            // that run across sprites. The brightness of the particle's
            // colour is its temperature, and the glow of that heat is what
            // is drawn, from white through yellow, orange and red to soot.
            let n = flame_noise(input.world * 1.1, particle.age);
            let veins = flame_veins(input.world * 0.7 + vec3<f32>(17.0, 5.0, 29.0), particle.age * 0.6);
            let eaten = 0.22 + 0.45 * (1.0 - saturate(particle.alpha));
            let body = falloff * (0.25 + 1.9 * n) - eaten;
            alpha = smoothstep(0.0, 0.75, body);
            let temperature = saturate(max(particle.color.r, max(particle.color.g, particle.color.b)));
            let local = smoothstep(0.25, 0.7, veins);
            heat = flame_glow(saturate(temperature * (0.42 + 0.78 * local)));
        }
    }
    alpha *= particle.alpha;

    let px = vec2<i32>(input.position.xy);
    let scene_hit = textureLoad(gbuffer_position, px, 0);
    if (scene_hit.w > 0.0 && style.soft_distance > 0.0) {
        alpha *= saturate((scene_hit.w - particle_view_distance(surface)) / style.soft_distance);
    }
    if (alpha < MINIMUM_ALPHA) {
        discard;
    }
    // A sprite of a particle that collides with the voxels is cut off where
    // a voxel lies between a point of it and the middle of the particle, so
    // fire and smoke that a wall stopped do not show on its other side.
    if ((style.flags & STYLE_CLIPPED) != 0u) {
        let inward = particle.position - surface;
        let reach = length(inward);
        if (reach > 0.12 && world_trace_any(surface, surface, inward / reach, reach - 0.06, NO_GRID)) {
            discard;
        }
    }

    let color = particle.color;
    var radiance: vec3<f32>;
    if (style.sprite == SPRITE_FLAME) {
        radiance = heat;
    } else if (style.shading == SHADING_UNLIT) {
        radiance = color;
    } else if (style.shading == SHADING_ANALYTIC) {
        radiance = color * (input.radiance + style.emission);
    } else {
        let lighting = particle_lighting[input.index];
        var irradiance = particle_sh_irradiance(lighting, normal);
        if (style.shading == SHADING_VOLUMETRIC) {
            irradiance = (irradiance * 0.65 + particle_sh_irradiance(lighting, -normal) * 0.35) * VOLUMETRIC_GAIN;
        }
        radiance = color * irradiance + color * style.emission;
    }
    radiance *= style.energy;
    return vec4<f32>(radiance * alpha, select(alpha, 0.0, style.blend == BLEND_ADDITIVE));
}
