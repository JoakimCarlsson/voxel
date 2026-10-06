// The cover map: for each ground texel, the height of the highest thing
// above it, so weather can tell what is sheltered. Needs frame.wgsl.

const COVER_TOLERANCE: f32 = 0.06;
const COVER_PATH_STEPS: u32 = 96u;

// The cover height of the column at `xz`, or no cover outside the map.
fn cover_height(xz: vec2<f32>) -> f32 {
    let texel = frame.cover_extent / f32(COVER_MAP_SIZE);
    let coord = (xz - frame.cover_origin) / texel;
    if (any(coord < vec2<f32>(0.0)) || any(coord >= vec2<f32>(f32(COVER_MAP_SIZE)))) {
        return NO_COVER_HEIGHT;
    }
    return textureLoad(cover_map, vec2<i32>(coord), 0).x;
}

// 1 when the point just off the surface lies above the cover of its column, else 0.
fn cover_exposure(position: vec3<f32>, normal: vec3<f32>) -> f32 {
    let probe = position + normal * 0.12;
    return select(0.0, 1.0, probe.y >= cover_height(probe.xz) - COVER_TOLERANCE);
}
