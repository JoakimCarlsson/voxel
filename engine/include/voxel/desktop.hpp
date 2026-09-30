#pragma once

#include <cstdint>
#include <filesystem>
#include <functional>
#include <span>
#include <string>
#include <string_view>
#include <vector>
#include <voxel/math.hpp>

namespace voxel {

enum class CursorShape : std::uint8_t {
    Arrow,
    TextInput,
    ResizeAll,
    ResizeVertical,
    ResizeHorizontal,
    ResizeDiagonalUp,
    ResizeDiagonalDown,
    Hand,
    NotAllowed,
};

struct FileDrop {
    std::filesystem::path path;
    Vec2 position{};
};

struct FileFilter {
    std::string name;
    std::string pattern;
};

struct FileDialog {
    std::string title;
    std::filesystem::path directory;
    std::vector<FileFilter> filters;
    bool allow_many{false};
};

using FileDialogResult =
    std::function<void(std::span<const std::filesystem::path>)>;

void show_open_file_dialog(const FileDialog& dialog, FileDialogResult result);
void show_save_file_dialog(const FileDialog& dialog, FileDialogResult result);
void show_open_folder_dialog(const FileDialog& dialog, FileDialogResult result);

void set_cursor_shape(CursorShape shape);

[[nodiscard]] std::string clipboard_text();
bool set_clipboard_text(std::string_view text);

[[nodiscard]] bool window_focused() noexcept;
void raise_window();
[[nodiscard]] std::uintptr_t window_handle() noexcept;
void request_quit();
void set_window_title(std::string_view title);

enum class DisplayMode : std::uint8_t { Windowed, Borderless, Fullscreen };

struct DisplaySize {
    int width{};
    int height{};
};

bool set_display_mode(DisplayMode mode, DisplaySize size);
void set_render_resolution(DisplaySize size);
[[nodiscard]] DisplaySize render_resolution() noexcept;
[[nodiscard]] DisplaySize window_size() noexcept;
[[nodiscard]] DisplayMode display_mode() noexcept;
[[nodiscard]] DisplaySize desktop_size() noexcept;
[[nodiscard]] float display_scale() noexcept;

[[nodiscard]] std::filesystem::path
preference_directory(std::string_view organization,
                     std::string_view application);
[[nodiscard]] std::filesystem::path executable_path();

bool open_path(const std::filesystem::path& path);
bool reveal_path(const std::filesystem::path& path);

struct WindowRect {
    int x{};
    int y{};
    int width{};
    int height{};
};

[[nodiscard]] bool embedding_supported() noexcept;
bool place_embedded_window(std::uint64_t process_id, const WindowRect& rect,
                           bool visible,
                           std::span<const WindowRect> cutouts = {});
void release_embedded_window(std::uint64_t process_id);

} // namespace voxel
