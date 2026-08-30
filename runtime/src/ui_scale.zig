//! Choosing the overlay's pixel scale for a window size.
//!
//! Thread safety: none.
const std = @import("std");

/// Window height one step of `Ui.theme.scale` covers, in pixels.
pub const reference_height: u32 = 540;

/// Largest scale `forHeight` will return.
pub const max_scale: u32 = 6;

/// Overlay pixel scale for a window `height` pixels tall.
///
/// One step per `reference_height`, rounded to nearest and clamped to
/// `[1, max_scale]`. `Config.ui_scale` overrides it, and the overlay lowers
/// whichever it is given until its content fits.
pub fn forHeight(height: u32) u32 {
    const steps = (height + reference_height / 2) / reference_height;
    return std.math.clamp(steps, 1, max_scale);
}

// -- tests -------------------------------------------------------------------

const testing = std.testing;

test "the scale rises with height and stays within its bounds" {
    try testing.expectEqual(@as(u32, 1), forHeight(1));
    try testing.expectEqual(@as(u32, 1), forHeight(reference_height));
    try testing.expectEqual(@as(u32, 2), forHeight(reference_height * 2));
    try testing.expectEqual(max_scale, forHeight(reference_height * 100));
}
