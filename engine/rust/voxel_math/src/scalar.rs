//! Scalar helpers with the semantics of `std::min`, `std::max` and
//! `std::clamp`, which differ from the Rust methods for NaN and never panic.

/// Returns the larger value; `a` when the comparison is false, like `std::max`.
pub fn max(a: f32, b: f32) -> f32 {
    if a < b { b } else { a }
}

/// Returns the smaller value; `a` when the comparison is false, like `std::min`.
pub fn min(a: f32, b: f32) -> f32 {
    if b < a { b } else { a }
}

/// Limits `value` to `[low, high]` like `std::clamp`: the result is `value`
/// when neither bound is crossed, and nothing panics when `low > high`.
pub fn clamp(value: f32, low: f32, high: f32) -> f32 {
    if value < low {
        low
    } else if high < value {
        high
    } else {
        value
    }
}

/// Returns the smaller value like C++ `std::min(a, b)`.
pub fn cpp_min(a: f32, b: f32) -> f32 {
    min(a, b)
}

/// Returns the larger value like C++ `std::max(a, b)`.
pub fn cpp_max(a: f32, b: f32) -> f32 {
    max(a, b)
}

/// Clamps a value like C++ `std::clamp(value, low, high)`.
pub fn cpp_clamp(value: f32, low: f32, high: f32) -> f32 {
    clamp(value, low, high)
}

/// Picks `a` when `a < b`, otherwise `b`, as the C++ `Vec3` `min` does per
/// component; unlike [`min`] it returns `b` on ties and NaN.
pub(crate) fn select_lesser(a: f32, b: f32) -> f32 {
    if a < b { a } else { b }
}

/// Picks `a` when `a > b`, otherwise `b`, as the C++ `Vec3` `max` does per
/// component; unlike [`max`] it returns `b` on ties and NaN.
pub(crate) fn select_greater(a: f32, b: f32) -> f32 {
    if a > b { a } else { b }
}
