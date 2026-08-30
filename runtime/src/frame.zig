//! One frame's input, handed to the game so it never touches the platform.
//!
//! Passed by value. The window's lifecycle -- closing, resizing, focus -- is
//! handled by the loop before the game sees a frame.
//!
//! Thread safety: none.
const engine = @import("engine");

const platform = engine.platform;

pub const Frame = struct {
    /// Real seconds since the previous frame, already clamped to
    /// `timestep.max_frame_time`. Scale anything per-frame by this, never by a
    /// constant.
    dt: f32,
    /// Keys held and pointer state when this frame was polled. See
    /// `platform.Input`.
    input: platform.Input,
    /// True while the pointer is over an overlay widget. Ignore look and click
    /// input when set, or dragging a checkbox also swings the camera.
    ui_owns_mouse: bool,
    /// Whether the simulation is paused. The game still gets input, so the
    /// camera can be flown around a frozen scene.
    paused: bool,
    /// Whether the runtime is holding the pointer for mouse look this frame.
    ///
    /// `Input.delta` is only a look when this is set; with the pointer
    /// released the same movement is the user aiming at the overlay, and a game
    /// that turns the camera on it swings the view every time they reach for a
    /// checkbox. Always false when `Config.pointer_lock` is off.
    pointer_locked: bool,
};
