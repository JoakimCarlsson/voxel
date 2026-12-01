//! Vector, basis and transform arithmetic of the engine, evaluated in the
//! same order so that results match bit for bit.

mod aabb;
mod basis;
mod mat4;
pub mod projection;
mod quat;
mod scalar;
mod vec3;

pub use aabb::Aabb;
pub use basis::{Basis, Transform};
pub use mat4::Mat4;
pub use quat::Quat;
pub use scalar::{
    ceil_to_i32, clamp, floor_to_i32, max, min, select_clamp, select_max, select_min,
};
pub use vec3::Vec3;
