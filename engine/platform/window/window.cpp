#include "platform/window/window.hpp"

#include <algorithm>
#include <array>
#include <stdexcept>
#include <string>
#include <string_view>

namespace voxel {
namespace {

constexpr std::size_t initial_payload_capacity = 512;
constexpr std::size_t message_capacity = 512;

/** @brief Returns the bytes of a string view. */
[[nodiscard]] const std::uint8_t* bytes_of(std::string_view text) noexcept {
    return reinterpret_cast<const std::uint8_t*>(text.data());
}

/** @brief Maps a window mode to its bridge number. */
[[nodiscard]] std::uint32_t mode_number(WindowMode mode) noexcept {
    switch (mode) {
    case WindowMode::Windowed:
        return 0;
    case WindowMode::Maximized:
        return 1;
    case WindowMode::Fullscreen:
        return 2;
    }
    return 0;
}

/** @brief Builds the bridge flags of a window configuration. */
[[nodiscard]] std::uint32_t config_flags(const WindowConfig& config) noexcept {
    std::uint32_t flags = 0;
    if (config.resizable) {
        flags |= window_flag_resizable;
    }
    if (config.borderless) {
        flags |= window_flag_borderless;
    }
    if (config.always_on_top) {
        flags |= window_flag_always_on_top;
    }
    if (config.embed_host) {
        flags |= window_flag_embed_host;
    }
    return flags;
}

/** @brief Builds an engine event from the bridge record and its payload. */
[[nodiscard]] WindowEvent make_event(const WindowBridgeEvent& record,
                                     const std::uint8_t* payload) {
    WindowEvent event;
    event.kind = static_cast<WindowEventKind>(record.kind);
    event.key = static_cast<PhysicalKey>(record.key);
    event.character = record.character;
    event.button =
        record.button < static_cast<std::uint32_t>(MouseButton::count)
            ? static_cast<MouseButton>(record.button)
            : MouseButton::count;
    event.pressed = record.pressed != 0;
    event.repeat = record.repeat != 0;
    event.modifiers = record.modifiers;
    event.position = Vec2{record.x, record.y};
    event.delta = Vec2{record.dx, record.dy};
    event.width = static_cast<int>(record.width);
    event.height = static_cast<int>(record.height);
    if (record.payload_length > 0) {
        event.text.assign(reinterpret_cast<const char*>(payload),
                          record.payload_length);
    }
    return event;
}

/**
 * @brief Reads the logical or the pixel size of a window.
 * @param window The window.
 * @param pixels True for the size in pixels, false for screen coordinates.
 * @param out Receive the width and the height.
 * @return False when the window could not be read.
 */
[[nodiscard]] bool read_size(const Window& window, bool pixels,
                             std::array<int*, 2> out) noexcept {
    WindowMetrics value;
    if (!window.metrics(value)) {
        return false;
    }
    *out[0] = pixels ? value.pixel_width : value.width;
    *out[1] = pixels ? value.pixel_height : value.height;
    return true;
}

} // namespace

Window::Window(const WindowConfig& config)
    : payload_(initial_payload_capacity) {
    if (config.width <= 0 || config.height <= 0) {
        throw std::runtime_error{"Window size must be positive"};
    }
    const std::string_view title{config.title != nullptr ? config.title : ""};
    const WindowBridgeConfig request{
        bytes_of(title),
        title.size(),
        static_cast<std::int32_t>(config.width),
        static_cast<std::int32_t>(config.height),
        mode_number(config.mode),
        config_flags(config),
        static_cast<std::uint64_t>(config.embed_handle)};
    std::vector<std::uint8_t> message(message_capacity);
    VoxelVoxBuffer buffer{message.data(), message.size(), 0};
    const std::int32_t status = voxel_window_create(&request, &token_, &buffer);
    if (status != window_status_ok) {
        const std::size_t length = std::min(buffer.length, message.size());
        throw std::runtime_error{
            std::string{reinterpret_cast<const char*>(message.data()), length}};
    }
}

Window::~Window() {
    if (token_ != 0) {
        voxel_window_destroy(token_);
    }
}

std::uint64_t Window::token() const noexcept {
    return token_;
}

std::uint64_t Window::native_handle() const noexcept {
    return voxel_window_native_handle(token_);
}

bool Window::take(WindowEvent& event) {
    for (;;) {
        WindowBridgeEvent record{};
        VoxelVoxBuffer buffer{payload_.data(), payload_.size(), 0};
        const std::int32_t status =
            voxel_window_next_event(token_, &record, &buffer);
        if (status == 1) {
            event = make_event(record, payload_.data());
            return true;
        }
        if (status == window_status_buffer_too_small) {
            payload_.resize(buffer.length);
            continue;
        }
        return false;
    }
}

bool Window::poll_event(WindowEvent& event) {
    if (take(event)) {
        return true;
    }
    static_cast<void>(voxel_window_pump(token_, 0));
    return take(event);
}

bool Window::wait_event(WindowEvent& event, int timeout_ms) {
    if (take(event)) {
        return true;
    }
    static_cast<void>(voxel_window_pump(token_, timeout_ms));
    return take(event);
}

bool Window::set_mouse_mode(MouseMode mode) const noexcept {
    const std::uint32_t number = mode == MouseMode::Visible    ? 0U
                                 : mode == MouseMode::Captured ? 1U
                                                               : 2U;
    return voxel_window_set_mouse_mode(token_, number) == 1;
}

void Window::set_text_input(bool enabled) const noexcept {
    voxel_window_set_text_input(token_, enabled ? 1U : 0U);
}

void Window::set_text_input_area(Vec2 position, Vec2 size) const noexcept {
    voxel_window_set_text_input_area(token_, position.x, position.y, size.x,
                                     size.y);
}

bool Window::metrics(WindowMetrics& out) const noexcept {
    WindowBridgeMetrics record{};
    if (voxel_window_metrics(token_, &record) != window_status_ok) {
        return false;
    }
    out.width = record.width;
    out.height = record.height;
    out.pixel_width = record.pixel_width;
    out.pixel_height = record.pixel_height;
    out.scale = record.scale;
    out.focused = (record.flags & window_metric_focused) != 0;
    out.minimized = (record.flags & window_metric_minimized) != 0;
    return true;
}

bool Window::size(int& width, int& height) const noexcept {
    return read_size(*this, false, {&width, &height});
}

bool Window::drawable_size(int& width, int& height) const noexcept {
    return read_size(*this, true, {&width, &height});
}

} // namespace voxel
