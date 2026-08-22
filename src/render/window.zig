//! A Win32 window that presents a software framebuffer.
//!
//! Windows only. The Win32 entry points are declared here directly, so the
//! project needs no windowing library and no SDK install.
//!
//! # Presenting
//!
//! Two paths:
//!
//!   `present` blits the framebuffer stretched to the client area. Simple, and
//!   anything drawn into the framebuffer is magnified with it.
//!
//!   `beginComposite` upscales the framebuffer into a client-resolution buffer
//!   and returns it for drawing, then `presentComposite` blits that. Overlays
//!   drawn into it stay at native pixel size regardless of render resolution.
//!
//! The framebuffer resolution is independent of the window: `setFramebufferSize`
//! points the blit at a new one after the caller reallocates.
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
const profile = @import("../core/profile.zig");
const windows = std.os.windows;

// Only the handle types come from std; the scalar typedefs are spelled out here
// so the extern signatures stay plain integers rather than std's checked `Bool`
// wrapper, which does not compare against 0.
const HDC = windows.HDC;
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

const BITMAPINFOHEADER = extern struct {
    biSize: DWORD,
    biWidth: i32,
    biHeight: i32,
    biPlanes: u16,
    biBitCount: u16,
    biCompression: DWORD,
    biSizeImage: DWORD,
    biXPelsPerMeter: i32,
    biYPelsPerMeter: i32,
    biClrUsed: DWORD,
    biClrImportant: DWORD,
};

const BITMAPINFO = extern struct {
    bmiHeader: BITMAPINFOHEADER,
    bmiColors: [1]DWORD,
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
extern "user32" fn GetDC(?HWND) callconv(.winapi) ?HDC;
extern "user32" fn ReleaseDC(?HWND, HDC) callconv(.winapi) i32;
extern "user32" fn ShowWindow(HWND, i32) callconv(.winapi) BOOL;
extern "user32" fn DestroyWindow(HWND) callconv(.winapi) BOOL;
extern "user32" fn PostQuitMessage(i32) callconv(.winapi) void;
extern "user32" fn GetAsyncKeyState(i32) callconv(.winapi) i16;
extern "user32" fn GetClientRect(HWND, *RECT) callconv(.winapi) BOOL;
extern "user32" fn GetCursorPos(*POINT) callconv(.winapi) BOOL;
extern "user32" fn ScreenToClient(HWND, *POINT) callconv(.winapi) BOOL;
extern "user32" fn SetWindowTextA(HWND, [*:0]const u8) callconv(.winapi) BOOL;
extern "user32" fn LoadCursorA(?HINSTANCE, usize) callconv(.winapi) ?*anyopaque;

extern "gdi32" fn StretchDIBits(
    HDC,
    i32,
    i32,
    i32,
    i32,
    i32,
    i32,
    i32,
    i32,
    ?*const anyopaque,
    *const BITMAPINFO,
    UINT,
    DWORD,
) callconv(.winapi) i32;

extern "kernel32" fn GetModuleHandleA(?[*:0]const u8) callconv(.winapi) ?HINSTANCE;

const WS_OVERLAPPEDWINDOW: DWORD = 0x00CF0000;
const SW_SHOW: i32 = 5;
const PM_REMOVE: UINT = 1;
const WM_DESTROY: UINT = 0x0002;
const WM_CLOSE: UINT = 0x0010;
const WM_QUIT: UINT = 0x0012;
const SRCCOPY: DWORD = 0x00CC0020;
const DIB_RGB_COLORS: UINT = 0;
const BI_RGB: DWORD = 0;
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

/// Upper bound on composite buffer pixels. A client area larger than this is
/// halved until it fits, so a very large display cannot force an unbounded
/// allocation.
const max_composite_pixels = 3840 * 2160;

pub const Window = struct {
    hwnd: HWND,
    hdc: HDC,
    info: BITMAPINFO,
    fb_width: u32,
    fb_height: u32,
    /// Cursor position last frame, for mouse look.
    last_cursor: POINT = .{},
    have_cursor: bool = false,

    /// Client-resolution buffer used when something needs to draw at native
    /// pixel size rather than being magnified along with the framebuffer.
    gpa: std.mem.Allocator,
    composite: []u32 = &.{},
    composite_w: u32 = 0,
    composite_h: u32 = 0,

    pub const Error = error{ RegisterClassFailed, CreateWindowFailed, NoDeviceContext };

    /// Create and show a window.
    ///
    ///   gpa:                 owns the composite buffer; freed by `close`
    ///   title:               window title
    ///   window_w, window_h:  initial outer size in pixels
    ///   fb_width, fb_height: framebuffer size the blit expects
    ///
    /// Errors: the window class could not be registered, the window could not be
    /// created, or no device context was available.
    pub fn open(
        gpa: std.mem.Allocator,
        title: [*:0]const u8,
        window_w: i32,
        window_h: i32,
        fb_width: u32,
        fb_height: u32,
    ) Error!Window {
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
        const hdc = GetDC(hwnd) orelse return error.NoDeviceContext;

        return .{
            .hwnd = hwnd,
            .hdc = hdc,
            .gpa = gpa,
            .fb_width = fb_width,
            .fb_height = fb_height,
            .info = .{
                .bmiHeader = .{
                    .biSize = @sizeOf(BITMAPINFOHEADER),
                    .biWidth = @intCast(fb_width),
                    // Negative means top-down rows, matching the framebuffer.
                    .biHeight = -@as(i32, @intCast(fb_height)),
                    .biPlanes = 1,
                    .biBitCount = 32,
                    .biCompression = BI_RGB,
                    .biSizeImage = 0,
                    .biXPelsPerMeter = 0,
                    .biYPelsPerMeter = 0,
                    .biClrUsed = 0,
                    .biClrImportant = 0,
                },
                .bmiColors = .{0},
            },
        };
    }

    /// Destroy the window and free the composite buffer.
    pub fn close(self: *Window) void {
        self.gpa.free(self.composite);
        _ = ReleaseDC(self.hwnd, self.hdc);
        _ = DestroyWindow(self.hwnd);
        self.* = undefined;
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

    /// Cursor position in framebuffer pixels, or null when it is outside the
    /// window. The framebuffer is stretched to the client area, so the UI needs
    /// the position in *its* space, not the window's.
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
            .x = @divTrunc(p.x * @as(i32, @intCast(self.fb_width)), cw),
            .y = @divTrunc(p.y * @as(i32, @intCast(self.fb_height)), ch),
        };
    }

    /// Replace the window title.
    pub fn setTitle(self: *Window, title: [*:0]const u8) void {
        _ = SetWindowTextA(self.hwnd, title);
    }

    /// Point the blit at a differently sized framebuffer. The scene is
    /// re-allocated when the window resizes, so the DIB header has to follow.
    pub fn setFramebufferSize(self: *Window, w: u32, h: u32) void {
        self.fb_width = w;
        self.fb_height = h;
        self.info.bmiHeader.biWidth = @intCast(w);
        self.info.bmiHeader.biHeight = -@as(i32, @intCast(h));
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

    pub const Composite = struct {
        pixels: []u32,
        width: u32,
        height: u32,
    };

    /// Upscale the scene into a client-resolution buffer and hand it back for
    /// overlay drawing.
    ///
    /// Without this the UI would be drawn into the low-resolution framebuffer
    /// and then magnified with it: at a 480x270 framebuffer in a 1780-wide
    /// window every UI pixel becomes nearly four, which makes a compact panel
    /// fill half the screen. Drawing the overlay here keeps the raymarcher
    /// cheap and the text one pixel per dot.
    pub fn beginComposite(self: *Window, scene: []const u32) !Composite {
        const cs = self.clientSize() orelse return error.NoClientArea;
        var w = cs.w;
        var h = cs.h;
        while (w * h > max_composite_pixels) {
            w /= 2;
            h /= 2;
        }

        if (w != self.composite_w or h != self.composite_h or self.composite.len == 0) {
            const buf = try self.gpa.realloc(self.composite, w * h);
            self.composite = buf;
            self.composite_w = w;
            self.composite_h = h;
        }

        // Nearest-neighbour upscale in fixed point: one add and one shift per
        // pixel, no division in the inner loop.
        const step_x: u32 = @intCast((@as(u64, self.fb_width) << 16) / w);
        const step_y: u32 = @intCast((@as(u64, self.fb_height) << 16) / h);
        var sy: u32 = 0;
        var y: u32 = 0;
        while (y < h) : (y += 1) {
            const src_row = (sy >> 16) * self.fb_width;
            const dst_row = y * w;
            var sx: u32 = 0;
            var x: u32 = 0;
            while (x < w) : (x += 1) {
                self.composite[dst_row + x] = scene[src_row + (sx >> 16)];
                sx += step_x;
            }
            sy += step_y;
        }
        return .{ .pixels = self.composite, .width = w, .height = h };
    }

    /// Blit the composite buffer. Pairs with `beginComposite`.
    pub fn presentComposite(self: *Window) void {
        const zone = profile.begin(.present);
        defer zone.end();

        if (self.composite.len == 0) return;
        var rect: RECT = .{};
        if (GetClientRect(self.hwnd, &rect) == 0) return;
        const w = rect.right - rect.left;
        const h = rect.bottom - rect.top;
        if (w <= 0 or h <= 0) return;

        var info = self.info;
        info.bmiHeader.biWidth = @intCast(self.composite_w);
        info.bmiHeader.biHeight = -@as(i32, @intCast(self.composite_h));

        _ = StretchDIBits(
            self.hdc,
            0,
            0,
            w,
            h,
            0,
            0,
            @intCast(self.composite_w),
            @intCast(self.composite_h),
            self.composite.ptr,
            &info,
            DIB_RGB_COLORS,
            SRCCOPY,
        );
    }

    /// Blit the framebuffer, stretched to the client area.
    pub fn present(self: *Window, pixels: []const u32) void {
        const zone = profile.begin(.present);
        defer zone.end();

        var rect: RECT = .{};
        _ = GetClientRect(self.hwnd, &rect);
        const w = rect.right - rect.left;
        const h = rect.bottom - rect.top;
        if (w <= 0 or h <= 0) return;

        _ = StretchDIBits(
            self.hdc,
            0,
            0,
            w,
            h,
            0,
            0,
            @intCast(self.fb_width),
            @intCast(self.fb_height),
            pixels.ptr,
            &self.info,
            DIB_RGB_COLORS,
            SRCCOPY,
        );
    }
};

test "window module only builds on windows" {
    // Nothing to test headlessly; this keeps the module referenced so it is
    // type-checked by `zig build test` on Windows.
    try std.testing.expect(builtin.os.tag == .windows);
}
