// Single-scattering sky: Rayleigh, Mie and ozone along a view ray, lit by the
// frame's sky lights. Distances are kilometres. Needs frame.wgsl.

const ATMOSPHERE_OZONE_CENTRE_KM: f32 = 25.0;
const ATMOSPHERE_OZONE_HALF_WIDTH_KM: f32 = 15.0;
const ATMOSPHERE_SKY_GAIN: f32 = 6.0;
const ATMOSPHERE_VIEW_STEPS: u32 = 16u;
const ATMOSPHERE_LIGHT_STEPS: u32 = 6u;

struct AtmosphereDensity {
    rayleigh: f32,
    mie: f32,
    ozone: f32,
}

struct AtmosphereView {
    radiance: vec3<f32>,
    transmittance: vec3<f32>,
}

fn atmosphere_density(altitude: f32) -> AtmosphereDensity {
    return AtmosphereDensity(
        exp(-altitude / frame.atmosphere_rayleigh_height),
        exp(-altitude / frame.atmosphere_mie_height),
        max(0.0, 1.0 - abs(altitude - ATMOSPHERE_OZONE_CENTRE_KM) / ATMOSPHERE_OZONE_HALF_WIDTH_KM),
    );
}

fn atmosphere_extinction(density: AtmosphereDensity) -> vec3<f32> {
    return frame.atmosphere_rayleigh * density.rayleigh
        + frame.atmosphere_mie_extinction * density.mie
        + frame.atmosphere_ozone * density.ozone;
}

fn atmosphere_ground_distance(radius: f32, mu: f32) -> f32 {
    if (mu >= 0.0) {
        return -1.0;
    }
    let height = radius - frame.atmosphere_ground;
    let projected = radius * mu;
    let discriminant = projected * projected - height * (radius + frame.atmosphere_ground);
    if (discriminant < 0.0) {
        return -1.0;
    }
    return -projected - sqrt(discriminant);
}

fn atmosphere_top_distance(radius: f32, mu: f32) -> f32 {
    let projected = radius * mu;
    let discriminant = projected * projected + (frame.atmosphere_top - radius) * (frame.atmosphere_top + radius);
    return max(-projected + sqrt(max(discriminant, 0.0)), 0.0);
}

fn atmosphere_light_transmittance(origin: vec3<f32>, direction: vec3<f32>) -> vec3<f32> {
    let radius = length(origin);
    let mu = dot(origin, direction) / radius;
    if (atmosphere_ground_distance(radius, mu) >= 0.0) {
        return vec3<f32>(0.0);
    }
    let step_length = atmosphere_top_distance(radius, mu) / f32(ATMOSPHERE_LIGHT_STEPS);
    var depth = vec3<f32>(0.0);
    for (var index = 0u; index < ATMOSPHERE_LIGHT_STEPS; index++) {
        let p = origin + direction * (step_length * (f32(index) + 0.5));
        depth += atmosphere_extinction(atmosphere_density(length(p) - frame.atmosphere_ground)) * step_length;
    }
    return exp(-depth);
}

fn atmosphere_rayleigh_phase(mu: f32) -> f32 {
    return 3.0 / (16.0 * PI) * (1.0 + mu * mu);
}

fn atmosphere_mie_phase(mu: f32) -> f32 {
    let g = frame.atmosphere_mie_g;
    let g2 = g * g;
    let denominator = 1.0 + g2 - 2.0 * g * mu;
    return 3.0 / (8.0 * PI) * (1.0 - g2) * (1.0 + mu * mu) / ((2.0 + g2) * denominator * sqrt(denominator));
}

fn atmosphere_ground_irradiance(position: vec3<f32>) -> vec3<f32> {
    let normal = normalize(position);
    var irradiance = vec3<f32>(0.0);
    for (var i = 0u; i < frame.sky_light_count; i++) {
        let direction = frame.sky_light_direction[i].xyz;
        let cosine = dot(normal, direction);
        if (cosine > 0.0) {
            irradiance += frame.sky_light_radiance[i].rgb * atmosphere_light_transmittance(position, direction) * cosine;
        }
    }
    return irradiance;
}

fn atmosphere_view(direction: vec3<f32>) -> AtmosphereView {
    let origin = vec3<f32>(0.0, frame.atmosphere_ground + frame.sky_altitude, 0.0);
    let radius = origin.y;
    let mu = direction.y;
    let ground = atmosphere_ground_distance(radius, mu);
    let hits_ground = ground >= 0.0;
    let distance = select(atmosphere_top_distance(radius, mu), ground, hits_ground);
    var view: AtmosphereView;
    view.radiance = vec3<f32>(0.0);
    view.transmittance = vec3<f32>(1.0);
    var previous = 0.0;
    for (var index = 0u; index < ATMOSPHERE_VIEW_STEPS; index++) {
        let u = f32(index + 1u) / f32(ATMOSPHERE_VIEW_STEPS);
        let t = distance * u * u;
        let step_length = t - previous;
        let p = origin + direction * (previous + step_length * 0.5);
        previous = t;
        let density = atmosphere_density(length(p) - frame.atmosphere_ground);
        let extinction = atmosphere_extinction(density);
        var scattering = vec3<f32>(0.0);
        for (var i = 0u; i < frame.sky_light_count; i++) {
            let light_direction = frame.sky_light_direction[i].xyz;
            let cosine = dot(direction, light_direction);
            let lit = frame.sky_light_radiance[i].rgb * atmosphere_light_transmittance(p, light_direction);
            scattering += lit * (frame.atmosphere_rayleigh * (density.rayleigh * atmosphere_rayleigh_phase(cosine))
                + frame.atmosphere_mie_scattering * density.mie * atmosphere_mie_phase(cosine));
        }
        let step_transmittance = exp(-extinction * step_length);
        view.radiance += view.transmittance * scattering * (1.0 - step_transmittance) / max(extinction, vec3<f32>(1e-9));
        view.transmittance *= step_transmittance;
    }
    view.radiance *= ATMOSPHERE_SKY_GAIN;
    if (hits_ground) {
        let p = origin + direction * distance;
        view.radiance += view.transmittance * frame.sky_ground * atmosphere_ground_irradiance(p) / PI;
        view.transmittance = vec3<f32>(0.0);
    }
    return view;
}
