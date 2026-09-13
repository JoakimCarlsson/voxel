#include "platform/sdl/desktop_sdl.hpp"

#include <SDL3/SDL.h>
#include <array>
#include <cstddef>
#include <memory>
#include <mutex>
#include <string>
#include <utility>
#include <vector>
#include <voxel/desktop.hpp>

namespace voxel {
namespace {

using DialogDelivery =
    std::pair<FileDialogResult, std::vector<std::filesystem::path>>;

struct DesktopState {
    SDL_Window* window{};
    std::array<SDL_Cursor*, 9> cursors{};
    std::mutex pending_mutex;
    std::vector<DialogDelivery> pending;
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

} // namespace voxel
