// Marches a view ray through the cloud layer for each half resolution pixel
// that has sky near it: a cell with no tile of the cloud mask marked around
// its own lies at least eight cells from the nearest sky, shows in nothing
// the resolve or the composite read for a pixel of sky, and is left clear.
// Needs frame.wgsl, noise.wgsl, atmosphere.wgsl and clouds.wgsl.

@group(1) @binding(4) var cloud_light: texture_storage_2d<rgba16float, write>;
@group(1) @binding(5) var cloud_sky_visibility: texture_storage_2d<rgba16float, write>;
@group(1) @binding(6) var cloud_mask: texture_2d<u32>;

// Cells along a side of a tile of the cloud mask.
const CLOUD_TILE: u32 = 8u;

const CLOUD_MIN_STEPS: u32 = 48u;
const CLOUD_MAX_STEPS: u32 = 96u;
const CLOUD_STOP_TRANSMITTANCE: f32 = 0.01;
const CLOUD_HAZE_STEPS: u32 = 4u;

fn cloud_extent() -> vec2<u32> {
    return (frame.extent + CLOUD_SCALE - 1u) / CLOUD_SCALE;
}

fn cloud_view_direction(cell: vec2<u32>) -> vec3<f32> {
    let pixel = vec2<f32>(cell * CLOUD_SCALE) + f32(CLOUD_SCALE) * 0.5;
    let ndc = pixel / vec2<f32>(frame.extent) * 2.0 - 1.0;
    return camera_ray(vec2<f32>(ndc.x, -ndc.y)).direction;
}

fn air_transmittance(origin: vec3<f32>, direction: vec3<f32>, distance_km: f32) -> vec3<f32> {
    let step_length = distance_km / f32(CLOUD_HAZE_STEPS);
    var depth = vec3<f32>(0.0);
    for (var index = 0u; index < CLOUD_HAZE_STEPS; index++) {
        let p = origin + direction * (step_length * (f32(index) + 0.5));
        depth += atmosphere_extinction(atmosphere_density(length(p) - frame.atmosphere_ground)) * step_length;
    }
    return exp(-depth);
}

// Whether the tile of `cell` in the cloud mask or one of the eight around it shows sky.
fn sky_near(cell: vec2<u32>) -> bool {
    let tile = vec2<i32>(cell / CLOUD_TILE);
    let last = vec2<i32>(textureDimensions(cloud_mask)) - 1;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let tap = tile + vec2<i32>(x, y);
            if (all(tap >= vec2<i32>(0)) && all(tap <= last) && textureLoad(cloud_mask, tap, 0).x != 0u) {
                return true;
            }
        }
    }
    return false;
}

@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) thread_id: vec3<u32>) {
    let cell = thread_id.xy;
    if (any(cell >= cloud_extent())) {
        return;
    }
    let store_cell = vec2<i32>(cell);
    textureStore(cloud_light, store_cell, vec4<f32>(0.0, 0.0, 0.0, 1.0));
    textureStore(cloud_sky_visibility, store_cell, vec4<f32>(1.0, 1.0, 1.0, 0.0));
    if (!sky_near(cell)) {
        return;
    }
    let direction = cloud_view_direction(cell);
    let camera_altitude_km = frame.sky_altitude;
    let origin = vec3<f32>(0.0, frame.atmosphere_ground + camera_altitude_km, 0.0);
    let radius = origin.y;
    let mu = direction.y;
    let bottom_radius = frame.atmosphere_ground + frame.cloud_bottom;
    let top_radius = bottom_radius + frame.cloud_thickness;
    if (radius >= top_radius || atmosphere_ground_distance(radius, mu) >= 0.0) {
        return;
    }
    let enter_km = select(0.0, cloud_sphere_exit(radius, mu, bottom_radius), radius < bottom_radius);
    let exit_km = cloud_sphere_exit(radius, mu, top_radius);
    let max_km = CLOUD_MAX_DISTANCE_M * 0.001;
    if (enter_km >= max_km) {
        return;
    }
    let end_km = min(exit_km, max_km);
    let steps = u32(mix(f32(CLOUD_MAX_STEPS), f32(CLOUD_MIN_STEPS), saturate(mu * 2.0)));
    let step_km = (end_km - enter_km) / f32(steps);
    let step_m = step_km * 1000.0;
    let jitter = rand2(cell, 11u).x;

    let entry = origin + direction * enter_km;
    var light_radiance: array<vec3<f32>, 4>;
    for (var l = 0u; l < frame.sky_light_count; l++) {
        light_radiance[l] = frame.sky_light_radiance[l].rgb
            * atmosphere_light_transmittance(entry, frame.sky_light_direction[l].xyz);
    }
    let camera_ground = vec3<f32>(frame.camera_position.x, 0.0, frame.camera_position.z);

    var radiance = vec3<f32>(0.0);
    var transmittance = 1.0;
    var depth_sum = 0.0;
    var depth_weight = 0.0;
    for (var index = 0u; index < steps; index++) {
        let t_km = enter_km + step_km * (f32(index) + jitter);
        let p = origin + direction * t_km;
        let altitude_km = length(p) - frame.atmosphere_ground;
        let height = cloud_layer_height(altitude_km);
        let t_m = t_km * 1000.0;
        let flat_position = camera_ground + direction * t_m;
        let position = vec3<f32>(flat_position.x, altitude_km * 1000.0, flat_position.z);
        let fade = saturate(2.0 - 2.0 * t_m / CLOUD_MAX_DISTANCE_M);
        let density = cloud_density(position, height, true) * fade;
        if (density <= 0.0) {
            continue;
        }
        let extinction = cloud_extinction(density);
        var scattering = frame.ambient * (frame.cloud_ambient_scale * mix(0.2, 1.0, height));
        for (var l = 0u; l < frame.sky_light_count; l++) {
            let towards = frame.sky_light_direction[l].xyz;
            if (dot(light_radiance[l], light_radiance[l]) <= 0.0) {
                continue;
            }
            let light_depth = cloud_light_depth(position, position.y, towards);
            let cosine = dot(direction, towards);
            var scale = 1.0;
            for (var octave = 0u; octave < CLOUD_OCTAVES; octave++) {
                scattering += light_radiance[l] * (frame.cloud_sun_scale * scale)
                    * exp(-light_depth * scale) * cloud_phase(cosine, scale);
                scale *= 0.5;
            }
        }
        let step_transmittance = exp(-extinction * step_m);
        radiance += transmittance * scattering * (1.0 - step_transmittance);
        depth_sum += transmittance * t_km;
        depth_weight += transmittance;
        transmittance *= step_transmittance;
        if (transmittance < CLOUD_STOP_TRANSMITTANCE) {
            break;
        }
    }
    if (depth_weight <= 0.0) {
        return;
    }
    let cloud_km = depth_sum / depth_weight;
    var air = vec3<f32>(1.0);
    var haze = vec3<f32>(0.0);
    if (frame.sky_model == SKY_MODEL_PHYSICAL) {
        air = air_transmittance(origin, direction, cloud_km);
        let full = atmosphere_light_transmittance(origin, direction);
        haze = saturate((1.0 - air) / max(1.0 - full, vec3<f32>(1e-4)));
    }
    textureStore(cloud_light, store_cell, vec4<f32>(radiance * air, transmittance));
    textureStore(cloud_sky_visibility, store_cell, vec4<f32>(transmittance + (1.0 - transmittance) * haze, cloud_km));
}
