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

/** @brief Mouse cursor appearance. */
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

/** @brief A file dropped onto the window. */
struct FileDrop {
    std::filesystem::path path;
    Vec2 position{};
};

/** @brief A named file pattern in a dialog. */
struct FileFilter {
    std::string name;
    std::string pattern;
};

/** @brief Configuration of a file dialog. */
struct FileDialog {
    std::string title;
    std::filesystem::path directory;
    std::vector<FileFilter> filters;
    bool allow_many{false};
};

using FileDialogResult =
    std::function<void(std::span<const std::filesystem::path>)>;

/**
 * @brief Shows an open file dialog.
 * @param dialog Dialog configuration.
 * @param result Called with the chosen paths.
 */
void show_open_file_dialog(const FileDialog& dialog, FileDialogResult result);
/**
 * @brief Shows a save file dialog.
 * @param dialog Dialog configuration.
 * @param result Called with the chosen path.
 */
void show_save_file_dialog(const FileDialog& dialog, FileDialogResult result);
/**
 * @brief Shows a folder picker.
 * @param dialog Dialog configuration.
 * @param result Called with the chosen folder.
 */
void show_open_folder_dialog(const FileDialog& dialog, FileDialogResult result);

/**
 * @brief Sets the mouse cursor appearance.
 * @param shape Cursor shape.
 */
void set_cursor_shape(CursorShape shape);

/**
 * @brief Reads the clipboard text.
 * @return Clipboard contents.
 */
[[nodiscard]] std::string clipboard_text();
/**
 * @brief Replaces the clipboard text.
 * @param text Text to store.
 * @return True on success.
 */
bool set_clipboard_text(std::string_view text);

/**
 * @brief Tells whether the window has input focus.
 * @return True when focused.
 */
[[nodiscard]] bool window_focused() noexcept;
/** @brief Raises the window above others. */
void raise_window();
/**
 * @brief Returns the native window handle.
 * @return Platform handle, zero when there is no window.
 */
[[nodiscard]] std::uintptr_t window_handle() noexcept;
/** @brief Asks the main loop to quit. */
void request_quit();
/**
 * @brief Sets the window title.
 * @param title New title.
 */
void set_window_title(std::string_view title);

/** @brief Window presentation mode. */
enum class DisplayMode : std::uint8_t { Windowed, Borderless, Fullscreen };

/** @brief A width and height in pixels. */
struct DisplaySize {
    int width{};
    int height{};
};

/**
 * @brief Changes the window mode and size.
 * @param mode Presentation mode.
 * @param size Window size, or the display size where the mode implies it.
 * @return True on success.
 */
bool set_display_mode(DisplayMode mode, DisplaySize size);
/**
 * @brief Sets the resolution scenes render at, independent of the window size.
 * @param size Render size.
 */
void set_render_resolution(DisplaySize size);
/**
 * @brief Returns the render resolution.
 * @return Render size.
 */
[[nodiscard]] DisplaySize render_resolution() noexcept;
/**
 * @brief Returns the window size.
 * @return Window size in pixels.
 */
[[nodiscard]] DisplaySize window_size() noexcept;
/**
 * @brief Returns the current window mode.
 * @return Window mode.
 */
[[nodiscard]] DisplayMode display_mode() noexcept;
/**
 * @brief Returns the desktop size of the display holding the window.
 * @return Display size in pixels.
 */
[[nodiscard]] DisplaySize desktop_size() noexcept;
/**
 * @brief Returns the display content scale.
 * @return Scale factor.
 */
[[nodiscard]] float display_scale() noexcept;

/**
 * @brief Returns the per-user configuration directory for an application.
 * @param organization Organization name.
 * @param application Application name.
 * @return Directory path.
 */
[[nodiscard]] std::filesystem::path
preference_directory(std::string_view organization,
                     std::string_view application);
/**
 * @brief Returns the path of the running executable.
 * @return Executable path.
 */
[[nodiscard]] std::filesystem::path executable_path();

/**
 * @brief Opens a file or folder with the system default handler.
 * @param path Path to open.
 * @return True on success.
 */
bool open_path(const std::filesystem::path& path);
/**
 * @brief Shows a path in the system file manager.
 * @param path Path to reveal.
 * @return True on success.
 */
bool reveal_path(const std::filesystem::path& path);

/** @brief A rectangle in window or screen pixels. */
struct WindowRect {
    int x{};
    int y{};
    int width{};
    int height{};
};

/**
 * @brief Tells whether another process's window can be embedded.
 * @return True on supported platforms.
 */
[[nodiscard]] bool embedding_supported() noexcept;
/**
 * @brief Positions another process's window over a region.
 * @param process_id Process owning the window.
 * @param rect Target rectangle.
 * @param visible True to show the window.
 * @param cutouts Rectangles of the target left uncovered.
 * @return True on success.
 */
bool place_embedded_window(std::uint64_t process_id, const WindowRect& rect,
                           bool visible,
                           std::span<const WindowRect> cutouts = {});
/**
 * @brief Releases an embedded window.
 * @param process_id Process owning the window.
 */
void release_embedded_window(std::uint64_t process_id);

} // namespace voxel
