#pragma once

#include "platform/window/window.hpp"

#include <cstdint>
#include <string_view>
#include <voxel/input.hpp>
#include <voxel/math.hpp>

namespace voxel {

/**
 * Receives the raw window events in the shape Dear ImGui's IO takes them: the
 * Dear ImGui platform backend implements it over ImGuiIO. The mouse cursor
 * request goes through set_cursor_shape in voxel/desktop.hpp, whose CursorShape
 * values are numbered as ImGuiMouseCursor, and the clipboard through
 * clipboard_text and set_clipboard_text there. Text composition is started with
 * Window::set_text_input and placed with Window::set_text_input_area.
 */
class PlatformEventSink {
  public:
    virtual ~PlatformEventSink() = default;
    /** @brief The held modifiers, reported before every event they apply to. */
    virtual void modifiers(std::uint32_t bits) = 0;
    /** @brief A key changed; character is the Unicode scalar it types on the
     * current layout, or zero. */
    virtual void key(PhysicalKey key, std::uint32_t character,
                     bool pressed) = 0;
    /** @brief Text was typed, as UTF-8. */
    virtual void text(std::string_view utf8) = 0;
    /** @brief The pointer moved to a position in window coordinates. */
    virtual void mouse_position(Vec2 position) = 0;
    /** @brief The pointer left the window. */
    virtual void pointer_left() = 0;
    /** @brief A mouse button changed. */
    virtual void mouse_button(MouseButton button, bool pressed) = 0;
    /** @brief The wheel scrolled, in lines. */
    virtual void mouse_wheel(Vec2 delta) = 0;
    /** @brief The window gained or lost input focus. */
    virtual void focus(bool focused) = 0;
};

/**
 * @brief Hands a window event to a sink.
 * @param event The window event.
 * @param sink Receives the event; events it has no call for are dropped.
 */
void dispatch_platform_event(const WindowEvent& event, PlatformEventSink& sink);

} // namespace voxel
