//! One platform type and one renderer type, chosen at compile time.
//!
//! Both are comptime parameters of `run`, so a backend missing a method is a
//! compile error at the call site and every call into it inlines. A backend
//! selected through a vtable would compile and run correctly and cost a frame;
//! see AGENTS.md invariant 23.
//!
//! Thread safety: none.
const builtin = @import("builtin");
const engine = @import("engine");

pub const Backend = struct {
    Platform: type,
    Renderer: type,

    /// No window, no driver, and a run that ends after
    /// `Headless.default_frames` frames. Available on every target.
    pub const headless: Backend = .{
        .Platform = engine.Headless,
        .Renderer = engine.NullRenderer,
    };

    /// The platform's own window and the Vulkan renderer, where the target has
    /// them. Falls back to `headless` where it does not, so `run(.native, ...)`
    /// compiles everywhere.
    pub const native: Backend = if (builtin.os.tag == .windows)
        .{ .Platform = engine.window.Window, .Renderer = engine.Gpu }
    else
        headless;
};
