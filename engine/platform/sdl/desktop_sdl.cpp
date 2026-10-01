#include "platform/sdl/desktop_sdl.hpp"

#include <SDL3/SDL.h>
#include <algorithm>
#include <array>
#include <bit>
#include <cctype>
#include <cstddef>
#include <cstdint>
#include <memory>
#include <mutex>
#include <string>
#include <string_view>
#include <system_error>
#include <utility>
#include <vector>
#include <voxel/desktop.hpp>

#if defined(_WIN32)
#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>
#endif

#if defined(_WIN32)
#include <shellapi.h>
#endif

#if defined(VOXEL_X11)
#include <X11/Xatom.h>
#include <X11/Xlib.h>
#include <X11/extensions/shape.h>
#include <cstring>
#undef CursorShape
#endif

namespace voxel {
namespace {

/** @brief Builds a percent-encoded file:// URL for a path. */
[[nodiscard]] std::string file_url(const std::filesystem::path& path) {
    std::error_code failure;
    const std::string text =
        std::filesystem::absolute(path, failure).generic_string();
    std::string url{"file://"};
    if (!text.empty() && text.front() != '/') {
        url.push_back('/');
    }
    for (const char character : text) {
        const auto raw = static_cast<unsigned char>(character);
        const bool plain = std::isalnum(raw) != 0 || character == '/' ||
                           character == '-' || character == '_' ||
                           character == '.' || character == '~' ||
                           character == ':';
        if (plain) {
            url.push_back(character);
            continue;
        }
        static constexpr std::string_view digits = "0123456789ABCDEF";
        url.push_back('%');
        url.push_back(digits[raw >> 4U]);
        url.push_back(digits[raw & 0x0FU]);
    }
    return url;
}

#if defined(_WIN32) || defined(VOXEL_X11)
constexpr int minimum_embedded_extent = 8;
#endif

#if defined(_WIN32)
/** Search state for finding a process's top-level window. */
struct WindowSearch {
    DWORD process_id{};
    HWND found{};
};

/** A game process window parked over the editor, with its applied placement and
 * clip. */
struct EmbeddedWindow {
    std::uint64_t process_id{};
    HWND handle{};
    WindowRect applied{};
    std::vector<WindowRect> cutouts;
    bool visible{};
    bool placed{};
    bool clipped{};
};

/** @brief EnumWindows callback that stops at the first unowned window of the
 * searched process. */
BOOL CALLBACK match_process_window(HWND window, LPARAM parameter) {
    auto* search = std::bit_cast<WindowSearch*>(parameter);
    DWORD owner = 0;
    static_cast<void>(GetWindowThreadProcessId(window, &owner));
    if (owner != search->process_id || GetWindow(window, GW_OWNER) != nullptr) {
        return TRUE;
    }
    search->found = window;
    return FALSE;
}
#endif

/** A finished dialog's callback and the paths it chose. */
using DialogDelivery =
    std::pair<FileDialogResult, std::vector<std::filesystem::path>>;

#if defined(VOXEL_X11)
/** A game process window parked over the editor, with its applied placement and
 * clip. */
struct EmbeddedWindow {
    std::uint64_t process_id{};
    ::Window handle{};
    WindowRect applied{};
    std::vector<WindowRect> cutouts;
    bool visible{};
    bool placed{};
    bool clipped{};
};
#endif

/** Process-wide desktop integration state. */
struct DesktopState {
    SDL_Window* window{};
    std::array<SDL_Cursor*, 9> cursors{};
    std::mutex pending_mutex;
    std::vector<DialogDelivery> pending;
#if defined(_WIN32) || defined(VOXEL_X11)
    std::vector<EmbeddedWindow> embedded;
#endif
};

/** @brief Returns the singleton desktop state. */
DesktopState& state() {
    static DesktopState value;
    return value;
}

/** @brief Maps a cursor shape to the SDL system cursor. */
SDL_SystemCursor system_cursor(CursorShape shape) noexcept {
    switch (shape) {
    case CursorShape::Arrow:
        return SDL_SYSTEM_CURSOR_DEFAULT;
    case CursorShape::TextInput:
        return SDL_SYSTEM_CURSOR_TEXT;
    case CursorShape::ResizeAll:
        return SDL_SYSTEM_CURSOR_MOVE;
    case CursorShape::ResizeVertical:
        return SDL_SYSTEM_CURSOR_NS_RESIZE;
    case CursorShape::ResizeHorizontal:
        return SDL_SYSTEM_CURSOR_EW_RESIZE;
    case CursorShape::ResizeDiagonalUp:
        return SDL_SYSTEM_CURSOR_NESW_RESIZE;
    case CursorShape::ResizeDiagonalDown:
        return SDL_SYSTEM_CURSOR_NWSE_RESIZE;
    case CursorShape::Hand:
        return SDL_SYSTEM_CURSOR_POINTER;
    case CursorShape::NotAllowed:
        break;
    }
    return SDL_SYSTEM_CURSOR_NOT_ALLOWED;
}

/** Storage that keeps a file dialog's strings and filters alive until it
 * finishes. */
struct DialogRequest {
    FileDialogResult result;
    std::vector<SDL_DialogFileFilter> filters;
    std::vector<std::string> filter_storage;
    std::string directory;
};

/** @brief SDL dialog callback: takes ownership of the request and queues its
 * result for pump_file_dialogs. */
void SDLCALL dialog_finished(void* userdata, const char* const* filelist, int) {
    const std::unique_ptr<DialogRequest> request{
        static_cast<DialogRequest*>(userdata)};
    std::vector<std::filesystem::path> paths;
    if (filelist != nullptr) {
        for (const char* const* entry = filelist; *entry != nullptr; ++entry) {
            paths.emplace_back(std::string{*entry});
        }
    }
    DesktopState& desktop = state();
    const std::lock_guard<std::mutex> lock{desktop.pending_mutex};
    desktop.pending.emplace_back(request->result, std::move(paths));
}

/**
 * @brief Copies a dialog description into an owned request.
 * @return A heap request whose ownership passes to dialog_finished.
 */
[[nodiscard]] DialogRequest* make_request(const FileDialog& dialog,
                                          FileDialogResult result) {
    auto request = std::make_unique<DialogRequest>();
    request->result = std::move(result);
    request->directory =
        dialog.directory.empty() ? std::string{} : dialog.directory.string();
    request->filter_storage.reserve(dialog.filters.size() * 2);
    for (const FileFilter& filter : dialog.filters) {
        request->filter_storage.push_back(filter.name);
        request->filter_storage.push_back(filter.pattern);
    }
    request->filters.reserve(dialog.filters.size());
    for (std::size_t i = 0; i < dialog.filters.size(); ++i) {
        request->filters.push_back(
            SDL_DialogFileFilter{request->filter_storage[i * 2].c_str(),
                                 request->filter_storage[(i * 2) + 1].c_str()});
    }
    return request.release();
}

/** @brief Returns the dialog's start directory, or nullptr if none. */
[[nodiscard]] const char* location(const DialogRequest& request) noexcept {
    return request.directory.empty() ? nullptr : request.directory.c_str();
}

[[nodiscard]] const SDL_DialogFileFilter*
/** @brief Returns the dialog's SDL filters, or nullptr if none. */
filters_of(const DialogRequest& request) noexcept {
    return request.filters.empty() ? nullptr : request.filters.data();
}

#if defined(_WIN32) || defined(VOXEL_X11)
/** @brief Compares two rectangles field by field. */
[[nodiscard]] bool same_rect(const WindowRect& a,
                             const WindowRect& b) noexcept {
    return a.x == b.x && a.y == b.y && a.width == b.width &&
           a.height == b.height;
}

/** @brief Compares applied cutouts with the wanted ones. */
[[nodiscard]] bool same_cutouts(const std::vector<WindowRect>& applied,
                                std::span<const WindowRect> wanted) noexcept {
    return std::ranges::equal(applied, wanted, same_rect);
}
#endif

#if defined(_WIN32)
/** @brief Returns the Win32 handle of an SDL window, or nullptr. */
[[nodiscard]] HWND native_window(SDL_Window* window) noexcept {
    if (window == nullptr) {
        return nullptr;
    }
    return static_cast<HWND>(
        SDL_GetPointerProperty(SDL_GetWindowProperties(window),
                               SDL_PROP_WINDOW_WIN32_HWND_POINTER, nullptr));
}

/** @brief Finds or discovers the tracked top-level window of a process; drops
 * stale entries. */
[[nodiscard]] EmbeddedWindow* embedded_window(DesktopState& desktop,
                                              std::uint64_t process_id) {
    const auto found = std::ranges::find(desktop.embedded, process_id,
                                         &EmbeddedWindow::process_id);
    if (found != desktop.embedded.end()) {
        if (IsWindow(found->handle)) {
            return &*found;
        }
        desktop.embedded.erase(found);
    }
    WindowSearch search{static_cast<DWORD>(process_id), nullptr};
    static_cast<void>(
        EnumWindows(match_process_window, std::bit_cast<LPARAM>(&search)));
    if (search.found == nullptr) {
        return nullptr;
    }
    desktop.embedded.push_back(
        EmbeddedWindow{process_id, search.found, {}, {}, false, false, false});
    return &desktop.embedded.back();
}

/** @brief Clips the window to its rectangle minus the cutouts, or clears the
 * clip when there are none. */
void clip_embedded_window(EmbeddedWindow& target, const WindowRect& rect,
                          std::span<const WindowRect> cutouts) {
    if (cutouts.empty()) {
        if (target.clipped) {
            static_cast<void>(SetWindowRgn(target.handle, nullptr, TRUE));
            target.clipped = false;
        }
        return;
    }
    RECT bounds{};
    if (GetWindowRect(target.handle, &bounds) == 0) {
        return;
    }
    POINT client{0, 0};
    static_cast<void>(ClientToScreen(target.handle, &client));
    const int inset_x = client.x - bounds.left;
    const int inset_y = client.y - bounds.top;
    HRGN region = CreateRectRgn(0, 0, bounds.right - bounds.left,
                                bounds.bottom - bounds.top);
    for (const WindowRect& cutout : cutouts) {
        const int x = (cutout.x - rect.x) + inset_x;
        const int y = (cutout.y - rect.y) + inset_y;
        HRGN hole = CreateRectRgn(x, y, x + cutout.width, y + cutout.height);
        static_cast<void>(CombineRgn(region, region, hole, RGN_DIFF));
        static_cast<void>(DeleteObject(hole));
    }
    static_cast<void>(SetWindowRgn(target.handle, region, TRUE));
    target.clipped = true;
}
#endif

#if defined(VOXEL_X11)
/** @brief Reports whether SDL runs on the X11 video driver. */
[[nodiscard]] bool x11_session() noexcept {
    const char* driver = SDL_GetCurrentVideoDriver();
    return driver != nullptr && std::string_view{driver} == "x11";
}

/** @brief Returns the X11 display of an SDL window, or nullptr off X11. */
[[nodiscard]] Display* x11_display(SDL_Window* window) noexcept {
    if (window == nullptr || !x11_session()) {
        return nullptr;
    }
    return static_cast<Display*>(
        SDL_GetPointerProperty(SDL_GetWindowProperties(window),
                               SDL_PROP_WINDOW_X11_DISPLAY_POINTER, nullptr));
}

/** @brief Returns the X11 window of an SDL window, or 0 off X11. */
[[nodiscard]] ::Window x11_window(SDL_Window* window) noexcept {
    if (window == nullptr || !x11_session()) {
        return 0;
    }
    return static_cast<::Window>(SDL_GetNumberProperty(
        SDL_GetWindowProperties(window), SDL_PROP_WINDOW_X11_WINDOW_NUMBER, 0));
}

/** @brief X error handler that ignores every error. */
int discard_x_error(Display*, XErrorEvent*) {
    return 0;
}

/** Scope that silences X errors and restores the previous handler on exit. */
class XErrorSilence {
  public:
    XErrorSilence() : previous_{XSetErrorHandler(discard_x_error)} {}
    XErrorSilence(const XErrorSilence&) = delete;
    XErrorSilence(XErrorSilence&&) = delete;
    XErrorSilence& operator=(const XErrorSilence&) = delete;
    XErrorSilence& operator=(XErrorSilence&&) = delete;
    ~XErrorSilence() {
        static_cast<void>(XSetErrorHandler(previous_));
    }

  private:
    XErrorHandler previous_{};
};

/** @brief Returns pixels per screen coordinate for a window, 1 if unknown. */
[[nodiscard]] float pixel_ratio(SDL_Window* window) noexcept {
    int points = 0;
    int pixels = 0;
    int ignored = 0;
    if (!SDL_GetWindowSize(window, &points, &ignored) ||
        !SDL_GetWindowSizeInPixels(window, &pixels, &ignored) || points <= 0) {
        return 1.0F;
    }
    return static_cast<float>(pixels) / static_cast<float>(points);
}

/** @brief Scales a rectangle's components by a factor, truncating. */
[[nodiscard]] WindowRect scaled_rect(const WindowRect& rect,
                                     float scale) noexcept {
    return WindowRect{
        static_cast<int>(static_cast<float>(rect.x) * scale),
        static_cast<int>(static_cast<float>(rect.y) * scale),
        static_cast<int>(static_cast<float>(rect.width) * scale),
        static_cast<int>(static_cast<float>(rect.height) * scale)};
}

/** @brief Reads _NET_WM_PID of an X window; 0 if absent. */
[[nodiscard]] std::uint64_t window_process(Display* display, ::Window window) {
    const Atom name = XInternAtom(display, "_NET_WM_PID", 1);
    if (name == 0) {
        return 0;
    }
    Atom type = 0;
    int format = 0;
    unsigned long count = 0;
    unsigned long remaining = 0;
    unsigned char* data = nullptr;
    if (XGetWindowProperty(display, window, name, 0, 1, 0, XA_CARDINAL, &type,
                           &format, &count, &remaining, &data) != Success ||
        data == nullptr) {
        return 0;
    }
    unsigned long value = 0;
    if (format == 32 && count >= 1) {
        std::memcpy(&value, data, sizeof(value));
    }
    static_cast<void>(XFree(data));
    return static_cast<std::uint64_t>(value);
}

/** @brief Finds or discovers a child of the editor window owned by a process;
 * drops stale entries. */
[[nodiscard]] EmbeddedWindow* embedded_window(DesktopState& desktop,
                                              Display* display,
                                              std::uint64_t process_id) {
    const auto found = std::ranges::find(desktop.embedded, process_id,
                                         &EmbeddedWindow::process_id);
    if (found != desktop.embedded.end()) {
        XWindowAttributes attributes{};
        if (XGetWindowAttributes(display, found->handle, &attributes) != 0) {
            return &*found;
        }
        desktop.embedded.erase(found);
    }
    ::Window root = 0;
    ::Window parent = 0;
    ::Window* children = nullptr;
    unsigned int count = 0;
    if (XQueryTree(display, x11_window(desktop.window), &root, &parent,
                   &children, &count) == 0) {
        return nullptr;
    }
    ::Window match = 0;
    for (unsigned int i = 0; i < count; ++i) {
        if (window_process(display, children[i]) == process_id) {
            match = children[i];
            break;
        }
    }
    if (children != nullptr) {
        static_cast<void>(XFree(children));
    }
    if (match == 0) {
        return nullptr;
    }
    desktop.embedded.push_back(
        EmbeddedWindow{process_id, match, {}, {}, false, false, false});
    return &desktop.embedded.back();
}

/** @brief Removes any shape clip from an embedded window. */
void clear_clip(Display* display, EmbeddedWindow& target) {
    if (!target.clipped) {
        return;
    }
    XShapeCombineMask(display, target.handle, ShapeBounding, 0, 0, 0, ShapeSet);
    target.clipped = false;
}

/** @brief Clips the window to its rectangle minus the scaled cutouts, or clears
 * the clip when there are none. */
void clip_embedded_window(Display* display, EmbeddedWindow& target,
                          const WindowRect& rect,
                          std::span<const WindowRect> cutouts, float scale) {
    if (cutouts.empty()) {
        clear_clip(display, target);
        return;
    }
    XRectangle full{0, 0, static_cast<unsigned short>(target.applied.width),
                    static_cast<unsigned short>(target.applied.height)};
    XShapeCombineRectangles(display, target.handle, ShapeBounding, 0, 0, &full,
                            1, ShapeSet, Unsorted);
    std::vector<XRectangle> holes;
    holes.reserve(cutouts.size());
    for (const WindowRect& cutout : cutouts) {
        const WindowRect scaled =
            scaled_rect(WindowRect{cutout.x - rect.x, cutout.y - rect.y,
                                   cutout.width, cutout.height},
                        scale);
        holes.push_back(XRectangle{static_cast<short>(scaled.x),
                                   static_cast<short>(scaled.y),
                                   static_cast<unsigned short>(scaled.width),
                                   static_cast<unsigned short>(scaled.height)});
    }
    XShapeCombineRectangles(display, target.handle, ShapeBounding, 0, 0,
                            holes.data(), static_cast<int>(holes.size()),
                            ShapeSubtract, Unsorted);
    target.clipped = true;
}
#endif

} // namespace

void bind_desktop_window(SDL_Window* window) noexcept {
    state().window = window;
}

void pump_file_dialogs() {
    DesktopState& desktop = state();
    std::vector<DialogDelivery> ready;
    {
        const std::lock_guard<std::mutex> lock{desktop.pending_mutex};
        ready.swap(desktop.pending);
    }
    for (DialogDelivery& delivery : ready) {
        if (delivery.first) {
            delivery.first(delivery.second);
        }
    }
}

void release_desktop_resources() noexcept {
    DesktopState& desktop = state();
    for (SDL_Cursor*& cursor : desktop.cursors) {
        if (cursor != nullptr) {
            SDL_DestroyCursor(cursor);
            cursor = nullptr;
        }
    }
    desktop.window = nullptr;
}

void show_open_file_dialog(const FileDialog& dialog, FileDialogResult result) {
    DialogRequest* request = make_request(dialog, std::move(result));
    SDL_ShowOpenFileDialog(dialog_finished, request, state().window,
                           filters_of(*request),
                           static_cast<int>(request->filters.size()),
                           location(*request), dialog.allow_many);
}

void show_save_file_dialog(const FileDialog& dialog, FileDialogResult result) {
    DialogRequest* request = make_request(dialog, std::move(result));
    SDL_ShowSaveFileDialog(
        dialog_finished, request, state().window, filters_of(*request),
        static_cast<int>(request->filters.size()), location(*request));
}

void show_open_folder_dialog(const FileDialog& dialog,
                             FileDialogResult result) {
    DialogRequest* request = make_request(dialog, std::move(result));
    SDL_ShowOpenFolderDialog(dialog_finished, request, state().window,
                             location(*request), dialog.allow_many);
}

void set_cursor_shape(CursorShape shape) {
    DesktopState& desktop = state();
    const auto slot = static_cast<std::size_t>(shape);
    if (slot >= desktop.cursors.size()) {
        return;
    }
    if (desktop.cursors[slot] == nullptr) {
        desktop.cursors[slot] = SDL_CreateSystemCursor(system_cursor(shape));
    }
    if (desktop.cursors[slot] == nullptr) {
        return;
    }
    static_cast<void>(SDL_SetCursor(desktop.cursors[slot]));
}

std::string clipboard_text() {
    char* text = SDL_GetClipboardText();
    if (text == nullptr) {
        return {};
    }
    std::string value{text};
    SDL_free(text);
    return value;
}

bool set_clipboard_text(std::string_view text) {
    const std::string owned{text};
    return SDL_SetClipboardText(owned.c_str());
}

bool window_focused() noexcept {
    SDL_Window* window = state().window;
    if (window == nullptr) {
        return false;
    }
    return (SDL_GetWindowFlags(window) & SDL_WINDOW_INPUT_FOCUS) != 0;
}

void raise_window() {
    SDL_Window* window = state().window;
    if (window == nullptr) {
        return;
    }
    static_cast<void>(SDL_RaiseWindow(window));
}

std::uintptr_t window_handle() noexcept {
#if defined(_WIN32)
    return std::bit_cast<std::uintptr_t>(native_window(state().window));
#elif defined(VOXEL_X11)
    return static_cast<std::uintptr_t>(x11_window(state().window));
#else
    return 0;
#endif
}

bool embedding_supported() noexcept {
#if defined(_WIN32)
    return true;
#elif defined(VOXEL_X11)
    return x11_session();
#else
    return false;
#endif
}

bool place_embedded_window(std::uint64_t process_id, const WindowRect& rect,
                           bool visible, std::span<const WindowRect> cutouts) {
#if defined(_WIN32)
    DesktopState& desktop = state();
    EmbeddedWindow* target = embedded_window(desktop, process_id);
    if (target == nullptr) {
        return false;
    }
    const bool large_enough = rect.width >= minimum_embedded_extent &&
                              rect.height >= minimum_embedded_extent;
    const bool show = visible && large_enough;

    if (show && (!target->placed || !same_rect(target->applied, rect))) {
        POINT origin{rect.x, rect.y};
        static_cast<void>(
            ClientToScreen(native_window(desktop.window), &origin));
        static_cast<void>(SetWindowPos(
            target->handle, HWND_BOTTOM, origin.x, origin.y, rect.width,
            rect.height, SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS));
        target->applied = rect;
        target->placed = true;
        target->cutouts.clear();
        if (target->clipped) {
            static_cast<void>(SetWindowRgn(target->handle, nullptr, TRUE));
            target->clipped = false;
        }
    }
    if (show && !same_cutouts(target->cutouts, cutouts)) {
        clip_embedded_window(*target, rect, cutouts);
        target->cutouts.assign(cutouts.begin(), cutouts.end());
    }
    if (target->visible != show) {
        target->visible = show;
        static_cast<void>(
            ShowWindow(target->handle, show ? SW_SHOWNA : SW_HIDE));
    }
    return true;
#elif defined(VOXEL_X11)
    DesktopState& desktop = state();
    Display* display = x11_display(desktop.window);
    if (display == nullptr) {
        return false;
    }
    const XErrorSilence silence;
    EmbeddedWindow* target = embedded_window(desktop, display, process_id);
    if (target == nullptr) {
        return false;
    }
    const float scale = pixel_ratio(desktop.window);
    const WindowRect placement = scaled_rect(rect, scale);
    const bool large_enough = placement.width >= minimum_embedded_extent &&
                              placement.height >= minimum_embedded_extent;
    const bool show = visible && large_enough;

    if (show && (!target->placed || !same_rect(target->applied, placement))) {
        XMoveResizeWindow(display, target->handle, placement.x, placement.y,
                          static_cast<unsigned int>(placement.width),
                          static_cast<unsigned int>(placement.height));
        target->applied = placement;
        target->placed = true;
        target->cutouts.clear();
        clear_clip(display, *target);
    }
    if (show && !same_cutouts(target->cutouts, cutouts)) {
        clip_embedded_window(display, *target, rect, cutouts, scale);
        target->cutouts.assign(cutouts.begin(), cutouts.end());
    }
    if (target->visible != show) {
        target->visible = show;
        if (show) {
            XMapWindow(display, target->handle);
            XSetInputFocus(display, target->handle, RevertToParent,
                           CurrentTime);
        } else {
            XUnmapWindow(display, target->handle);
            XSetInputFocus(display, x11_window(desktop.window), RevertToParent,
                           CurrentTime);
        }
    }
    static_cast<void>(XFlush(display));
    return true;
#else
    static_cast<void>(process_id);
    static_cast<void>(rect);
    static_cast<void>(visible);
    static_cast<void>(cutouts);
    return false;
#endif
}

void release_embedded_window(std::uint64_t process_id) {
#if defined(_WIN32) || defined(VOXEL_X11)
    DesktopState& desktop = state();
    std::erase_if(desktop.embedded, [process_id](const EmbeddedWindow& entry) {
        return entry.process_id == process_id;
    });
#else
    static_cast<void>(process_id);
#endif
}

void request_quit() {
    SDL_Event event{};
    event.type = SDL_EVENT_QUIT;
    static_cast<void>(SDL_PushEvent(&event));
}

void set_window_title(std::string_view title) {
    SDL_Window* window = state().window;
    if (window == nullptr) {
        return;
    }
    const std::string owned{title};
    static_cast<void>(SDL_SetWindowTitle(window, owned.c_str()));
}

namespace {

/** @brief Returns the storage for the last requested display mode. */
DisplayMode& current_display_mode() {
    static DisplayMode mode = DisplayMode::Windowed;
    return mode;
}

/** @brief Returns the storage for the requested render resolution. */
DisplaySize& requested_render_resolution() {
    static DisplaySize size{};
    return size;
}

/** @brief Reports whether a borderless window of this size spans the whole
 * desktop. */
bool covers_desktop(SDL_Window* window, DisplayMode mode, DisplaySize size) {
    if (mode != DisplayMode::Borderless) {
        return false;
    }
    const SDL_DisplayMode* desktop =
        SDL_GetDesktopDisplayMode(SDL_GetDisplayForWindow(window));
    return desktop != nullptr && size.width >= desktop->w &&
           size.height >= desktop->h;
}

/** @brief Centres the window on the display it occupies. */
void center_on_display(SDL_Window* window) {
    static_cast<void>(SDL_SetWindowPosition(
        window, SDL_WINDOWPOS_CENTERED_DISPLAY(SDL_GetDisplayForWindow(window)),
        SDL_WINDOWPOS_CENTERED_DISPLAY(SDL_GetDisplayForWindow(window))));
    static_cast<void>(SDL_SyncWindow(window));
}

} // namespace

bool set_display_mode(DisplayMode mode, DisplaySize size) {
    SDL_Window* window = state().window;
    if (window == nullptr) {
        return false;
    }
    bool applied = SDL_SetWindowFullscreen(window, false);
    static_cast<void>(SDL_SyncWindow(window));
    if (mode == DisplayMode::Fullscreen || covers_desktop(window, mode, size)) {
        applied = SDL_SetWindowFullscreenMode(window, nullptr) && applied;
        applied = SDL_SetWindowFullscreen(window, true) && applied;
    } else {
        if (size.width <= 0 || size.height <= 0) {
            return false;
        }
        applied =
            SDL_SetWindowBordered(window, mode == DisplayMode::Windowed) &&
            applied;
        static_cast<void>(SDL_SyncWindow(window));
        constexpr int attempts = 4;
        for (int attempt = 0; attempt < attempts; ++attempt) {
            applied =
                SDL_SetWindowSize(window, size.width, size.height) && applied;
            static_cast<void>(SDL_SyncWindow(window));
            int width{};
            int height{};
            if (SDL_GetWindowSizeInPixels(window, &width, &height) &&
                width == size.width && height == size.height) {
                break;
            }
        }
        center_on_display(window);
    }
    static_cast<void>(SDL_SyncWindow(window));
    if (applied) {
        current_display_mode() = mode;
    }
    return applied;
}

DisplayMode display_mode() noexcept {
    return current_display_mode();
}

void set_render_resolution(DisplaySize size) {
    requested_render_resolution() = size;
}

DisplaySize render_resolution() noexcept {
    return requested_render_resolution();
}

DisplaySize window_size() noexcept {
    SDL_Window* window = state().window;
    DisplaySize size{};
    if (window != nullptr) {
        static_cast<void>(
            SDL_GetWindowSizeInPixels(window, &size.width, &size.height));
    }
    return size;
}

DisplaySize desktop_size() noexcept {
    SDL_Window* window = state().window;
    const SDL_DisplayID display = window != nullptr
                                      ? SDL_GetDisplayForWindow(window)
                                      : SDL_GetPrimaryDisplay();
    const SDL_DisplayMode* mode = SDL_GetDesktopDisplayMode(display);
    return mode != nullptr ? DisplaySize{mode->w, mode->h} : DisplaySize{};
}

float display_scale() noexcept {
    SDL_Window* window = state().window;
    if (window == nullptr) {
        return 1.0F;
    }
    const float scale = SDL_GetWindowDisplayScale(window);
    return scale > 0.0F ? scale : 1.0F;
}

std::filesystem::path executable_path() {
#if defined(_WIN32)
    std::array<wchar_t, 4096> buffer{};
    const DWORD length = GetModuleFileNameW(nullptr, buffer.data(),
                                            static_cast<DWORD>(buffer.size()));
    if (length == 0 || length >= buffer.size()) {
        return {};
    }
    return std::filesystem::path{std::wstring{buffer.data(), length}};
#else
    std::error_code failure;
    std::filesystem::path resolved =
        std::filesystem::read_symlink("/proc/self/exe", failure);
    if (!failure) {
        return resolved;
    }
    return {};
#endif
}

std::filesystem::path preference_directory(std::string_view organization,
                                           std::string_view application) {
    char* path = SDL_GetPrefPath(std::string{organization}.c_str(),
                                 std::string{application}.c_str());
    if (path == nullptr) {
        return {};
    }
    std::filesystem::path value{path};
    SDL_free(path);
    return value;
}

bool open_path(const std::filesystem::path& path) {
    std::error_code failure;
    if (!std::filesystem::exists(path, failure)) {
        return false;
    }
    return SDL_OpenURL(file_url(path).c_str());
}

bool reveal_path(const std::filesystem::path& path) {
    std::error_code failure;
    if (!std::filesystem::exists(path, failure)) {
        return false;
    }
#if defined(_WIN32)
    const std::wstring arguments =
        L"/select,\"" + std::filesystem::absolute(path, failure).wstring() +
        L"\"";
    const HINSTANCE result =
        ShellExecuteW(nullptr, L"open", L"explorer.exe", arguments.c_str(),
                      nullptr, SW_SHOWNORMAL);
    return std::bit_cast<std::intptr_t>(result) > 32;
#else
    const std::filesystem::path directory =
        std::filesystem::is_directory(path, failure) ? path
                                                     : path.parent_path();
    return SDL_OpenURL(file_url(directory).c_str());
#endif
}

} // namespace voxel
