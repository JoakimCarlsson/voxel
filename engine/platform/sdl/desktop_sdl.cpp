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

namespace voxel {
namespace {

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

#if defined(_WIN32)
constexpr int minimum_embedded_extent = 8;

struct WindowSearch {
    DWORD process_id{};
    HWND found{};
};

struct EmbeddedWindow {
    std::uint64_t process_id{};
    HWND handle{};
    WindowRect applied{};
    std::vector<WindowRect> cutouts;
    bool visible{};
    bool placed{};
    bool clipped{};
};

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

using DialogDelivery =
    std::pair<FileDialogResult, std::vector<std::filesystem::path>>;

struct DesktopState {
    SDL_Window* window{};
    std::array<SDL_Cursor*, 9> cursors{};
    std::mutex pending_mutex;
    std::vector<DialogDelivery> pending;
#if defined(_WIN32)
    std::vector<EmbeddedWindow> embedded;
#endif
};

DesktopState& state() {
    static DesktopState value;
    return value;
}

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

struct DialogRequest {
    FileDialogResult result;
    std::vector<SDL_DialogFileFilter> filters;
    std::vector<std::string> filter_storage;
    std::string directory;
};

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

[[nodiscard]] const char* location(const DialogRequest& request) noexcept {
    return request.directory.empty() ? nullptr : request.directory.c_str();
}

[[nodiscard]] const SDL_DialogFileFilter*
filters_of(const DialogRequest& request) noexcept {
    return request.filters.empty() ? nullptr : request.filters.data();
}

#if defined(_WIN32)
[[nodiscard]] HWND native_window(SDL_Window* window) noexcept {
    if (window == nullptr) {
        return nullptr;
    }
    return static_cast<HWND>(
        SDL_GetPointerProperty(SDL_GetWindowProperties(window),
                               SDL_PROP_WINDOW_WIN32_HWND_POINTER, nullptr));
}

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

[[nodiscard]] bool same_rect(const WindowRect& a,
                             const WindowRect& b) noexcept {
    return a.x == b.x && a.y == b.y && a.width == b.width &&
           a.height == b.height;
}

[[nodiscard]] bool same_cutouts(const std::vector<WindowRect>& applied,
                                std::span<const WindowRect> wanted) noexcept {
    return std::ranges::equal(applied, wanted, same_rect);
}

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
#else
    return 0;
#endif
}

bool embedding_supported() noexcept {
#if defined(_WIN32)
    return true;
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
#else
    static_cast<void>(process_id);
    static_cast<void>(rect);
    static_cast<void>(visible);
    static_cast<void>(cutouts);
    return false;
#endif
}

void release_embedded_window(std::uint64_t process_id) {
#if defined(_WIN32)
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
