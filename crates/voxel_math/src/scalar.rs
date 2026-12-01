//! Scalar helpers with the semantics of `std::min`, `std::max` and
//! `std::clamp`, which differ from the Rust methods for NaN and never panic.

/// Returns the larger value; `a` when the comparison is false, like `std::max`.
#[inline]
pub fn max(a: f32, b: f32) -> f32 {
    if a < b { b } else { a }
}

/// Returns the smaller value; `a` when the comparison is false, like `std::min`.
#[inline]
pub fn min(a: f32, b: f32) -> f32 {
    if b < a { b } else { a }
}

/// Limits `value` to `[low, high]` like `std::clamp`: the result is `value`
/// when neither bound is crossed, and nothing panics when `low > high`.
#[inline]
pub fn clamp(value: f32, low: f32, high: f32) -> f32 {
    if value < low {
        low
    } else if high < value {
        high
    } else {
        value
    }
}

/// Returns the smaller value like `std::min(a, b)`.
#[inline]
pub fn select_min(a: f32, b: f32) -> f32 {
    min(a, b)
}

/// Returns the larger value like `std::max(a, b)`.
#[inline]
pub fn select_max(a: f32, b: f32) -> f32 {
    max(a, b)
}

/// Clamps a value like `std::clamp(value, low, high)`.
#[inline]
pub fn select_clamp(value: f32, low: f32, high: f32) -> f32 {
    clamp(value, low, high)
}

/// The largest whole number not above `value`, as `value.floor() as i32`
/// gives it, without a call into a mathematics library: the value is cut
/// towards zero and one is taken off when that went up. Out of range it is
/// the nearest `i32`, and zero for NaN.
#[inline]
pub fn floor_to_i32(value: f32) -> i32 {
    let cut = value as i32;
    cut.saturating_sub(i32::from(cut as f32 > value))
}

/// The smallest whole number not below `value`, as `value.ceil() as i32`
/// gives it, without a call into a mathematics library. Out of range it is
/// the nearest `i32`, and zero for NaN.
#[inline]
pub fn ceil_to_i32(value: f32) -> i32 {
    let cut = value as i32;
    cut.saturating_add(i32::from((cut as f32) < value))
}

/// Picks `a` when `a < b`, otherwise `b`, as `Vec3` `min` does per
/// component; unlike [`min`] it returns `b` on ties and NaN.
#[inline]
pub(crate) fn select_lesser(a: f32, b: f32) -> f32 {
    if a < b { a } else { b }
}

/// Picks `a` when `a > b`, otherwise `b`, as `Vec3` `max` does per
/// component; unlike [`max`] it returns `b` on ties and NaN.
#[inline]
pub(crate) fn select_greater(a: f32, b: f32) -> f32 {
    if a > b { a } else { b }
}
