// Shading of a water surface seen in front of a pixel: the mirror of the
// world and the sky by Fresnel, what lies behind dimmed and tinted by the
// water it is seen through, sun glints, ripples that drift with the flow and
// foam where the water is shallow or fast. Needs frame.wgsl, trace.wgsl,
// lighting.wgsl, light_sample.wgsl, atmosphere.wgsl, sky.wgsl and fog.wgsl.

const WATER_REFLECTION_DISTANCE: f32 = 90.0;
const WATER_SHADOW_DISTANCE: f32 = 120.0;
const WATER_F0: f32 = 0.02;
const WATER_ROUGHNESS: f32 = 0.07;
const WATER_RIPPLE_FADE: f32 = 70.0;
const WATER_FLOW_PERIOD: f32 = 2.6;
const WATER_FOAM_DEPTH: f32 = 0.14;
const WATER_FOAM_SPEED: f32 = 2.2;
const WATER_SKY_DEPTH: f32 = 40.0;

struct WaterShade {
    color: vec3<f32>,
    distance: f32,
}

// The slope of the small ripples at a point of the surface at a time.
fn water_ripple_slope(point: vec2<f32>, time: f32) -> vec2<f32> {
    var slope = vec2<f32>(0.0);
    var direction = vec2<f32>(0.80, 0.60);
    var wavelength = 2.3;
    var height = 0.016;
    for (var i = 0; i < 5; i++) {
        let k = 6.2831853 / wavelength;
        let phase = dot(direction, point) * k + time * sqrt(9.81 * k) + f32(i) * 1.7;
        slope += direction * (cos(phase) * height * k);
        direction = vec2<f32>(direction.x * 0.31 - direction.y * 0.95, direction.x * 0.95 + direction.y * 0.31);
        wavelength *= 0.62;
        height *= 0.6;
    }
    return slope;
}

// The ripple slope carried along by the water: two copies of the ripples,
// each drifting with the flow for one period and fading out as the other
// fades in, so the pattern moves without ever stretching.
fn water_flowing_slope(point: vec2<f32>, velocity: vec2<f32>, time: f32) -> vec2<f32> {
    let cycle = time / WATER_FLOW_PERIOD;
    let first = fract(cycle);
    let second = fract(cycle + 0.5);
    let a = water_ripple_slope(point - velocity * (first * WATER_FLOW_PERIOD), time);
    let b = water_ripple_slope(point - velocity * (second * WATER_FLOW_PERIOD) + vec2<f32>(3.7, 1.9), time);
    return mix(a, b, abs(1.0 - 2.0 * first));
}

// The light of the directional lights on a surface facing `normal` at
// `position`, with their shadows traced, and their glint towards `view`.
fn water_sunlight(position: vec3<f32>, normal: vec3<f32>, view: vec3<f32>) -> array<vec3<f32>, 2> {
    var diffuse = vec3<f32>(0.0);
    var glint = vec3<f32>(0.0);
    let n_dot_v = max(dot(normal, view), 1e-4);
    for (var i = 0u; i < frame.light_count; i++) {
        let light = lights[i];
        if (light.kind != KIND_DIRECTIONAL || (light.flags & FLAG_LIGHTS_SCENE) == 0u) {
            continue;
        }
        let s = sample_light(light, position, vec2<f32>(0.0));
        if (!s.valid || s.direction.y <= 0.0) {
            continue;
        }
        let origin = position + vec3<f32>(0.0, 0.06, 0.0);
        if (world_trace_any(origin, origin, s.direction, WATER_SHADOW_DISTANCE, NO_GRID)) {
            continue;
        }
        diffuse += light.radiance * (s.attenuation * s.direction.y);
        let n_dot_l = dot(normal, s.direction);
        if (n_dot_l > 0.0) {
            glint += light.radiance * (s.attenuation * n_dot_l
                * specular_lobe(normal, view, s.direction, n_dot_v, n_dot_l, WATER_ROUGHNESS, WATER_ROUGHNESS));
        }
    }
    return array<vec3<f32>, 2>(diffuse, glint);
}

// The sky along `direction`, towards the ambient light as clouds close in.
fn water_sky(direction: vec3<f32>) -> vec3<f32> {
    if (frame.background_mode != BACKGROUND_SKY) {
        return frame.ambient;
    }
    var overcast = 0.0;
    if (frame.clouds_enabled != 0u) {
        overcast = saturate(frame.cloud_coverage * 0.8);
    }
    return mix(sky(direction), frame.ambient * 1.5, overcast);
}

// What the mirror ray from `origin` along `direction` sees: the world, lit
// by the directional lights and the ambient light, or the sky; the sky and
// the ambient light count as far as the sky light volume says they reach.
fn water_reflection(origin: vec3<f32>, direction: vec3<f32>) -> vec3<f32> {
    var hit: Hit;
    if (!world_trace_closest(origin, direction, WATER_REFLECTION_DISTANCE, &hit)) {
        return water_sky(direction) * sky_light(origin + direction * WATER_REFLECTION_DISTANCE);
    }
    let record = grids[hit.grid];
    let color = palette_color(record.palette_offset, hit.material);
    let normal = grid_to_world_normal(record, face_normal(hit.face));
    let position = origin + direction * hit.t;
    var irradiance = vec3<f32>(0.0);
    for (var i = 0u; i < frame.light_count; i++) {
        let light = lights[i];
        if (light.kind != KIND_DIRECTIONAL || (light.flags & FLAG_LIGHTS_SCENE) == 0u) {
            continue;
        }
        let s = sample_light(light, position, vec2<f32>(0.0));
        if (!s.valid) {
            continue;
        }
        irradiance += light.radiance * (saturate(dot(normal, s.direction)) * s.attenuation);
    }
    let ambient = frame.ambient * sky_surface_light(position, normal);
    let shaded = color.rgb * (irradiance * (0.6 / 3.14159265) + ambient + color.a);
    if (frame.fog_enabled == 0u) {
        return shaded;
    }
    let fog = fog_radiance() * sky_light(origin);
    return mix(fog, shaded, fog_transmittance(origin, direction, min(hit.t, frame.fog_distance)));
}

// The colour of the water surface `surface` with flow `flow` in front of
// the pixel `px`, over `behind`, which lies `behind_distance` away along the
// same ray, or nowhere when that is not positive.
fn shade_water(
    px: vec2<i32>,
    surface: vec4<f32>,
    flow: vec4<f32>,
    behind: vec3<f32>,
    behind_distance: f32,
) -> WaterShade {
    let ray = pixel_ray(px);
    let distance = surface.x;
    let position = ray.origin + ray.direction * distance;
    let view = -ray.direction;

    let ripple = water_flowing_slope(position.xz, flow.xy, flow.z)
        * (frame.water_ripples / (1.0 + distance / WATER_RIPPLE_FADE));
    let up = sqrt(max(1.0 - surface.y * surface.y - surface.z * surface.z, 0.05));
    var normal = normalize(vec3<f32>(surface.y - ripple.x, up, surface.z - ripple.y));
    let below = dot(normal, view) < 0.0;
    if (below) {
        normal = -normal;
    }
    let n_dot_v = saturate(dot(normal, view));
    let fresnel = WATER_F0 + (1.0 - WATER_F0) * pow(1.0 - n_dot_v, 5.0);

    var mirror = reflect(ray.direction, normal);
    if (!below) {
        mirror.y = max(mirror.y, 0.02);
    }
    let reflection = water_reflection(position + normal * 0.08, normalize(mirror));

    let sun = water_sunlight(position, normal, view);
    var thickness = WATER_SKY_DEPTH;
    if (behind_distance > 0.0) {
        thickness = max(behind_distance - distance, 0.0);
    }
    let column = max(surface.w, 0.0);
    let path = min(thickness, column / max(n_dot_v, 0.15) + 0.05);
    let transmittance = exp(-frame.water_absorption * path);
    let lit = sun[0] * (1.0 / 3.14159265) + frame.ambient * sky_surface_light(position, normal);
    let scatter = frame.water_scatter * lit * (1.0 - exp(-0.9 * path));
    let refracted = behind * transmittance + scatter;

    var color = mix(refracted, reflection, fresnel) + sun[1];

    let speed = length(flow.xy);
    let shallow = 1.0 - smoothstep(0.0, WATER_FOAM_DEPTH, column);
    let rapid = smoothstep(WATER_FOAM_SPEED, WATER_FOAM_SPEED * 2.0, speed);
    let lace = 0.5 + 0.5 * sin(dot(position.xz, vec2<f32>(7.1, 5.3)) + ripple.x * 40.0 + flow.z * 1.3);
    let foam = saturate((shallow * 0.3 + rapid) * (0.45 + 0.55 * lace)) * frame.water_foam;
    color = mix(color, vec3<f32>(0.85, 0.88, 0.9) * lit, foam * 0.8);

    var shade: WaterShade;
    shade.color = color;
    shade.distance = distance;
    return shade;
}
