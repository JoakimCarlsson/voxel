// The HDR composite: shades every pixel from the G-buffer, the denoised
// visibility, sky, glass, fog and particles. A glass sample of the
// checkerboard writes its own surface, and beside it the tinted share of what
// lies behind that passes through and the fog and particle light in front of
// it, which the temporal pass combines with the neighbouring samples. Needs frame.wgsl, trace.wgsl,
// sky_light.wgsl, lighting.wgsl, noise.wgsl, light_sample.wgsl, atmosphere.wgsl, sky.wgsl and
// fog.wgsl. A water surface in front of the pixel is shaded over it by
// water_shade.wgsl, which it needs too.

@group(1) @binding(0) var gbuffer_position: texture_2d<f32>;
@group(1) @binding(1) var gbuffer_albedo: texture_2d<f32>;
@group(1) @binding(2) var gbuffer_material: texture_2d<f32>;
@group(1) @binding(3) var irradiance_unshadowed: texture_2d<f32>;
@group(1) @binding(4) var specular_unshadowed: texture_2d<f32>;
@group(1) @binding(5) var visibility_filtered: texture_2d<f32>;
@group(1) @binding(6) var gbuffer_surface: texture_2d<u32>;
@group(1) @binding(7) var particle_light: texture_2d<f32>;
@group(1) @binding(8) var fog_light: texture_3d<f32>;
@group(1) @binding(9) var color_current: texture_storage_2d<rgba16float, write>;
@group(1) @binding(10) var cloud_light: texture_2d<f32>;
@group(1) @binding(11) var cloud_sky_visibility: texture_2d<f32>;
@group(1) @binding(12) var reflection_light: texture_2d<f32>;
@group(1) @binding(13) var glass_tint: texture_storage_2d<rgba16float, write>;
@group(1) @binding(14) var glass_front: texture_storage_2d<rgba16float, write>;
@group(1) @binding(15) var water_surface: texture_2d<f32>;
@group(1) @binding(16) var water_flow: texture_2d<f32>;

const UPSAMPLE_PLANE_TOLERANCE: f32 = 0.25;

// How much of its history a water pixel gives up, stored in the alpha of the
// current colour for the antialiasing: a reflection moves with the camera
// unlike the bed its pixel is reprojected by, and would trail behind it.
const WATER_REACTIVE: f32 = 0.85;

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

// The fog light along the ray of `px` up to a surface at `distance`, or the sky,
// read from the integrated froxel volume; the near side of the first slice is
// dark. The fourth component is the share of the sky's ambient light that
// reaches the fog along that path.
fn froxel_fog_light(px: vec2<i32>, distance: f32) -> vec4<f32> {
    let uv = (vec2<f32>(px) + 0.5) / vec2<f32>(frame.extent);
    let slice = froxel_depth(fog_reach(distance)) * f32(FROXEL_DIMS.z) - 1.0;
    let cell = vec3<f32>(uv * vec2<f32>(FROXEL_DIMS.xy) - 0.5, max(slice, 0.0));
    let light = froxel_trilinear(fog_light, cell);
    return vec4<f32>(light.rgb * clamp(slice + 1.0, 0.0, 1.0), light.a);
}

// `color` seen through the fog along the ray of `px` to a surface at `distance`, or the sky: faded toward the ambient-lit fog colour by the closed-form transmittance, as far as the sky's ambient light reaches the fog, plus the light the fog scatters.
fn fogged(px: vec2<i32>, color: vec3<f32>, distance: f32) -> vec3<f32> {
    let ray = pixel_ray(px);
    let transmittance = fog_transmittance(ray.origin, ray.direction, fog_reach(distance));
    let light = froxel_fog_light(px, distance);
    return color * transmittance + fog_radiance() * ((1.0 - transmittance) * light.a) + light.rgb;
}

// The filtered visibility at `px` when no half-resolution sample around it
// lies on its surface, as for a face one pixel wide: the mean of the samples
// of the other surfaces. Their ambient share holds for the pixel as well, but
// their light visibility only where a light reaches them, since a surface no
// light reaches is traced as fully visible; when none of them is lit, the
// light visibility is returned as minus one, for the ambient light that
// reaches the pixel to stand in for, so such a face is dark where the sky is
// hidden instead of fully lit.
fn borrowed_visibility(px: vec2<i32>) -> vec3<f32> {
    let coord = vec2<f32>(px) * 0.5;
    let nearest = vec2<i32>(round(coord));
    let last = vec2<i32>(visibility_extent()) - 1;
    var ambient = 0.0;
    var ambient_weight = 0.0;
    var lit = vec2<f32>(0.0);
    var lit_weight = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let tap = clamp(nearest + vec2<i32>(x, y), vec2<i32>(0), last);
            let tap_pixel = representative_pixel(tap);
            if (textureLoad(gbuffer_position, tap_pixel, 0).w <= 0.0) {
                continue;
            }
            let offset = vec2<f32>(tap) - coord;
            let weight = exp(-2.0 * dot(offset, offset));
            let visibility = textureLoad(visibility_filtered, tap, 0).xyz;
            ambient += visibility.z * weight;
            ambient_weight += weight;
            if (luminance(textureLoad(irradiance_unshadowed, tap_pixel, 0).rgb) > 0.0) {
                lit += visibility.xy * weight;
                lit_weight += weight;
            }
        }
    }
    if (ambient_weight <= 1e-6) {
        return textureLoad(visibility_filtered, clamp(nearest, vec2<i32>(0), last), 0).xyz;
    }
    let share = ambient / ambient_weight;
    if (lit_weight <= 1e-6) {
        return vec3<f32>(-1.0, -1.0, share);
    }
    return vec3<f32>(lit / lit_weight, share);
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
    return borrowed_visibility(px);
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

struct GlassShade {
    surface: vec3<f32>,
    transmittance: vec3<f32>,
}

// The light the glass surface of `material` in `rec` sends back along
// `direction` from `position`, its sky and direct-light reflections and its
// own diffuse share, and the tinted share of what lies behind it that passes
// through. The sky and the ambient light count as far as they reach the glass.
fn shade_glass(rec: GridRecord, material: u32, face: u32, position: vec3<f32>, direction: vec3<f32>) -> GlassShade {
    let base = palette_color(rec.palette_offset, material);
    let surface = palette_surface(rec.palette_offset, material);
    var normal = grid_to_world_normal(rec, face_normal(face));
    if (dot(normal, direction) > 0.0) {
        normal = -normal;
    }
    let view = -direction;
    let n_dot_v = max(dot(normal, view), 1e-4);
    let fresnel = 0.04 + 0.96 * pow(1.0 - n_dot_v, 5.0);
    let roughness = clamp(surface.r, 0.02, 1.0);
    let sky_share = sky_surface_light(position, normal);
    var reflection = frame.ambient;
    if (frame.background_mode == BACKGROUND_SKY) {
        reflection = sky(reflect(direction, normal));
    }
    reflection *= sky_share;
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
    var shade: GlassShade;
    shade.surface = reflection * fresnel
        + base.rgb * frame.ambient * (sky_share * (1.0 - transmission) * (1.0 - fresnel) / 3.14159265);
    shade.transmittance = tint * (transmission * (1.0 - fresnel));
    return shade;
}

// The glass surface the primary ray of `px` stopped at, at `position`.
fn shade_glass_pixel(px: vec2<i32>, position: vec3<f32>, surface: u32) -> GlassShade {
    let rec = grids[surface_grid(surface)];
    let face = surface_face(surface);
    let local = world_to_grid(rec, position - rec.origin) / frame.voxel_size;
    let cell = clamp(vec3<i32>(floor(local - face_normal(face) * 0.5)), vec3<i32>(0), vec3<i32>(rec.dims) - 1);
    return shade_glass(rec, material_at(rec, cell), face, position, pixel_ray(px).direction);
}

// The opaque surface the primary ray of `px` stopped at.
fn shade_surface(px: vec2<i32>, position: vec4<f32>, surface: u32) -> vec3<f32> {
    let albedo = textureLoad(gbuffer_albedo, px, 0);
    let normal = surface_normal(surface);
    let sky_share = sky_surface_light(position.xyz, normal);
    var visibility = upsampled_visibility(px, position.xyz, surface);
    if (visibility.x < 0.0) {
        visibility = vec3<f32>(vec2<f32>(visibility.z * sky_share), visibility.z);
    }
    let irradiance = textureLoad(irradiance_unshadowed, px, 0).rgb * visibility.x;
    let specular = textureLoad(specular_unshadowed, px, 0).rgb * visibility.y;
    let material = textureLoad(gbuffer_material, px, 0);
    let metallic = material.g;
    let roughness = material.r;
    let view = select(normalize(frame.camera_position - position.xyz), -frame.camera_forward, frame.orthographic != 0u);
    let n_dot_v = saturate(dot(normal, view));
    let f0 = mix(vec3<f32>(0.04), albedo.rgb, metallic);
    let grazing = max(vec3<f32>(1.0 - roughness), f0);
    let fresnel = f0 + (grazing - f0) * pow(1.0 - n_dot_v, 5.0);
    let diffuse_color = albedo.rgb * (1.0 - metallic) * (1.0 - fresnel);
    let ambient = frame.ambient * (visibility.z * sky_share);
    var color = diffuse_color * (irradiance * (1.0 / 3.14159265) + ambient)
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
    return color;
}

// `color` behind the fog and the particles in front of the surface or sky of `px` at `distance`.
fn overlaid(px: vec2<i32>, color: vec3<f32>, distance: f32) -> vec3<f32> {
    var result = color;
    if (frame.fog_enabled != 0u) {
        result = fogged(px, result, distance);
    }
    if (frame.particles_enabled != 0u) {
        let particle = textureLoad(particle_light, px, 0);
        result = result * particle.a + particle.rgb;
    }
    return result;
}

// Shades every pixel into the current colour.
@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) thread_id: vec3<u32>) {
    if (any(thread_id.xy >= frame.extent)) {
        return;
    }
    let px = vec2<i32>(thread_id.xy);
    let position = textureLoad(gbuffer_position, px, 0);
    var color: vec3<f32>;
    var tint = vec4<f32>(0.0);
    var front = vec4<f32>(0.0);
    if (position.w <= 0.0) {
        if (frame.background_mode == BACKGROUND_SKY) {
            color = clouded_sky(px, pixel_ray(px).direction);
        } else {
            color = frame.background_color;
        }
    } else {
        let surface = textureLoad(gbuffer_surface, px, 0).x;
        if (surface_is_glass(surface)) {
            let glass = shade_glass_pixel(px, position.xyz, surface);
            color = glass.surface;
            tint = vec4<f32>(glass.transmittance, 1.0);
            front = vec4<f32>(overlaid(px, vec3<f32>(0.0), position.w), 0.0);
        } else {
            color = shade_surface(px, position, surface);
        }
    }
    var distance = position.w;
    var reactive = 0.0;
    let water = textureLoad(water_surface, px, 0);
    if (water.x > 0.0 && tint.a == 0.0) {
        let shade = shade_water(px, water, textureLoad(water_flow, px, 0), color, position.w);
        color = shade.color;
        distance = shade.distance;
        reactive = WATER_REACTIVE;
    }
    textureStore(color_current, px, vec4<f32>(overlaid(px, color, distance), reactive));
    textureStore(glass_tint, px, tint);
    textureStore(glass_front, px, front);
}
