// The HDR composite: shades every pixel from the G-buffer, the denoised
// visibility, sky, glass, fog and particles. Needs frame.wgsl, trace.wgsl,
// lighting.wgsl, noise.wgsl, light_sample.wgsl, atmosphere.wgsl, sky.wgsl and
// fog.wgsl.

@group(1) @binding(0) var gbuffer_position: texture_2d<f32>;
@group(1) @binding(1) var gbuffer_albedo: texture_2d<f32>;
@group(1) @binding(2) var gbuffer_material: texture_2d<f32>;
@group(1) @binding(3) var irradiance_unshadowed: texture_2d<f32>;
@group(1) @binding(4) var specular_unshadowed: texture_2d<f32>;
@group(1) @binding(5) var visibility_filtered: texture_2d<f32>;
@group(1) @binding(6) var gbuffer_surface: texture_2d<u32>;
@group(1) @binding(7) var particle_light: texture_2d<f32>;
@group(1) @binding(8) var fog_light: texture_2d<f32>;
@group(1) @binding(9) var color_current: texture_storage_2d<rgba16float, write>;
@group(1) @binding(10) var cloud_light: texture_2d<f32>;
@group(1) @binding(11) var cloud_sky_visibility: texture_2d<f32>;
@group(1) @binding(12) var reflection_light: texture_2d<f32>;

const UPSAMPLE_PLANE_TOLERANCE: f32 = 0.25;
const FOG_MINIMUM_UPSAMPLE_WEIGHT: f32 = 0.1;

struct Clouds {
    light: vec4<f32>,
    visibility: vec3<f32>,
}

// The cloud light and sky visibility at `px`, bilinearly upsampled from the cloud resolution.
fn upsampled_clouds(px: vec2<i32>) -> Clouds {
    let last = vec2<i32>((frame.extent + CLOUD_SCALE - 1u) / CLOUD_SCALE) - 1;
    let coord = (vec2<f32>(px) + 0.5) / f32(CLOUD_SCALE) - 0.5;
    let base = vec2<i32>(floor(coord));
    let f = coord - vec2<f32>(base);
    var taps = array<vec2<i32>, 4>(base, base + vec2<i32>(1, 0), base + vec2<i32>(0, 1), base + vec2<i32>(1, 1));
    var weights = array<f32, 4>((1.0 - f.x) * (1.0 - f.y), f.x * (1.0 - f.y), (1.0 - f.x) * f.y, f.x * f.y);
    var clouds: Clouds;
    clouds.light = vec4<f32>(0.0);
    clouds.visibility = vec3<f32>(0.0);
    for (var i = 0u; i < 4u; i++) {
        let tap = clamp(taps[i], vec2<i32>(0), last);
        clouds.light += textureLoad(cloud_light, tap, 0) * weights[i];
        clouds.visibility += textureLoad(cloud_sky_visibility, tap, 0).rgb * weights[i];
    }
    return clouds;
}

// The sky along `direction` seen through the upsampled clouds at `px`.
fn clouded_sky(px: vec2<i32>, direction: vec3<f32>) -> vec3<f32> {
    let parts = sky_parts(direction);
    if (frame.clouds_enabled == 0u) {
        return parts.scattered + parts.space;
    }
    let clouds = upsampled_clouds(px);
    return parts.scattered * clouds.visibility + clouds.light.rgb + parts.space * clouds.light.a;
}

// The weighted fog light taps within `reach` fog texels of `base` that belong to the same surface or sky as the target, summed into `sum`; the weight sum is returned.
fn fog_taps(coord: vec2<f32>, base: vec2<i32>, reach: i32, target_sky: bool, target_depth: f32, sum: ptr<function, vec3<f32>>) -> f32 {
    let last = vec2<i32>(fog_extent()) - 1;
    var weight_sum = 0.0;
    for (var y = 1 - reach; y <= reach; y++) {
        for (var x = 1 - reach; x <= reach; x++) {
            let tap = clamp(base + vec2<i32>(x, y), vec2<i32>(0), last);
            let representative = min(fog_representative_pixel(tap), vec2<i32>(frame.extent) - 1);
            let depth = textureLoad(gbuffer_position, representative, 0).w;
            let sky = depth <= 0.0;
            if (sky != target_sky) {
                continue;
            }
            let difference = abs(fog_reach(depth) - target_depth);
            let tolerance = 0.1 * target_depth + frame.voxel_size;
            if (!sky && difference > tolerance) {
                continue;
            }
            let offset = vec2<f32>(tap) - coord;
            let weight = exp(-2.0 * dot(offset, offset));
            *sum += textureLoad(fog_light, tap, 0).rgb * weight;
            weight_sum += weight;
        }
    }
    return weight_sum;
}

// The fog light at `px`, bilinearly upsampled from the fog resolution. A pixel whose nearest taps all belong to another surface, as beside a thin pole, searches wider instead of going without it.
fn upsampled_fog_light(px: vec2<i32>, target_distance: f32) -> vec3<f32> {
    let coord = (vec2<f32>(px) + 0.5) / f32(FOG_SCALE) - 0.5;
    let base = vec2<i32>(floor(coord));
    let target_sky = target_distance <= 0.0;
    let target_depth = fog_reach(target_distance);
    var sum = vec3<f32>(0.0);
    var weight_sum = fog_taps(coord, base, 2, target_sky, target_depth, &sum);
    if (weight_sum < FOG_MINIMUM_UPSAMPLE_WEIGHT) {
        sum = vec3<f32>(0.0);
        weight_sum = fog_taps(coord, base, 4, target_sky, target_depth, &sum);
    }
    if (weight_sum > 0.0) {
        return sum / weight_sum;
    }
    return vec3<f32>(0.0);
}

// `color` seen through the fog along the ray of `px` to a surface at `distance`, or the sky: faded toward the ambient-lit fog colour by the closed-form transmittance, plus the light the fog scatters.
fn fogged(px: vec2<i32>, color: vec3<f32>, distance: f32) -> vec3<f32> {
    let ray = pixel_ray(px);
    let transmittance = fog_transmittance(ray.origin, ray.direction, fog_reach(distance));
    return mix(fog_radiance(), color, transmittance) + upsampled_fog_light(px, distance);
}

// The filtered visibility at `px`, from the 3x3 half-resolution samples of the same surface and plane.
fn upsampled_visibility(px: vec2<i32>, position: vec3<f32>, surface: u32) -> vec3<f32> {
    let coord = vec2<f32>(px) * 0.5;
    let nearest = vec2<i32>(round(coord));
    let last = vec2<i32>(visibility_extent()) - 1;
    let normal = surface_normal(surface);
    let inverse_tolerance = 1.0 / (UPSAMPLE_PLANE_TOLERANCE * frame.voxel_size);
    var sum = vec3<f32>(0.0);
    var weight_sum = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let tap = clamp(nearest + vec2<i32>(x, y), vec2<i32>(0), last);
            let tap_pixel = representative_pixel(tap);
            let tap_position = textureLoad(gbuffer_position, tap_pixel, 0);
            if (tap_position.w <= 0.0 || textureLoad(gbuffer_surface, tap_pixel, 0).x != surface) {
                continue;
            }
            let offset = vec2<f32>(tap) - coord;
            let plane_distance = abs(dot(tap_position.xyz - position, normal));
            let weight = exp(-2.0 * dot(offset, offset) - plane_distance * inverse_tolerance);
            sum += textureLoad(visibility_filtered, tap, 0).xyz * weight;
            weight_sum += weight;
        }
    }
    if (weight_sum > 1e-6) {
        return sum / weight_sum;
    }
    return textureLoad(visibility_filtered, clamp(nearest, vec2<i32>(0), last), 0).xyz;
}

// The reflected radiance at `px` from the matching half-resolution samples, or -1 when none matches.
fn upsampled_reflection(px: vec2<i32>, position: vec3<f32>, surface: u32) -> vec3<f32> {
    let coord = vec2<f32>(px) * 0.5;
    let nearest = vec2<i32>(round(coord));
    let last = vec2<i32>(visibility_extent()) - 1;
    let normal = surface_normal(surface);
    let inverse_tolerance = 1.0 / (UPSAMPLE_PLANE_TOLERANCE * frame.voxel_size);
    var sum = vec3<f32>(0.0);
    var weight_sum = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let tap = clamp(nearest + vec2<i32>(x, y), vec2<i32>(0), last);
            let tap_pixel = representative_pixel(tap);
            let tap_position = textureLoad(gbuffer_position, tap_pixel, 0);
            let tap_light = textureLoad(reflection_light, tap, 0);
            if (tap_position.w <= 0.0 || tap_light.a <= 0.0 || textureLoad(gbuffer_surface, tap_pixel, 0).x != surface) {
                continue;
            }
            let offset = vec2<f32>(tap) - coord;
            let plane_distance = abs(dot(tap_position.xyz - position, normal));
            let weight = exp(-2.0 * dot(offset, offset) - plane_distance * inverse_tolerance);
            sum += tap_light.rgb * weight;
            weight_sum += weight;
        }
    }
    if (weight_sum > 1e-6) {
        return sum / weight_sum;
    }
    return vec3<f32>(-1.0);
}

// The colour of the glass surface `glass` laid over `background`, with its sky and direct-light reflections.
fn shade_glass(glass: Hit, origin: vec3<f32>, direction: vec3<f32>, background: vec3<f32>) -> vec3<f32> {
    let rec = grids[glass.grid];
    let base = palette_color(rec.palette_offset, glass.material);
    let surface = palette_surface(rec.palette_offset, glass.material);
    let position = origin + direction * glass.t;
    var normal = grid_to_world_normal(rec, face_normal(glass.face));
    if (dot(normal, direction) > 0.0) {
        normal = -normal;
    }
    let view = -direction;
    let n_dot_v = max(dot(normal, view), 1e-4);
    let fresnel = 0.04 + 0.96 * pow(1.0 - n_dot_v, 5.0);
    let roughness = clamp(surface.r, 0.02, 1.0);
    var reflection = frame.ambient;
    if (frame.background_mode == BACKGROUND_SKY) {
        reflection = sky(reflect(direction, normal));
    }
    for (var i = 0u; i < frame.light_count; i++) {
        let light = lights[i];
        if ((light.flags & FLAG_LIGHTS_SCENE) == 0u) {
            continue;
        }
        let s = sample_light(light, position, vec2<f32>(0.0));
        if (!s.valid) {
            continue;
        }
        let n_dot_l = dot(normal, s.direction);
        if (n_dot_l <= 0.0) {
            continue;
        }
        reflection += light.radiance * (s.attenuation * n_dot_l
            * specular_lobe(normal, view, s.direction, n_dot_v, n_dot_l, roughness, roughness));
    }
    let transmission = saturate(surface.b);
    let tint = mix(vec3<f32>(1.0), base.rgb, 0.5);
    return background * tint * (transmission * (1.0 - fresnel))
        + reflection * fresnel
        + base.rgb * frame.ambient * ((1.0 - transmission) * (1.0 - fresnel) / 3.14159265);
}

// The HDR colour of the pixel `px`, and its reactive weight for the temporal pass in alpha.
fn shade_pixel(px: vec2<i32>) -> vec4<f32> {
    let position = textureLoad(gbuffer_position, px, 0);
    var color: vec3<f32>;
    if (position.w <= 0.0) {
        if (frame.background_mode == BACKGROUND_SKY) {
            color = clouded_sky(px, pixel_ray(px).direction);
        } else {
            color = frame.background_color;
        }
    } else {
        let albedo = textureLoad(gbuffer_albedo, px, 0);
        let surface = textureLoad(gbuffer_surface, px, 0).x;
        let visibility = upsampled_visibility(px, position.xyz, surface);
        let irradiance = textureLoad(irradiance_unshadowed, px, 0).rgb * visibility.x;
        let specular = textureLoad(specular_unshadowed, px, 0).rgb * visibility.y;
        let material = textureLoad(gbuffer_material, px, 0);
        let metallic = material.g;
        let roughness = material.r;
        let normal = surface_normal(surface);
        let view = select(normalize(frame.camera_position - position.xyz), -frame.camera_forward, frame.orthographic != 0u);
        let n_dot_v = saturate(dot(normal, view));
        let f0 = mix(vec3<f32>(0.04), albedo.rgb, metallic);
        let grazing = max(vec3<f32>(1.0 - roughness), f0);
        let fresnel = f0 + (grazing - f0) * pow(1.0 - n_dot_v, 5.0);
        let diffuse_color = albedo.rgb * (1.0 - metallic) * (1.0 - fresnel);
        let ambient = frame.ambient * visibility.z;
        color = diffuse_color * (irradiance * (1.0 / 3.14159265) + ambient)
            + fresnel * (specular + ambient)
            + albedo.rgb * albedo.a;
        if ((frame.weather_flags & WEATHER_FLAG_SURFACE) != 0u && roughness < REFLECTION_ROUGHNESS) {
            let reflection = upsampled_reflection(px, position.xyz, surface);
            let gloss = smoothstep(REFLECTION_ROUGHNESS, 0.05, roughness);
            let reflectance = max(fresnel, vec3<f32>(WET_REFLECTANCE * gloss));
            if (reflection.x >= 0.0) {
                color += reflectance * (reflection - ambient) * gloss * REFLECTION_STRENGTH;
            }
        }
    }
    var reactive = 0.0;
    if (frame.transmissive_grid_count > 0u) {
        let ray = pixel_ray(px);
        var glass: Hit;
        let t_max = select(1e6, position.w, position.w > 0.0);
        if (trace_front_glass(ray.origin, ray.direction, t_max, &glass)) {
            color = shade_glass(glass, ray.origin, ray.direction, color);
            reactive = 0.5;
        }
    }
    if (frame.fog_enabled != 0u) {
        color = fogged(px, color, position.w);
    }
    if (frame.particles_enabled != 0u) {
        let particle = textureLoad(particle_light, px, 0);
        color = color * particle.a + particle.rgb;
    }
    return vec4<f32>(color, reactive);
}

// Shades every pixel into the current colour.
@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) thread_id: vec3<u32>) {
    if (any(thread_id.xy >= frame.extent)) {
        return;
    }
    let px = vec2<i32>(thread_id.xy);
    textureStore(color_current, px, shade_pixel(px));
}
