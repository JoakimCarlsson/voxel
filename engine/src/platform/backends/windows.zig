//! A Win32 window, and the input polled from it.
//!
//! Windows only. The Win32 entry points are declared here directly, so the
//! project needs no windowing library.
//!
//! This is one implementation of the seam in `platform.zig`; `Headless.zig` is
//! the other. Everything it hands out -- `platform.Input`, `platform.Size`,
//! `platform.Handles` -- is that module's, so nothing above the seam sees a
//! Win32 type.
//!
//! # It does not draw
//!
//! Presenting belongs to the renderer: the window hands over `handles`, from
//! which a `VK_KHR_win32_surface` is created, and never touches the pixels
//! again. What is left here is creation, sizing and input.
//!
//! # Input
//!
//! Polled, not event-driven: `poll` samples key state and the cursor once and
//! returns a snapshot. `pump` must be called once per frame to service the
//! message queue, and returns false when the window wants to close.
//!
//! There is one window per process; the close flag is file-scope state.
//!
//! Thread safety: none. Call from the thread that created the window.
const std = @import("std");
const builtin = @import("builtin");
const platform = @import("../platform.zig");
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
extern "user32" fn AdjustWindowRect(*RECT, DWORD, BOOL) callconv(.winapi) BOOL;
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

/// Windows virtual key code for each `platform.Key`.
///
/// Order follows the enum, and `vk` indexes it with `@intFromEnum`, so a key
/// added there without a code here fails to compile.
const key_codes = blk: {
    const keys = std.enums.values(platform.Key);
    var codes: [keys.len]i32 = undefined;
    for (keys, 0..) |key, i| codes[i] = switch (key) {
        .escape => 0x1B,
        .space => 0x20,
        .left => 0x25,
        .up => 0x26,
        .right => 0x27,
        .down => 0x28,
        .shift => 0x10,
        .control => 0x11,
        .lmb => 0x01,
        .rmb => 0x02,
        .f1 => 0x70,
        .a => 'A',
        .c => 'C',
        .d => 'D',
        .f => 'F',
        .g => 'G',
        .r => 'R',
        .s => 'S',
        .w => 'W',
        .p => 'P',
    };
    break :blk codes;
};

fn vk(key: platform.Key) i32 {
    return key_codes[@intFromEnum(key)];
}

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
    /// Cursor position last poll, for mouse look.
    last_cursor: POINT = .{},
    have_cursor: bool = false,

    pub const Error = error{ RegisterClassFailed, CreateWindowFailed };

    /// Outer window size that gives a client area of `client` pixels, for a
    /// `WS_OVERLAPPEDWINDOW` with no menu bar.
    ///
    /// `CreateWindowExA` is given an outer size, so passing a client size
    /// straight through loses the border and caption: `platform.Config` is a
    /// client size and this is what converts it. Not DPI-aware, and a client
    /// area taller than the work area still opens clipped.
    fn outerSize(client: platform.Size) platform.Size {
        var rect: RECT = .{
            .left = 0,
            .top = 0,
            .right = @intCast(client.w),
            .bottom = @intCast(client.h),
        };
        if (AdjustWindowRect(&rect, WS_OVERLAPPEDWINDOW, 0) == 0) return client;
        return .{
            .w = @intCast(rect.right - rect.left),
            .h = @intCast(rect.bottom - rect.top),
        };
    }

    /// Create and show a window.
    ///
    /// Errors: the window class could not be registered, or the window could
    /// not be created.
    pub fn open(cfg: platform.Config) Error!Window {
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

        const outer = outerSize(.{ .w = cfg.width, .h = cfg.height });

        const hwnd = CreateWindowExA(
            0,
            "voxel_destruction_window",
            cfg.title,
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            @intCast(outer.w),
            @intCast(outer.h),
            null,
            null,
            instance,
            null,
        ) orelse return error.CreateWindowFailed;

        _ = ShowWindow(hwnd, SW_SHOW);
        return .{ .hwnd = hwnd, .hinstance = instance };
    }

    /// Destroy the window.
    pub fn close(self: *Window) void {
        _ = DestroyWindow(self.hwnd);
        self.* = undefined;
    }

    /// Handles for the renderer's presentation surface.
    pub fn handles(self: *const Window) ?platform.Handles {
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

    /// Sample held keys and the cursor once.
    ///
    ///   pointer_w, pointer_h: resolution `Input.mouse` is reported in
    ///
    /// The debug UI is drawn at client resolution and the scene at a fraction of
    /// it, so "where is the pointer" has two answers and the caller picks one.
    ///
    /// Consumes the accumulated mouse delta, so call exactly once per frame:
    /// a second call in the same frame reports no movement.
    pub fn poll(self: *Window, pointer_w: u32, pointer_h: u32) platform.Input {
        var input: platform.Input = .{
            .mouse = self.mousePos(pointer_w, pointer_h),
            .delta = self.mouseDelta(),
        };
        for (std.enums.values(platform.Key)) |key| {
            if (isDown(vk(key))) input.keys.insert(key);
        }
        return input;
    }

    /// Replace the window title.
    pub fn setTitle(self: *Window, title: [*:0]const u8) void {
        _ = SetWindowTextA(self.hwnd, title);
    }

    /// Client area size in pixels, or null when the window has none, which is
    /// the case while minimised.
    pub fn surfaceSize(self: *const Window) ?platform.Size {
        var rect: RECT = .{};
        if (GetClientRect(self.hwnd, &rect) == 0) return null;
        const w = rect.right - rect.left;
        const h = rect.bottom - rect.top;
        if (w <= 0 or h <= 0) return null;
        return .{ .w = @intCast(w), .h = @intCast(h) };
    }

    /// Whether a virtual key is currently held.
    ///
    /// `GetAsyncKeyState` reports the held state in the high bit of its result.
    fn isDown(key: i32) bool {
        return (GetAsyncKeyState(key) & @as(i16, @bitCast(@as(u16, 0x8000)))) != 0;
    }

    /// Cursor movement in screen pixels since the previous call.
    ///
    /// Zero on the first call, since there is no previous position, and zero if
    /// the cursor position is unavailable.
    fn mouseDelta(self: *Window) platform.Delta {
        var p: POINT = .{};
        if (GetCursorPos(&p) == 0) return .{};
        defer {
            self.last_cursor = p;
            self.have_cursor = true;
        }
        if (!self.have_cursor) return .{};
        return .{
            .dx = @floatFromInt(p.x - self.last_cursor.x),
            .dy = @floatFromInt(p.y - self.last_cursor.y),
        };
    }

    /// Cursor position scaled into a `pointer_w` by `pointer_h` space, or null
    /// when it is outside the window.
    fn mousePos(self: *const Window, pointer_w: u32, pointer_h: u32) ?platform.Point {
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
            .x = @divTrunc(p.x * @as(i32, @intCast(@max(pointer_w, 1))), cw),
            .y = @divTrunc(p.y * @as(i32, @intCast(@max(pointer_h, 1))), ch),
        };
    }
};

test "window module only builds on windows" {
    try std.testing.expect(builtin.os.tag == .windows);
}

test "every key the engine can ask about has a Win32 code" {
    for (key_codes) |code| try std.testing.expect(code != 0);
}

test "the window satisfies the platform seam without a display to open one on" {
    _ = &Window.open;
    _ = &Window.close;
    _ = &Window.pump;
    _ = &Window.poll;
    _ = &Window.surfaceSize;
    _ = &Window.setTitle;
    _ = &Window.handles;
}
