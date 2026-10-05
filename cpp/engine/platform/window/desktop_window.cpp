#include "platform/window/desktop_window.hpp"

#include "platform/window/window_bridge.hpp"

#include <algorithm>
#include <cstddef>
#include <cstdint>
#include <filesystem>
#include <functional>
#include <span>
#include <string>
#include <string_view>
#include <utility>
#include <vector>
#include <voxel/desktop.hpp>

namespace voxel {
namespace {

constexpr std::size_t initial_buffer_capacity = 512;

/** A dialog that has been shown and whose answer has not been delivered. */
struct PendingDialog {
    std::uint64_t token{};
    FileDialogResult result;
};

/** Process-wide desktop integration state, used from the main thread. */
struct DesktopState {
    const Window* window{};
    std::vector<PendingDialog> pending;
    DisplayMode display_mode{DisplayMode::Windowed};
    DisplaySize render_resolution{};
};

/** @brief Returns the singleton desktop state. */
DesktopState& state() {
    static DesktopState value;
    return value;
}

/** @brief Returns the token of the bound window, or zero. */
[[nodiscard]] std::uint64_t window_token() noexcept {
    const Window* window = state().window;
    return window != nullptr ? window->token() : 0;
}

/** @brief Returns the bytes of a string view. */
[[nodiscard]] const std::uint8_t* bytes_of(std::string_view text) noexcept {
    return reinterpret_cast<const std::uint8_t*>(text.data());
}

/**
 * @brief Calls a bridge function that writes into a buffer until the content
 * fits.
 * @param fill Receives the buffer and returns the bridge status.
 * @param out Receives the bytes when the call succeeded.
 * @return True when the bridge reported success.
 */
template <typename Fill>
[[nodiscard]] bool read_buffer(Fill&& fill, std::string& out) {
    std::string storage(initial_buffer_capacity, '\0');
    for (;;) {
        VoxelVoxBuffer buffer{reinterpret_cast<std::uint8_t*>(storage.data()),
                              storage.size(), 0};
        const std::int32_t status = fill(&buffer);
        if (status == window_status_buffer_too_small) {
            storage.assign(buffer.length, '\0');
            continue;
        }
        if (status != window_status_ok) {
            return false;
        }
        out.assign(storage.data(), std::min(buffer.length, storage.size()));
        return true;
    }
}

/** @brief Calls a bridge function that writes a path into a buffer. */
template <typename Fill>
[[nodiscard]] std::filesystem::path read_path(Fill&& fill) {
    std::string text;
    if (!read_buffer(std::forward<Fill>(fill), text)) {
        return {};
    }
    return std::filesystem::path{text};
}

/** @brief Splits a packed list of NUL-terminated paths. */
[[nodiscard]] std::vector<std::filesystem::path>
unpack_paths(std::string_view packed) {
    std::vector<std::filesystem::path> paths;
    while (!packed.empty()) {
        const std::size_t end = packed.find('\0');
        const std::string_view entry = packed.substr(0, end);
        if (!entry.empty()) {
            paths.emplace_back(std::string{entry});
        }
        if (end == std::string_view::npos) {
            break;
        }
        packed.remove_prefix(end + 1);
    }
    return paths;
}

/** @brief Packs dialog filters as `name NUL pattern NUL` repeated. */
[[nodiscard]] std::string pack_filters(const std::vector<FileFilter>& filters) {
    std::string packed;
    for (const FileFilter& filter : filters) {
        packed += filter.name;
        packed.push_back('\0');
        packed += filter.pattern;
        packed.push_back('\0');
    }
    return packed;
}

/** @brief Shows a dialog of a kind and queues its result callback. */
void show_dialog(std::uint32_t kind, const FileDialog& dialog,
                 FileDialogResult result) {
    const std::string title = dialog.title;
    const std::string directory =
        dialog.directory.empty() ? std::string{} : dialog.directory.string();
    const std::string filters = pack_filters(dialog.filters);
    const WindowBridgeDialog request{kind,
                                     dialog.allow_many ? 1U : 0U,
                                     bytes_of(title),
                                     title.size(),
                                     bytes_of(directory),
                                     directory.size(),
                                     bytes_of(filters),
                                     filters.size()};
    std::uint64_t token = 0;
    if (voxel_window_dialog_show(window_token(), &request, &token) !=
        window_status_ok) {
        token = 0;
    }
    state().pending.push_back(PendingDialog{token, std::move(result)});
}

/** What a dialog poll found. */
enum class DialogPoll : std::uint8_t { pending, done, failed };

/** A finished dialog's callback and the paths it chose. */
struct Delivery {
    FileDialogResult result;
    std::vector<std::filesystem::path> paths;
};

/**
 * @brief Asks whether a dialog has closed.
 * @param token The dialog token.
 * @param packed Receives the NUL-terminated paths when it has.
 */
[[nodiscard]] DialogPoll poll_dialog(std::uint64_t token, std::string& packed) {
    std::string storage(initial_buffer_capacity, '\0');
    for (;;) {
        VoxelVoxBuffer buffer{reinterpret_cast<std::uint8_t*>(storage.data()),
                              storage.size(), 0};
        const std::int32_t status = voxel_window_dialog_poll(token, &buffer);
        if (status == 0) {
            return DialogPoll::pending;
        }
        if (status == window_status_buffer_too_small) {
            storage.assign(buffer.length, '\0');
            continue;
        }
        if (status != 1) {
            return DialogPoll::failed;
        }
        packed.assign(storage.data(), std::min(buffer.length, storage.size()));
        return DialogPoll::done;
    }
}

/** @brief Converts window rectangles to their bridge layout. */
[[nodiscard]] WindowBridgeRect bridge_rect(const WindowRect& rect) noexcept {
    return WindowBridgeRect{rect.x, rect.y, rect.width, rect.height};
}

} // namespace

void bind_desktop_window(const Window* window) noexcept {
    state().window = window;
}

void pump_file_dialogs() {
    DesktopState& desktop = state();
    std::vector<Delivery> deliveries;
    std::vector<PendingDialog> waiting;
    for (PendingDialog& dialog : desktop.pending) {
        std::string packed;
        const DialogPoll poll = dialog.token == 0
                                    ? DialogPoll::failed
                                    : poll_dialog(dialog.token, packed);
        if (poll == DialogPoll::pending) {
            waiting.push_back(std::move(dialog));
            continue;
        }
        deliveries.push_back(
            Delivery{std::move(dialog.result), unpack_paths(packed)});
    }
    desktop.pending = std::move(waiting);
    for (const Delivery& delivery : deliveries) {
        if (delivery.result) {
            delivery.result(delivery.paths);
        }
    }
}

void release_desktop_resources() noexcept {
    DesktopState& desktop = state();
    desktop.pending.clear();
    desktop.window = nullptr;
}

void show_open_file_dialog(const FileDialog& dialog, FileDialogResult result) {
    show_dialog(0, dialog, std::move(result));
}

void show_save_file_dialog(const FileDialog& dialog, FileDialogResult result) {
    show_dialog(1, dialog, std::move(result));
}

void show_open_folder_dialog(const FileDialog& dialog,
                             FileDialogResult result) {
    show_dialog(2, dialog, std::move(result));
}

void set_cursor_shape(CursorShape shape) {
    voxel_window_set_cursor_shape(window_token(),
                                  static_cast<std::uint32_t>(shape));
}

std::string clipboard_text() {
    std::string text;
    if (!read_buffer(
            [](VoxelVoxBuffer* buffer) {
                return voxel_window_clipboard_get(buffer);
            },
            text)) {
        return {};
    }
    return text;
}

bool set_clipboard_text(std::string_view text) {
    return voxel_window_clipboard_set(bytes_of(text), text.size()) ==
           window_status_ok;
}

bool window_focused() noexcept {
    const Window* window = state().window;
    WindowMetrics metrics;
    return window != nullptr && window->metrics(metrics) && metrics.focused;
}

void raise_window() {
    voxel_window_raise(window_token());
}

std::uintptr_t window_handle() noexcept {
    return static_cast<std::uintptr_t>(
        voxel_window_native_handle(window_token()));
}

bool embedding_supported() noexcept {
    return voxel_window_embedding_supported(window_token()) != 0;
}

bool place_embedded_window(std::uint64_t process_id, const WindowRect& rect,
                           bool visible, std::span<const WindowRect> cutouts) {
    std::vector<WindowBridgeRect> holes;
    holes.reserve(cutouts.size());
    for (const WindowRect& cutout : cutouts) {
        holes.push_back(bridge_rect(cutout));
    }
    const WindowBridgeRect target = bridge_rect(rect);
    return voxel_window_place_embedded(window_token(), process_id, &target,
                                       visible ? 1U : 0U, holes.data(),
                                       holes.size()) == window_status_ok;
}

void release_embedded_window(std::uint64_t process_id) {
    voxel_window_release_embedded(window_token(), process_id);
}

void request_quit() {
    voxel_window_request_quit(window_token());
}

void set_window_title(std::string_view title) {
    voxel_window_set_title(window_token(), bytes_of(title), title.size());
}

bool set_display_mode(DisplayMode mode, DisplaySize size) {
    if (window_token() == 0) {
        return false;
    }
    const std::uint32_t number = mode == DisplayMode::Windowed     ? 0U
                                 : mode == DisplayMode::Borderless ? 1U
                                                                   : 2U;
    const bool applied =
        voxel_window_set_display_mode(window_token(), number, size.width,
                                      size.height) == window_status_ok;
    if (applied) {
        state().display_mode = mode;
    }
    return applied;
}

DisplayMode display_mode() noexcept {
    return state().display_mode;
}

void set_render_resolution(DisplaySize size) {
    state().render_resolution = size;
}

DisplaySize render_resolution() noexcept {
    return state().render_resolution;
}

DisplaySize window_size() noexcept {
    const Window* window = state().window;
    DisplaySize size{};
    if (window != nullptr) {
        static_cast<void>(window->drawable_size(size.width, size.height));
    }
    return size;
}

DisplaySize desktop_size() noexcept {
    WindowBridgeSize size{};
    if (voxel_window_desktop_size(window_token(), &size) != window_status_ok) {
        return DisplaySize{};
    }
    return DisplaySize{size.width, size.height};
}

float display_scale() noexcept {
    const Window* window = state().window;
    WindowMetrics metrics;
    if (window == nullptr || !window->metrics(metrics) ||
        !(metrics.scale > 0.0F)) {
        return 1.0F;
    }
    return metrics.scale;
}

std::filesystem::path executable_path() {
    return read_path([](VoxelVoxBuffer* buffer) {
        return voxel_window_executable_path(buffer);
    });
}

std::filesystem::path preference_directory(std::string_view organization,
                                           std::string_view application) {
    return read_path([&](VoxelVoxBuffer* buffer) {
        return voxel_window_preference_directory(
            bytes_of(organization), organization.size(), bytes_of(application),
            application.size(), buffer);
    });
}

bool open_path(const std::filesystem::path& path) {
    const std::string text = path.string();
    return voxel_window_open_path(bytes_of(text), text.size(), 0) ==
           window_status_ok;
}

bool reveal_path(const std::filesystem::path& path) {
    const std::string text = path.string();
    return voxel_window_open_path(bytes_of(text), text.size(), 1) ==
           window_status_ok;
}

} // namespace voxel
