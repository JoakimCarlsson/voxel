//! The hash based random streams and the value noise the simulation draws on.

use voxel_math::Vec3;

/// The constant that separates a salt from the seed it decorrelates.
const GOLDEN: u32 = 0x9E37_79B9;

/// Mixes the bits of `value` into a well distributed 32 bit hash.
pub(crate) fn mix_bits(mut value: u32) -> u32 {
    value ^= value >> 16;
    value = value.wrapping_mul(0x7FEB_352D);
    value ^= value >> 15;
    value = value.wrapping_mul(0x846C_A68B);
    value ^= value >> 16;
    value
}

/// Returns a deterministic value in `[0, 1)` from `seed` and `salt`.
pub(crate) fn unit_random(seed: u32, salt: u32) -> f32 {
    (mix_bits(seed ^ mix_bits(salt.wrapping_add(GOLDEN))) >> 8) as f32 / 16_777_216.0
}

/// Linearly interpolates from `a` to `b` by `t`.
pub(crate) fn mix_float(a: f32, b: f32, t: f32) -> f32 {
    a + ((b - a) * t)
}

/// Returns the hashed lattice value in `[-1, 1)` at an integer grid point.
fn lattice(x: i32, y: i32, z: i32, salt: u32) -> f32 {
    let hashed = mix_bits(
        (x as u32).wrapping_mul(73_856_093)
            ^ (y as u32).wrapping_mul(19_349_663)
            ^ (z as u32).wrapping_mul(83_492_791)
            ^ mix_bits(salt),
    );
    ((hashed >> 8) as f32 / 8_388_608.0) - 1.0
}

/// Returns the analytic gradient of smooth 3D value noise at `point`.
fn noise_gradient(point: Vec3, salt: u32) -> Vec3 {
    let fx = point.x.floor();
    let fy = point.y.floor();
    let fz = point.z.floor();
    let x = fx as i32;
    let y = fy as i32;
    let z = fz as i32;
    let f = Vec3::new(point.x - fx, point.y - fy, point.z - fz);
    let u = Vec3::new(
        f.x * f.x * (3.0 - (2.0 * f.x)),
        f.y * f.y * (3.0 - (2.0 * f.y)),
        f.z * f.z * (3.0 - (2.0 * f.z)),
    );
    let du = Vec3::new(
        6.0 * f.x * (1.0 - f.x),
        6.0 * f.y * (1.0 - f.y),
        6.0 * f.z * (1.0 - f.z),
    );
    let (x1, y1, z1) = (x.wrapping_add(1), y.wrapping_add(1), z.wrapping_add(1));
    let a = lattice(x, y, z, salt);
    let b = lattice(x1, y, z, salt);
    let c = lattice(x, y1, z, salt);
    let d = lattice(x1, y1, z, salt);
    let e = lattice(x, y, z1, salt);
    let g = lattice(x1, y, z1, salt);
    let h = lattice(x, y1, z1, salt);
    let k = lattice(x1, y1, z1, salt);
    let k1 = b - a;
    let k2 = c - a;
    let k3 = e - a;
    let k4 = a - b - c + d;
    let k5 = a - c - e + h;
    let k6 = a - b - e + g;
    let k7 = -a + b + c - d + e - g - h + k;
    Vec3::new(
        du.x * (k1 + (k4 * u.y) + (k6 * u.z) + (k7 * u.y * u.z)),
        du.y * (k2 + (k5 * u.z) + (k4 * u.x) + (k7 * u.z * u.x)),
        du.z * (k3 + (k6 * u.x) + (k5 * u.y) + (k7 * u.x * u.y)),
    )
}

/// Returns a divergence free vector from the curl of three noise fields at
/// `point`.
pub(crate) fn curl_noise(point: Vec3) -> Vec3 {
    let first = noise_gradient(point, 1);
    let second = noise_gradient(point, 2);
    let third = noise_gradient(point, 3);
    Vec3::new(third.y - second.z, first.z - third.x, second.x - first.y)
}
