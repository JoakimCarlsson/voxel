// Transmittance through the volume of smoke densities the particle upload
// builds. Needs frame.wgsl.

const PARTICLE_VOLUME_STEPS: u32 = 48u;
const PARTICLE_COARSE_STEPS: u32 = 12u;

fn particle_volume_present() -> bool {
    return frame.volume_dims.x != 0u;
}

fn particle_density_cell(cell: vec3<i32>) -> f32 {
    if (any(cell < vec3<i32>(0)) || any(cell >= vec3<i32>(frame.volume_dims))) {
        return 0.0;
    }
    let dims = frame.volume_dims;
    return bitcast<f32>(aux_words[frame.density_base + u32(cell.x) + dims.x * (u32(cell.y) + dims.y * u32(cell.z))]);
}

fn particle_density_at(p: vec3<f32>) -> f32 {
    let g = (p - frame.volume_origin) / frame.volume_cell;
    let base = vec3<i32>(floor(g));
    let f = g - vec3<f32>(base);
    var sum = 0.0;
    for (var corner = 0u; corner < 8u; corner++) {
        let offset = vec3<i32>(i32(corner & 1u), i32((corner >> 1u) & 1u), i32((corner >> 2u) & 1u));
        let w = mix(1.0 - f, f, vec3<f32>(offset));
        sum += particle_density_cell(base + offset) * w.x * w.y * w.z;
    }
    return sum;
}

fn particle_transmittance(p: vec3<f32>, direction: vec3<f32>, t_max: f32, start: f32) -> f32 {
    if (!particle_volume_present()) {
        return 1.0;
    }
    let cell = frame.volume_cell;
    let low = frame.volume_origin;
    let high = low + vec3<f32>(frame.volume_dims - 1u) * cell;
    let dir = nonzero_direction(direction);
    let inv = 1.0 / dir;
    let t0 = (low - p) * inv;
    let t1 = (high - p) * inv;
    let near_t = min(t0, t1);
    let far_t = max(t0, t1);
    let t_enter = max(max(max(near_t.x, near_t.y), near_t.z), start);
    let t_exit = min(min(min(far_t.x, far_t.y), far_t.z), t_max);
    if (t_enter >= t_exit) {
        return 1.0;
    }
    var optical = 0.0;
    var t = t_enter + cell * 0.5;
    for (var i = 0u; i < PARTICLE_VOLUME_STEPS && t < t_exit; i++) {
        optical += particle_density_at(p + direction * t);
        t += cell;
    }
    return exp(-optical * cell);
}

fn particle_transmittance_coarse(p: vec3<f32>, direction: vec3<f32>, t_max: f32) -> f32 {
    if (!particle_volume_present()) {
        return 1.0;
    }
    let stride = frame.volume_cell * 2.0;
    let low = frame.volume_origin;
    let high = low + vec3<f32>(frame.volume_dims - 1u) * frame.volume_cell;
    let dir = nonzero_direction(direction);
    let inv = 1.0 / dir;
    let t0 = (low - p) * inv;
    let t1 = (high - p) * inv;
    let t_enter = max(max(max(min(t0.x, t1.x), min(t0.y, t1.y)), min(t0.z, t1.z)), 0.0);
    let t_exit = min(min(min(max(t0.x, t1.x), max(t0.y, t1.y)), max(t0.z, t1.z)), t_max);
    if (t_enter >= t_exit) {
        return 1.0;
    }
    var optical = 0.0;
    var t = t_enter + stride * 0.5;
    for (var i = 0u; i < PARTICLE_COARSE_STEPS && t < t_exit; i++) {
        let g = (p + direction * t - frame.volume_origin) / frame.volume_cell;
        optical += particle_density_cell(vec3<i32>(round(g)));
        t += stride;
    }
    return exp(-optical * stride);
}
