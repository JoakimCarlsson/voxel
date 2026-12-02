// The HDR composite: shades every pixel from the G-buffer, the denoised
// light, sky, glass, fog and particles. An opaque surface is its colour times
// the light that reaches it, plus what it emits, with its traced mirror image
// mixed in by how much it reflects. A glass sample of the
// checkerboard writes its own surface, and beside it the tinted share of what
// lies behind that passes through and the fog and particle light in front of
// it, which the temporal pass combines with the neighbouring samples. Needs frame.wgsl, trace.wgsl,
// sky_light.wgsl, lighting.wgsl, noise.wgsl, light_sample.wgsl, atmosphere.wgsl, sky.wgsl and
// fog.wgsl. A water surface in front of the pixel is shaded over it by
// water_shade.wgsl, which it needs too.

@group(1) @binding(0)
var gbuffer_position: texture_2d<f32>;
@group(1) @binding(1)
var gbuffer_albedo: texture_2d<f32>;
@group(1) @binding(2)
var gbuffer_material: texture_2d<f32>;
@group(1) @binding(3)
var light_filtered: texture_2d<f32>;
@group(1) @binding(4)
var gbuffer_surface: texture_2d<u32>;
@group(1) @binding(5)
var particle_light: texture_2d<f32>;
@group(1) @binding(6)
var fog_light: texture_2d<f32>;
@group(1) @binding(7)
var color_current: texture_storage_2d<rgba16float, write>;
@group(1) @binding(8)
var cloud_light: texture_2d<f32>;
@group(1) @binding(9)
var cloud_sky_visibility: texture_2d<f32>;
@group(1) @binding(10)
var reflection_light: texture_2d<f32>;
@group(1) @binding(11)
var glass_tint: texture_storage_2d<rgba16float, write>;
@group(1) @binding(12)
var glass_front: texture_storage_2d<rgba16float, write>;
@group(1) @binding(13)
var water_surface: texture_2d<f32>;
@group(1) @binding(14)
var water_flow: texture_2d<f32>;

// The brightness of a light on a face without samples, as the exposure shows
// it, under which it is left out: about a level of the display.
const ORPHAN_FAINT_LIGHT: f32 = 0.004;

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
    var taps = array<vec2<i32>, 4>(
            base,
            base + vec2<i32>(1, 0),
            base + vec2<i32>(0, 1),
            base + vec2<i32>(1, 1),
        );
    var weights = array<f32, 4>(
            (1.0 - f.x) * (1.0 - f.y),
            f.x * (1.0 - f.y),
            (1.0 - f.x) * f.y,
            f.x * f.y,
        );
    var clouds: Clouds;
    clouds.light = vec4<f32>(0.0);
    clouds.visibility = vec3<f32>(0.0);
    for(var i = 0u; i < 4u; i++) {
        let tap = clamp(taps[i], vec2<i32>(0), last);
        clouds.light += textureLoad(cloud_light, tap, 0) * weights[i];
        clouds.visibility += textureLoad(cloud_sky_visibility, tap, 0).rgb * weights[i];
    }
    return clouds;
}

// The sky along `direction` seen through the upsampled clouds at `px`.
fn clouded_sky(px: vec2<i32>, direction: vec3<f32>) -> vec3<f32> {
    let parts = sky_parts(direction);
    if frame.clouds_enabled == 0u {
        return parts.scattered + parts.space;
    }
    let clouds = upsampled_clouds(px);
    return parts.scattered * clouds.visibility + clouds.light.rgb + parts.space * clouds.light.a;
}

// How far apart the reaches of two rays may lie, as a share of the nearer
// reach, before the one stops borrowing the fog light of the other.
const FOG_UPSAMPLE_TOLERANCE: f32 = 0.1;

// The light the fog scatters along the ray of `px` up to a surface at
// `distance`, or the sky, from the four half-resolution samples around it,
// each counting by how alike its reach is, so the glow in front of a wall
// does not spill past its edge; the nearest sample when none is alike.
fn upsampled_fog_light(px: vec2<i32>, distance: f32) -> vec3<f32> {
    let reach = fog_reach(distance);
    let last = vec2<i32>(visibility_extent()) - 1;
    let coord = vec2<f32>(px) * 0.5;
    let base = vec2<i32>(floor(coord));
    let f = coord - vec2<f32>(base);
    var sum = vec3<f32>(0.0);
    var total = 0.0;
    for(var index = 0; index < 4; index++) {
        let corner = vec2<i32>(index & 1, index >> 1);
        let stored = textureLoad(fog_light, clamp(base + corner, vec2<i32>(0), last), 0);
        let side = select(1.0 - f, f, corner == vec2<i32>(1));
        let alike = 1.0 - smoothstep(0.0, FOG_UPSAMPLE_TOLERANCE * reach, abs(stored.a - reach));
        let weight = (side.x * side.y + 1e-3) * alike;
        sum += stored.rgb * weight;
        total += weight;
    }
    if total > 1e-5 {
        return sum / total;
    }
    return textureLoad(fog_light, clamp(vec2<i32>(round(coord)), vec2<i32>(0), last), 0).rgb;
}

// `color` seen through the fog along the ray of `px` to a surface at `distance`, or the sky: faded toward the ambient-lit fog colour by the closed-form transmittance, plus the light the fog scatters.
fn fogged(px: vec2<i32>, color: vec3<f32>, distance: f32) -> vec3<f32> {
    let ray = pixel_ray(px);
    let transmittance = fog_transmittance(ray.origin, ray.direction, fog_reach(distance));
    return color * transmittance + fog_radiance() * (1.0 - transmittance)
        + upsampled_fog_light(px, distance);
}

// The light of every light of the pixel's tile that arrives at the surface
// point `position` of `surface`, per unit of surface colour, traced for this
// pixel alone: each light is aimed at through its middle and counts in full
// or not at all by one shadow ray, so the result is the same every frame.
fn traced_direct_light(px: vec2<i32>, position: vec3<f32>, surface: u32) -> vec3<f32> {
    let face = surface_normal(surface);
    let p = position + face * (1e-3 * frame.voxel_size);
    let self_p = position + face * (0.5 * frame.voxel_size);
    let self_grid = surface_grid(surface);
    let cluster_base = cluster_base_of(px);
    var sum = vec3<f32>(0.0);
    for(var word = 0u; word < frame.light_words; word++) {
        var bits = clusters[cluster_base + word];
        while bits != 0u {
            let bit = firstTrailingBit(bits);
            bits &= ~(1u << bit);
            let light = lights[word * 32u + bit];
            if (light.flags & FLAG_LIGHTS_SCENE) == 0u {
                continue;
            }
            let s = light_toward(light, p, vec3<f32>(0.0));
            if !s.valid {
                continue;
            }
            let incoming = dot(face, s.direction);
            if incoming <= 0.0 {
                continue;
            }
            let arriving = light.radiance * (incoming * s.attenuation * (1.0 / 3.14159265));
            if (arriving.r + arriving.g + arriving.b) * frame.exposure <= ORPHAN_FAINT_LIGHT {
                continue;
            }
            if (light.flags & FLAG_SHADOW) != 0u && s.t_max > 0.0
                && world_trace_any(p, self_p, s.direction, s.t_max, self_grid) {
                continue;
            }
            sum += arriving;
        }
    }
    return sum;
}

// The light at `px` when no half-resolution sample around it lies on its
// surface, as for a face one pixel wide between two others: the ambient share
// of the samples of the other surfaces, which holds for the pixel as well,
// and the direct light traced for the pixel itself, since that of the other
// surfaces is theirs alone. Without it such faces would be dark specks that
// come and go as the image is jittered.
fn orphan_light(px: vec2<i32>, position: vec3<f32>, surface: u32) -> vec4<f32> {
    let coord = vec2<f32>(px) * 0.5;
    let nearest = vec2<i32>(round(coord));
    let last = vec2<i32>(visibility_extent()) - 1;
    var ambient = 0.0;
    var ambient_weight = 0.0;
    for(var y = -1; y <= 1; y++) {
        for(var x = -1; x <= 1; x++) {
            let tap = clamp(nearest + vec2<i32>(x, y), vec2<i32>(0), last);
            let tap_pixel = representative_pixel(tap);
            if textureLoad(gbuffer_position, tap_pixel, 0).w <= 0.0 {
                continue;
            }
            let offset = vec2<f32>(tap) - coord;
            let weight = exp(-2.0 * dot(offset, offset));
            ambient += textureLoad(light_filtered, tap, 0).a * weight;
            ambient_weight += weight;
        }
    }
    let direct = traced_direct_light(px, position, surface);
    if ambient_weight <= 1e-6 {
        return vec4<f32>(
                direct,
                textureLoad(light_filtered, clamp(nearest, vec2<i32>(0), last), 0).a,
            );
    }
    return vec4<f32>(direct, ambient / ambient_weight);
}

// The filtered light at `px`, from the 3x3 half-resolution samples of the
// same surface and plane: the direct light in `rgb` and the share of the
// ambient light that arrives in `a`.
fn upsampled_light(px: vec2<i32>, position: vec3<f32>, surface: u32) -> vec4<f32> {
    let coord = vec2<f32>(px) * 0.5;
    let nearest = vec2<i32>(round(coord));
    let last = vec2<i32>(visibility_extent()) - 1;
    let normal = surface_normal(surface);
    let inverse_tolerance = 1.0 / (UPSAMPLE_PLANE_TOLERANCE * frame.voxel_size);
    var sum = vec4<f32>(0.0);
    var weight_sum = 0.0;
    for(var y = -1; y <= 1; y++) {
        for(var x = -1; x <= 1; x++) {
            let tap = clamp(nearest + vec2<i32>(x, y), vec2<i32>(0), last);
            let tap_pixel = representative_pixel(tap);
            let tap_position = textureLoad(gbuffer_position, tap_pixel, 0);
            if tap_position.w <= 0.0 {
                continue;
            }
            let tap_surface = textureLoad(gbuffer_surface, tap_pixel, 0).x;
            if !shares_surface(surface, normal, position, tap_surface, tap_position.xyz) {
                continue;
            }
            let offset = vec2<f32>(tap) - coord;
            let plane_distance = abs(dot(tap_position.xyz - position, normal));
            let weight = exp(-2.0 * dot(offset, offset) - plane_distance * inverse_tolerance);
            sum += textureLoad(light_filtered, tap, 0) * weight;
            weight_sum += weight;
        }
    }
    if weight_sum > 1e-6 {
        return sum / weight_sum;
    }
    return orphan_light(px, position, surface);
}

// What the surface at `px` mirrors and how much of it shows, from the
// matching half-resolution samples; all zero when none matches or the
// surface does not reflect.
fn upsampled_reflection(px: vec2<i32>, position: vec3<f32>, surface: u32) -> vec4<f32> {
    let coord = vec2<f32>(px) * 0.5;
    let nearest = vec2<i32>(round(coord));
    let last = vec2<i32>(visibility_extent()) - 1;
    let normal = surface_normal(surface);
    let inverse_tolerance = 1.0 / (UPSAMPLE_PLANE_TOLERANCE * frame.voxel_size);
    var sum = vec4<f32>(0.0);
    var weight_sum = 0.0;
    for(var y = -1; y <= 1; y++) {
        for(var x = -1; x <= 1; x++) {
            let tap = clamp(nearest + vec2<i32>(x, y), vec2<i32>(0), last);
            let tap_pixel = representative_pixel(tap);
            let tap_position = textureLoad(gbuffer_position, tap_pixel, 0);
            let tap_light = textureLoad(reflection_light, tap, 0);
            if tap_position.w <= 0.0 {
                continue;
            }
            let tap_surface = textureLoad(gbuffer_surface, tap_pixel, 0).x;
            if !shares_surface(surface, normal, position, tap_surface, tap_position.xyz) {
                continue;
            }
            let offset = vec2<f32>(tap) - coord;
            let plane_distance = abs(dot(tap_position.xyz - position, normal));
            let weight = exp(-2.0 * dot(offset, offset) - plane_distance * inverse_tolerance);
            sum += tap_light * weight;
            weight_sum += weight;
        }
    }
    if weight_sum > 1e-6 {
        return sum / weight_sum;
    }
    return vec4<f32>(0.0);
}

struct GlassShade {
    surface: vec3<f32>,
    transmittance: vec3<f32>,
}

// The light the glass surface of `material` in `rec` sends back along
// `direction` from `position`, its sky and direct-light reflections and its
// own diffuse share, and the tinted share of what lies behind it that passes
// through. The sky and the ambient light count as far as they reach the glass.
fn shade_glass(
    px: vec2<i32>,
    rec: GridRecord,
    material: u32,
    face: u32,
    position: vec3<f32>,
    direction: vec3<f32>,
) -> GlassShade {
    let base = palette_color(rec.palette_offset, material);
    let surface = palette_surface(rec.palette_offset, material);
    var normal = grid_to_world_normal(rec, face_normal(face));
    if dot(normal, direction) > 0.0 {
        normal = -normal;
    }
    let view = -direction;
    let n_dot_v = max(dot(normal, view), 1e-4);
    let fresnel = 0.04 + 0.96 * pow(1.0 - n_dot_v, 5.0);
    let roughness = clamp(surface.r, 0.02, 1.0);
    let sky_share = sky_surface_light(position, normal);
    var reflection = frame.ambient;
    if frame.background_mode == BACKGROUND_SKY {
        reflection = sky(reflect(direction, normal));
    }
    reflection *= sky_share;
    let cluster_base = cluster_base_of(px);
    for(var word = 0u; word < frame.light_words; word++) {
        var bits = clusters[cluster_base + word];
        while bits != 0u {
            let bit = firstTrailingBit(bits);
            bits &= ~(1u << bit);
            let light = lights[word * 32u + bit];
            if (light.flags & FLAG_LIGHTS_SCENE) == 0u {
                continue;
            }
            let s = sample_light(light, position, vec2<f32>(0.0));
            if !s.valid {
                continue;
            }
            let n_dot_l = dot(normal, s.direction);
            if n_dot_l <= 0.0 {
                continue;
            }
            reflection += light.radiance * (s.attenuation * n_dot_l * specular_lobe(
                        normal,
                        view,
                        s.direction,
                        n_dot_v,
                        n_dot_l,
                        roughness,
                        roughness,
                    ));
        }
    }
    let transmission = saturate(surface.b);
    let tint = mix(vec3<f32>(1.0), base.rgb, 0.5);
    var shade: GlassShade;
    shade.surface = reflection * fresnel
        + base.rgb * frame.ambient
        * (sky_share * (1.0 - transmission) * (1.0 - fresnel) / 3.14159265);
    shade.transmittance = tint * (transmission * (1.0 - fresnel));
    return shade;
}

// The glass surface the primary ray of `px` stopped at, at `position`.
fn shade_glass_pixel(px: vec2<i32>, position: vec3<f32>, surface: u32) -> GlassShade {
    let rec = grids[surface_grid(surface)];
    let face = surface_face(surface);
    let local = world_to_grid(rec, position - rec.origin) / frame.voxel_size;
    let cell = clamp(
            vec3<i32>(floor(local - face_normal(face) * 0.5)),
            vec3<i32>(0),
            vec3<i32>(rec.dims) - 1,
        );
    return shade_glass(px, rec, material_at(rec, cell), face, position, pixel_ray(px).direction);
}

// The opaque surface the primary ray of `px` stopped at.
fn shade_surface(px: vec2<i32>, position: vec4<f32>, surface: u32) -> vec3<f32> {
    let albedo = textureLoad(gbuffer_albedo, px, 0);
    let normal = surface_normal(surface);
    let light = upsampled_light(px, position.xyz, surface);
    let sky_share = sky_surface_light(position.xyz, normal);
    let arriving = light.rgb + frame.ambient * (light.a * sky_share) + CONSTANT_LIGHT;
    let color = albedo.rgb * (arriving + albedo.a);
    let reflection = upsampled_reflection(px, position.xyz, surface);
    if reflection.a <= 0.0 {
        return color;
    }
    let metallic = textureLoad(gbuffer_material, px, 0).g;
    let mirrored = reflection.rgb * mix(vec3<f32>(1.0), albedo.rgb, metallic);
    return mix(color, mirrored, saturate(reflection.a));
}

// `color` behind the fog and the particles in front of the surface or sky of `px` at `distance`.
fn overlaid(px: vec2<i32>, color: vec3<f32>, distance: f32) -> vec3<f32> {
    var result = color;
    if frame.fog_enabled != 0u {
        result = fogged(px, result, distance);
    }
    if frame.particles_enabled != 0u {
        let particle = textureLoad(particle_light, px, 0);
        result = result * particle.a + particle.rgb;
    }
    return result;
}

// Shades every pixel into the current colour.
@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) thread_id: vec3<u32>) {
    if any(thread_id.xy >= frame.extent) {
        return;
    }
    let px = vec2<i32>(thread_id.xy);
    let position = textureLoad(gbuffer_position, px, 0);
    var color: vec3<f32>;
    var tint = vec4<f32>(0.0);
    var front = vec4<f32>(0.0);
    if position.w <= 0.0 {
        if frame.background_mode == BACKGROUND_SKY {
            color = clouded_sky(px, pixel_ray(px).direction);
        } else {
            color = frame.background_color;
        }
    } else {
        let surface = textureLoad(gbuffer_surface, px, 0).x;
        if surface_is_glass(surface) {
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
    if water.x > 0.0 && tint.a == 0.0 {
        let shade = shade_water(px, water, textureLoad(water_flow, px, 0), color, position.w);
        color = shade.color;
        distance = shade.distance;
        reactive = WATER_REACTIVE;
    }
    textureStore(color_current, px, vec4<f32>(overlaid(px, color, distance), reactive));
    textureStore(glass_tint, px, tint);
    textureStore(glass_front, px, front);
}
