// The light the fog scatters toward the camera along each view ray, traced at
// half resolution: for every light of the pixel's tile one point of the ray
// is picked where the light is likely to be bright, lit by one shadow ray,
// and weighed by how unlikely the pick was. A lamp so shows as a soft glow
// that the things around it cut shafts into, and the sun as shafts between
// the buildings. The fog denoiser smooths the result. Needs frame.wgsl,
// trace.wgsl, noise.wgsl, lighting.wgsl, light_sample.wgsl,
// particle_volume.wgsl and fog.wgsl.

@group(1) @binding(0)
var gbuffer_position: texture_2d<f32>;
@group(1) @binding(1)
var fog_out: texture_storage_2d<rgba16float, write>;

// The brightness under which a light's share of a pixel is left out before
// its shadow ray is traced.
const FOG_FAINT_LIGHT: f32 = 3e-4;

// The brightness from which a light's share of a pixel is always traced. A
// fainter one is traced for the share of the pixels its brightness is of
// this, and counts as much more where it is, so the many lamps whose glow
// barely reaches a view ray cost a ray only now and then and the mean stays
// what it was. It is four times the faintest light that counts, so a traced
// light never counts for more than four times itself and leaves no sparkle.
const FOG_SURE_LIGHT: f32 = 1.2e-3;

// What the squared distance to a local light is taken as at the least when a
// point of the ray is picked, as the falloff takes it.
const FOG_NEAR_SQUARED: f32 = 0.25;

// How much of its source radius a local light moves about by, less than on
// surfaces to keep the glow around it quiet.
const FOG_LIGHT_JITTER: f32 = 0.5;

// The phase function of light scattered evenly in every direction.
const ISOTROPIC_PHASE: f32 = 0.0795774715;

// The distances along the ray from `origin` along the unit `direction` at
// which it enters and leaves the sphere of `radius` about `center`; the third
// component is zero when it misses.
fn ray_sphere(
    origin: vec3<f32>,
    direction: vec3<f32>,
    center: vec3<f32>,
    radius: f32,
) -> vec3<f32> {
    let offset = center - origin;
    let along = dot(offset, direction);
    let apart = dot(offset, offset) - along * along;
    let radius_squared = radius * radius;
    if apart >= radius_squared {
        return vec3<f32>(0.0);
    }
    let half_chord = sqrt(radius_squared - apart);
    return vec3<f32>(along - half_chord, along + half_chord, 1.0);
}

// The point of a view ray picked for one light: how much its light counts,
// the share of the pixels it is traced for, zero where this pixel is not
// among them, and the shadow ray from it toward the light.
struct FogPick {
    weight: f32,
    chance: f32,
    p: vec3<f32>,
    direction: vec3<f32>,
    t_max: f32,
}

// A pick that adds nothing.
fn no_pick() -> FogPick {
    return FogPick(0.0, 0.0, vec3<f32>(0.0), vec3<f32>(0.0), 0.0);
}

// How much of the light that leaves the point of `pick` toward its light
// arrives: nothing behind a voxel, and what the smoke lets through. Every
// kind of light is traced from here, so the pass walks the world in one
// place.
fn fog_visibility(light: Light, pick: FogPick) -> f32 {
    if (light.flags & FLAG_SHADOW) != 0u && pick.t_max > 0.0
        && world_trace_any(pick.p, pick.p, pick.direction, pick.t_max, NO_GRID) {
        return 0.0;
    }
    if frame.volume_shadows != 0u {
        return particle_transmittance_coarse(pick.p, pick.direction, pick.t_max);
    }
    return 1.0;
}

// The point of a directional light's fog along the ray up to `reach`,
// weighed by the fog there, what the fog in front of it lets through and the
// phase function. The point is picked with a density that falls along the
// ray as the fog at full density dims what lies behind it, which is how much
// a point adds where the fog is even: every pick then counts alike, and the
// haze is as smooth as its shadows are.
fn sun_fog(light: Light, ray: Ray, reach: f32, vpx: vec2<u32>, salt: u32) -> FogPick {
    let rate = max(frame.fog_density, 1.0 / max(reach, 1.0));
    let covered = 1.0 - exp(-reach * rate);
    let t = min(-log(1.0 - fog_noise(vpx, salt) * covered) / rate, reach);
    let density = rate * exp(-t * rate) / covered;
    let p = ray.origin + ray.direction * t;
    let s = light_toward(light, p, vec3<f32>(0.0));
    let weight =
        fog_sigma(p) * fog_transmittance(ray.origin, ray.direction, t)
        * fog_phase(dot(ray.direction, s.direction)) * s.attenuation / density;
    let chance = traced_share(weight * luminance(light.radiance), vpx, salt + 4u);
    return FogPick(weight, chance, p, s.direction, s.t_max);
}

// The share of the pixels a light that adds `brightness` to the fog of a
// pixel is traced for: none when it is too faint to show, all from
// FOG_SURE_LIGHT, and zero too for the pixels the draw of `vpx` and `salt`
// leaves out. What is traced is divided by the share.
fn traced_share(brightness: f32, vpx: vec2<u32>, salt: u32) -> f32 {
    if brightness <= FOG_FAINT_LIGHT {
        return 0.0;
    }
    let share = min(brightness / FOG_SURE_LIGHT, 1.0);
    return select(0.0, share, fog_noise(vpx, salt) < share);
}

// The point of a local light's fog along the ray up to `reach`: one point of
// the stretch of the ray within the light's range, picked with a density
// that follows the inverse square falloff along the ray, so that the glow
// beside the lamp is found and not lost between samples.
fn local_fog(light: Light, ray: Ray, reach: f32, vpx: vec2<u32>, salt: u32) -> FogPick {
    let around = ray_sphere(
            ray.origin,
            ray.direction,
            light.position,
            light.range + light.source_radius,
        );
    if around.z == 0.0 || around.y <= 0.0 || around.x >= reach {
        return no_pick();
    }
    let jitter =
        (vec3<f32>(fog_noise(vpx, salt), fog_noise(vpx, salt + 1u), fog_noise(vpx, salt + 2u)) * 2.0
            - 1.0) * FOG_LIGHT_JITTER;
    let center = light.position + jitter * light.source_radius;
    let span = ray_sphere(ray.origin, ray.direction, center, light.range);
    let near = max(span.x, 0.0);
    let far = min(span.y, reach);
    if span.z == 0.0 || far <= near {
        return no_pick();
    }
    let along = dot(center - ray.origin, ray.direction);
    let apart = ray.origin + ray.direction * along - center;
    let width = sqrt(dot(apart, apart) + FOG_NEAR_SQUARED);
    let low = atan((near - along) / width) / width;
    let high = atan((far - along) / width) / width;
    let t = width * tan(width * mix(low, high, fog_noise(vpx, salt + 3u))) + along;
    let importance = 1.0 / (width * width + (t - along) * (t - along));
    let inverse_density = (high - low) / importance;
    let p = ray.origin + ray.direction * t;
    var placed = light;
    placed.position = center;
    let s = light_toward(placed, p, vec3<f32>(0.0));
    if !s.valid {
        return no_pick();
    }
    let weight =
        fog_sigma(p) * fog_transmittance(ray.origin, ray.direction, t) * ISOTROPIC_PHASE
        * s.attenuation * inverse_density;
    let chance = traced_share(weight * luminance(light.radiance), vpx, salt + 4u);
    return FogPick(weight, chance, p, s.direction, s.t_max);
}

// Writes the light the fog scatters along the ray of one half resolution
// pixel, tinted by the fog colour, and how far the ray reaches.
@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) thread_id: vec3<u32>) {
    if any(thread_id.xy >= visibility_extent()) {
        return;
    }
    let vpx = vec2<i32>(thread_id.xy);
    let px = fog_pixel(vpx);
    let reach = fog_reach(textureLoad(gbuffer_position, px, 0).w);
    let ray = pixel_ray(px);
    let cluster_base = cluster_base_of(px);
    var sum = vec3<f32>(0.0);
    for(var word = 0u; word < frame.light_words; word++) {
        var bits = clusters[cluster_base + word];
        while bits != 0u {
            let bit = firstTrailingBit(bits);
            bits &= ~(1u << bit);
            let index = word * 32u + bit;
            let light = lights[index];
            if (light.flags & FLAG_LIGHTS_SCENE) == 0u {
                continue;
            }
            var pick: FogPick;
            if light.kind == KIND_DIRECTIONAL {
                pick = sun_fog(light, ray, reach, thread_id.xy, 300u + index * 5u);
            } else {
                pick = local_fog(light, ray, reach, thread_id.xy, 300u + index * 5u);
            }
            if pick.chance > 0.0 {
                sum += light.radiance * (pick.weight * fog_visibility(light, pick) / pick.chance);
            }
        }
    }
    textureStore(fog_out, vpx, vec4<f32>(sum * frame.fog_color, reach));
}
