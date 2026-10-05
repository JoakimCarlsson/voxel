#pragma once

#include "assets/vox_bridge.hpp"

#include <cstddef>
#include <cstdint>

namespace voxel {

/*
 * The boundary to the Rust window. A window is named by a nonzero token, never
 * a pointer, and the event loop, the winit window and every dialog stay in
 * Rust. Every call takes scalars or pointers to caller-owned memory that Rust
 * reads or fills during the call and never keeps; variable-sized results come
 * back through caller-sized buffers. The structs mirror those in
 * `engine/rust/voxel_native/src/ffi/window_types.rs`.
 *
 * The event loop belongs to the thread that created the window: pump it from
 * that thread only. The window itself can be handed to the renderer by token.
 */

/** A physical key by position on the keyboard. Mirrors `PhysicalKey` in
 * `engine/rust/voxel_window/src/key.rs`. */
enum class PhysicalKey : std::uint8_t {
    unknown = 0,
    a = 1,
    b = 2,
    c = 3,
    d = 4,
    e = 5,
    f = 6,
    g = 7,
    h = 8,
    i = 9,
    j = 10,
    k = 11,
    l = 12,
    m = 13,
    n = 14,
    o = 15,
    p = 16,
    q = 17,
    r = 18,
    s = 19,
    t = 20,
    u = 21,
    v = 22,
    w = 23,
    x = 24,
    y = 25,
    z = 26,
    digit_0 = 27,
    digit_1 = 28,
    digit_2 = 29,
    digit_3 = 30,
    digit_4 = 31,
    digit_5 = 32,
    digit_6 = 33,
    digit_7 = 34,
    digit_8 = 35,
    digit_9 = 36,
    f1 = 37,
    f2 = 38,
    f3 = 39,
    f4 = 40,
    f5 = 41,
    f6 = 42,
    f7 = 43,
    f8 = 44,
    f9 = 45,
    f10 = 46,
    f11 = 47,
    f12 = 48,
    escape = 49,
    enter = 50,
    tab = 51,
    space = 52,
    backspace = 53,
    insert = 54,
    delete_key = 55,
    home = 56,
    end = 57,
    page_up = 58,
    page_down = 59,
    left = 60,
    right = 61,
    up = 62,
    down = 63,
    left_shift = 64,
    right_shift = 65,
    left_control = 66,
    right_control = 67,
    left_alt = 68,
    right_alt = 69,
    left_super = 70,
    right_super = 71,
    caps_lock = 72,
    scroll_lock = 73,
    num_lock = 74,
    print_screen = 75,
    pause = 76,
    menu = 77,
    minus = 78,
    equal = 79,
    left_bracket = 80,
    right_bracket = 81,
    backslash = 82,
    semicolon = 83,
    apostrophe = 84,
    grave_accent = 85,
    comma = 86,
    period = 87,
    slash = 88,
    keypad_0 = 89,
    keypad_1 = 90,
    keypad_2 = 91,
    keypad_3 = 92,
    keypad_4 = 93,
    keypad_5 = 94,
    keypad_6 = 95,
    keypad_7 = 96,
    keypad_8 = 97,
    keypad_9 = 98,
    keypad_decimal = 99,
    keypad_divide = 100,
    keypad_multiply = 101,
    keypad_subtract = 102,
    keypad_add = 103,
    keypad_enter = 104,
    keypad_equal = 105,
    count = 106,
};

/** What a window event reports. Mirrors `EventKind` in
 * `engine/rust/voxel_window/src/event.rs`. */
enum class WindowEventKind : std::uint8_t {
    quit = 0,
    close_requested = 1,
    resized = 2,
    minimized = 3,
    restored = 4,
    occluded = 5,
    exposed = 6,
    focus_gained = 7,
    focus_lost = 8,
    pointer_moved = 9,
    pointer_entered = 10,
    pointer_left = 11,
    mouse_button = 12,
    mouse_wheel = 13,
    key = 14,
    text = 15,
    file_dropped = 16,
    scale_changed = 17,
};

/** Bits of WindowBridgeEvent::modifiers. */
inline constexpr std::uint32_t modifier_shift = 1U;
inline constexpr std::uint32_t modifier_control = 2U;
inline constexpr std::uint32_t modifier_alt = 4U;
inline constexpr std::uint32_t modifier_super = 8U;

/** Bits of WindowBridgeConfig::flags. */
inline constexpr std::uint32_t window_flag_resizable = 1U;
inline constexpr std::uint32_t window_flag_borderless = 2U;
inline constexpr std::uint32_t window_flag_always_on_top = 4U;
inline constexpr std::uint32_t window_flag_embed_host = 8U;

/** Bits of WindowBridgeMetrics::flags. */
inline constexpr std::uint32_t window_metric_focused = 1U;
inline constexpr std::uint32_t window_metric_minimized = 2U;

/** Statuses of the window calls. */
inline constexpr std::int32_t window_status_ok = 0;
inline constexpr std::int32_t window_status_create_failed = 2;
inline constexpr std::int32_t window_status_refused = 3;
inline constexpr std::int32_t window_status_buffer_too_small = 4;
inline constexpr std::int32_t window_status_no_window = 0xFF01;

/** How a window is created. */
struct WindowBridgeConfig {
    const std::uint8_t* title;
    std::size_t title_length;
    std::int32_t width;
    std::int32_t height;
    std::uint32_t mode;
    std::uint32_t flags;
    std::uint64_t embed_handle;
};

/** One window event; text and dropped paths come out through the payload
 * buffer of the same call. */
struct WindowBridgeEvent {
    std::uint32_t kind;
    std::uint32_t key;
    std::uint32_t character;
    std::uint32_t button;
    std::uint32_t pressed;
    std::uint32_t repeat;
    std::uint32_t modifiers;
    std::uint32_t payload_length;
    float x;
    float y;
    float dx;
    float dy;
    std::uint32_t width;
    std::uint32_t height;
};

/** The sizes and state of a window. */
struct WindowBridgeMetrics {
    std::int32_t width;
    std::int32_t height;
    std::int32_t pixel_width;
    std::int32_t pixel_height;
    float scale;
    std::uint32_t flags;
};

/** A width and a height. */
struct WindowBridgeSize {
    std::int32_t width;
    std::int32_t height;
};

/** A rectangle in window pixels. */
struct WindowBridgeRect {
    std::int32_t x;
    std::int32_t y;
    std::int32_t width;
    std::int32_t height;
};

/** A file dialog request; the filters are `name NUL pattern NUL` repeated. */
struct WindowBridgeDialog {
    std::uint32_t kind;
    std::uint32_t allow_many;
    const std::uint8_t* title;
    std::size_t title_length;
    const std::uint8_t* directory;
    std::size_t directory_length;
    const std::uint8_t* filters;
    std::size_t filters_length;
};

static_assert(sizeof(WindowBridgeConfig) == 40);
static_assert(sizeof(WindowBridgeEvent) == 56);
static_assert(sizeof(WindowBridgeMetrics) == 24);
static_assert(sizeof(WindowBridgeSize) == 8);
static_assert(sizeof(WindowBridgeRect) == 16);
static_assert(sizeof(WindowBridgeDialog) == 56);
static_assert(alignof(WindowBridgeEvent) == 4);
static_assert(sizeof(PhysicalKey) == 1);

extern "C" {

/**
 * @brief Creates a window and its event loop on the calling thread.
 * @param config Creation parameters.
 * @param token Receives the window token.
 * @param message Receives the reason on window_status_create_failed.
 * @return A status.
 */
std::int32_t voxel_window_create(const WindowBridgeConfig* config,
                                 std::uint64_t* token, VoxelVoxBuffer* message);
/** @brief Destroys a window and its event loop. */
void voxel_window_destroy(std::uint64_t token);
/** @brief Runs the event loop for at most timeout_ms; zero never blocks. */
std::int32_t voxel_window_pump(std::uint64_t token, std::int32_t timeout_ms);
/**
 * @brief Takes the oldest collected event.
 * @param payload Receives the text or path of the event.
 * @return 1 when an event was taken, 0 when there is none,
 * window_status_buffer_too_small when the payload does not fit (the event stays
 * queued and payload->length is the size needed), or a failure status.
 */
std::int32_t voxel_window_next_event(std::uint64_t token,
                                     WindowBridgeEvent* out,
                                     VoxelVoxBuffer* payload);
/** @brief Reads the sizes and state of a window. */
std::int32_t voxel_window_metrics(std::uint64_t token,
                                  WindowBridgeMetrics* out);
/** @brief Applies a mouse mode (0 visible, 1 captured, 2 confined); returns 1
 * when the grab was applied. */
std::int32_t voxel_window_set_mouse_mode(std::uint64_t token,
                                         std::uint32_t mode);
/** @brief Starts or stops input method composition. */
void voxel_window_set_text_input(std::uint64_t token, std::uint32_t enabled);
/** @brief Places the input method's candidate window, in logical pixels. */
void voxel_window_set_text_input_area(std::uint64_t token, float x, float y,
                                      float width, float height);
/** @brief Sets the window title. */
void voxel_window_set_title(std::uint64_t token, const std::uint8_t* title,
                            std::size_t length);
/** @brief Sets the cursor shape, numbered as CursorShape. */
void voxel_window_set_cursor_shape(std::uint64_t token, std::uint32_t shape);
/** @brief Raises the window above others and asks for focus. */
void voxel_window_raise(std::uint64_t token);
/** @brief Queues a quit event; callable from any thread. */
void voxel_window_request_quit(std::uint64_t token);
/** @brief Returns the native window handle, or zero. */
std::uint64_t voxel_window_native_handle(std::uint64_t token);
/** @brief Changes the display mode (0 windowed, 1 borderless, 2 fullscreen)
 * and size. */
std::int32_t voxel_window_set_display_mode(std::uint64_t token,
                                           std::uint32_t mode,
                                           std::int32_t width,
                                           std::int32_t height);
/** @brief Reads the size of the display the window is on. */
std::int32_t voxel_window_desktop_size(std::uint64_t token,
                                       WindowBridgeSize* out);
/** @brief Tells whether another process's window can be embedded. */
std::uint32_t voxel_window_embedding_supported(std::uint64_t token);
/** @brief Parks a process's window over a rectangle, leaving cutouts
 * uncovered. */
std::int32_t voxel_window_place_embedded(std::uint64_t token,
                                         std::uint64_t process_id,
                                         const WindowBridgeRect* target,
                                         std::uint32_t visible,
                                         const WindowBridgeRect* cutouts,
                                         std::size_t cutout_count);
/** @brief Forgets a process's embedded window. */
void voxel_window_release_embedded(std::uint64_t token,
                                   std::uint64_t process_id);
/** @brief Writes the clipboard text. */
std::int32_t voxel_window_clipboard_get(VoxelVoxBuffer* output);
/** @brief Replaces the clipboard text. */
std::int32_t voxel_window_clipboard_set(const std::uint8_t* data,
                                        std::size_t length);
/** @brief Creates and writes the per-user data directory of an application. */
std::int32_t voxel_window_preference_directory(const std::uint8_t* organization,
                                               std::size_t organization_length,
                                               const std::uint8_t* application,
                                               std::size_t application_length,
                                               VoxelVoxBuffer* output);
/** @brief Writes the path of the running executable. */
std::int32_t voxel_window_executable_path(VoxelVoxBuffer* output);
/** @brief Opens a path (reveal 0) or shows it in the file manager (reveal 1).
 */
std::int32_t voxel_window_open_path(const std::uint8_t* data,
                                    std::size_t length, std::uint32_t reveal);
/** @brief Shows a file dialog parented to a window; the answer is taken with
 * voxel_window_dialog_poll. */
std::int32_t voxel_window_dialog_show(std::uint64_t token,
                                      const WindowBridgeDialog* request,
                                      std::uint64_t* dialog);
/**
 * @brief Takes the answer of a dialog.
 * @return 0 while the dialog is open; 1 once it is closed, with the paths in
 * the output each ended by a NUL byte (none when cancelled);
 * window_status_buffer_too_small when the output is too small, keeping the
 * answer for the next call.
 */
std::int32_t voxel_window_dialog_poll(std::uint64_t dialog,
                                      VoxelVoxBuffer* output);

} // extern "C"

} // namespace voxel
