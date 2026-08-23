//! A Win32 window, and the input polled from it.
//!
//! Windows only. The Win32 entry points are declared here directly, so the
//! project needs no windowing library.
//!
//! # It does not draw
//!
//! Presenting belongs to `Gpu`: the window hands over `handles`, from which a
//! `VK_KHR_win32_surface` is created, and never touches the pixels again. What
//! is left here is creation, sizing and input.
//!
//! # Input
//!
//! Polled, not event-driven: `isDown` reads current key state, `mousePos` and
//! `mouseDelta` read the cursor. `pump` must be called once per frame to service
//! the message queue, and returns false when the window wants to close.
//!
//! There is one window per process; the close flag is file-scope state.
//!
//! Thread safety: none. Call from the thread that created the window.
const std = @import("std");
const builtin = @import("builtin");
const windows = std.os.windows;

// Only the handle types come from std; the scalar typedefs are spelled out here
// so the extern signatures stay plain integers rather than std's checked `Bool`
// wrapper, which does not compare against 0.
const HINSTANCE = windows.HINSTANCE;
const HWND = windows.HWND;

const BOOL = i32;
const DWORD = u32;
const UINT = u32;
const WPARAM = usize;
const LPARAM = isize;
const LRESULT = isize;

const POINT = extern struct { x: i32 = 0, y: i32 = 0 };
const RECT = extern struct { left: i32 = 0, top: i32 = 0, right: i32 = 0, bottom: i32 = 0 };

const WNDPROC = *const fn (HWND, UINT, WPARAM, LPARAM) callconv(.winapi) LRESULT;

const WNDCLASSEXA = extern struct {
    cbSize: UINT,
    style: UINT,
    lpfnWndProc: WNDPROC,
    cbClsExtra: i32,
    cbWndExtra: i32,
    hInstance: HINSTANCE,
    hIcon: ?*anyopaque,
    hCursor: ?*anyopaque,
    hbrBackground: ?*anyopaque,
    lpszMenuName: ?[*:0]const u8,
    lpszClassName: [*:0]const u8,
    hIconSm: ?*anyopaque,
};

const MSG = extern struct {
    hwnd: ?HWND,
    message: UINT,
    wParam: WPARAM,
    lParam: LPARAM,
    time: DWORD,
    pt: POINT,
    lPrivate: DWORD,
};

extern "user32" fn RegisterClassExA(*const WNDCLASSEXA) callconv(.winapi) u16;
extern "user32" fn CreateWindowExA(
    DWORD,
    [*:0]const u8,
    [*:0]const u8,
    DWORD,
    i32,
    i32,
    i32,
    i32,
    ?HWND,
    ?*anyopaque,
    ?HINSTANCE,
    ?*anyopaque,
) callconv(.winapi) ?HWND;
extern "user32" fn DefWindowProcA(HWND, UINT, WPARAM, LPARAM) callconv(.winapi) LRESULT;
extern "user32" fn PeekMessageA(*MSG, ?HWND, UINT, UINT, UINT) callconv(.winapi) BOOL;
extern "user32" fn TranslateMessage(*const MSG) callconv(.winapi) BOOL;
extern "user32" fn DispatchMessageA(*const MSG) callconv(.winapi) LRESULT;
extern "user32" fn ShowWindow(HWND, i32) callconv(.winapi) BOOL;
extern "user32" fn DestroyWindow(HWND) callconv(.winapi) BOOL;
extern "user32" fn PostQuitMessage(i32) callconv(.winapi) void;
extern "user32" fn GetAsyncKeyState(i32) callconv(.winapi) i16;
extern "user32" fn GetClientRect(HWND, *RECT) callconv(.winapi) BOOL;
extern "user32" fn GetCursorPos(*POINT) callconv(.winapi) BOOL;
extern "user32" fn ScreenToClient(HWND, *POINT) callconv(.winapi) BOOL;
extern "user32" fn SetWindowTextA(HWND, [*:0]const u8) callconv(.winapi) BOOL;
extern "user32" fn LoadCursorA(?HINSTANCE, usize) callconv(.winapi) ?*anyopaque;

extern "kernel32" fn GetModuleHandleA(?[*:0]const u8) callconv(.winapi) ?HINSTANCE;

const WS_OVERLAPPEDWINDOW: DWORD = 0x00CF0000;
const SW_SHOW: i32 = 5;
const PM_REMOVE: UINT = 1;
const WM_DESTROY: UINT = 0x0002;
const WM_CLOSE: UINT = 0x0010;
const WM_QUIT: UINT = 0x0012;
const IDC_ARROW: usize = 32512;
const CW_USEDEFAULT: i32 = @bitCast(@as(u32, 0x80000000));

/// Windows virtual key codes for the keys this engine reads.
pub const Key = struct {
    pub const escape: i32 = 0x1B;
    pub const space: i32 = 0x20;
    pub const left: i32 = 0x25;
    pub const up: i32 = 0x26;
    pub const right: i32 = 0x27;
    pub const down: i32 = 0x28;
    pub const shift: i32 = 0x10;
    pub const control: i32 = 0x11;
    pub const lbutton: i32 = 0x01;
    pub const rbutton: i32 = 0x02;
    pub const a: i32 = 'A';
    pub const d: i32 = 'D';
    pub const f: i32 = 'F';
    pub const r: i32 = 'R';
    pub const s: i32 = 'S';
    pub const w: i32 = 'W';
    pub const p: i32 = 'P';
    /// VK_F1
    pub const f1: i32 = 0x70;
};

/// Set by the window procedure when the window is closing, read by `pump`.
/// File-scope because there is one window per process.
var quit_requested: bool = false;

fn wndProc(hwnd: HWND, msg: UINT, wparam: WPARAM, lparam: LPARAM) callconv(.winapi) LRESULT {
    switch (msg) {
        WM_CLOSE, WM_DESTROY => {
            quit_requested = true;
            PostQuitMessage(0);
            return 0;
        },
        else => return DefWindowProcA(hwnd, msg, wparam, lparam),
    }
}

pub const Window = struct {
    hwnd: HWND,
    hinstance: HINSTANCE,
    /// Cursor position last frame, for mouse look.
    last_cursor: POINT = .{},
    have_cursor: bool = false,
    /// Resolution the pointer is reported in. The renderer decides it, so the
    /// window is told rather than asked; see `setPointerSpace`.
    pointer_w: u32,
    pointer_h: u32,

    pub const Error = error{ RegisterClassFailed, CreateWindowFailed };

    /// Native handles a Vulkan surface is created from.
    pub const Handles = struct {
        hinstance: *anyopaque,
        hwnd: *anyopaque,
    };

    /// Create and show a window.
    ///
    ///   title:              window title
    ///   window_w, window_h: initial outer size in pixels
    ///
    /// Errors: the window class could not be registered, or the window could
    /// not be created.
    pub fn open(title: [*:0]const u8, window_w: i32, window_h: i32) Error!Window {
        const instance = GetModuleHandleA(null).?;

        const class = WNDCLASSEXA{
            .cbSize = @sizeOf(WNDCLASSEXA),
            .style = 0,
            .lpfnWndProc = &wndProc,
            .cbClsExtra = 0,
            .cbWndExtra = 0,
            .hInstance = instance,
            .hIcon = null,
            .hCursor = LoadCursorA(null, IDC_ARROW),
            .hbrBackground = null,
            .lpszMenuName = null,
            .lpszClassName = "voxel_destruction_window",
            .hIconSm = null,
        };
        if (RegisterClassExA(&class) == 0) return error.RegisterClassFailed;

        const hwnd = CreateWindowExA(
            0,
            "voxel_destruction_window",
            title,
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            window_w,
            window_h,
            null,
            null,
            instance,
            null,
        ) orelse return error.CreateWindowFailed;

        _ = ShowWindow(hwnd, SW_SHOW);
        return .{
            .hwnd = hwnd,
            .hinstance = instance,
            .pointer_w = @intCast(@max(window_w, 1)),
            .pointer_h = @intCast(@max(window_h, 1)),
        };
    }

    /// Destroy the window.
    pub fn close(self: *Window) void {
        _ = DestroyWindow(self.hwnd);
        self.* = undefined;
    }

    /// Handles for `Gpu.Surface`.
    pub fn handles(self: *const Window) Handles {
        return .{ .hinstance = @ptrCast(self.hinstance), .hwnd = @ptrCast(self.hwnd) };
    }

    /// Service the message queue. Returns false once the window should close.
    ///
    /// Must be called once per frame; without it the window stops responding.
    pub fn pump(self: *Window) bool {
        _ = self;
        var msg: MSG = undefined;
        while (PeekMessageA(&msg, null, 0, 0, PM_REMOVE) != 0) {
            if (msg.message == WM_QUIT) quit_requested = true;
            _ = TranslateMessage(&msg);
            _ = DispatchMessageA(&msg);
        }
        return !quit_requested;
    }

    /// Whether a virtual key is currently held. See `Key`.
    pub fn isDown(_: *const Window, key: i32) bool {
        // High bit set means currently held.
        return (GetAsyncKeyState(key) & @as(i16, @bitCast(@as(u16, 0x8000)))) != 0;
    }

    /// Cursor movement in screen pixels since the previous call.
    ///
    /// Returns zero on the first call, since there is no previous position, and
    /// zero if the cursor position is unavailable. Call at most once per frame:
    /// each call consumes the delta.
    pub fn mouseDelta(self: *Window) struct { dx: f32, dy: f32 } {
        var p: POINT = .{};
        if (GetCursorPos(&p) == 0) return .{ .dx = 0, .dy = 0 };
        defer {
            self.last_cursor = p;
            self.have_cursor = true;
        }
        if (!self.have_cursor) return .{ .dx = 0, .dy = 0 };
        return .{
            .dx = @floatFromInt(p.x - self.last_cursor.x),
            .dy = @floatFromInt(p.y - self.last_cursor.y),
        };
    }

    /// Set the resolution `mousePos` reports in.
    ///
    /// The debug UI is drawn at client resolution and the scene at a fraction
    /// of it, so "where is the pointer" has two possible answers. The caller
    /// picks the one its widgets live in.
    pub fn setPointerSpace(self: *Window, w: u32, h: u32) void {
        self.pointer_w = @max(w, 1);
        self.pointer_h = @max(h, 1);
    }

    /// Cursor position in the pointer space set by `setPointerSpace`, or null
    /// when it is outside the window.
    pub fn mousePos(self: *const Window) ?struct { x: i32, y: i32 } {
        var p: POINT = .{};
        if (GetCursorPos(&p) == 0) return null;
        if (ScreenToClient(self.hwnd, &p) == 0) return null;

        var rect: RECT = .{};
        if (GetClientRect(self.hwnd, &rect) == 0) return null;
        const cw = rect.right - rect.left;
        const ch = rect.bottom - rect.top;
        if (cw <= 0 or ch <= 0) return null;
        if (p.x < 0 or p.y < 0 or p.x >= cw or p.y >= ch) return null;

        return .{
            .x = @divTrunc(p.x * @as(i32, @intCast(self.pointer_w)), cw),
            .y = @divTrunc(p.y * @as(i32, @intCast(self.pointer_h)), ch),
        };
    }

    /// Replace the window title.
    pub fn setTitle(self: *Window, title: [*:0]const u8) void {
        _ = SetWindowTextA(self.hwnd, title);
    }

    pub const Size = struct { w: u32, h: u32 };

    /// Client area size in pixels, or null when the window has none, which is
    /// the case while minimised.
    pub fn clientSize(self: *const Window) ?Size {
        var rect: RECT = .{};
        if (GetClientRect(self.hwnd, &rect) == 0) return null;
        const w = rect.right - rect.left;
        const h = rect.bottom - rect.top;
        if (w <= 0 or h <= 0) return null;
        return .{ .w = @intCast(w), .h = @intCast(h) };
    }
};

test "window module only builds on windows" {
    // Nothing to test headlessly; this keeps the module referenced so it is
    // type-checked by `zig build test` on Windows.
    try std.testing.expect(builtin.os.tag == .windows);
}
