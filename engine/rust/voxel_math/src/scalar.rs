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
