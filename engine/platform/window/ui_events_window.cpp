#include "platform/window/ui_events_window.hpp"

#include "platform/window/input_window.hpp"

namespace voxel {
namespace {

/** @brief Copies the shift, control and alt state of a window event into a UI
 * event. */
void apply_modifiers(const WindowEvent& event, ui::Event& out) {
    out.shift = (event.modifiers & modifier_shift) != 0;
    out.control = (event.modifiers & modifier_control) != 0;
    out.alt = (event.modifiers & modifier_alt) != 0;
}

} // namespace

bool translate_ui_event(const WindowEvent& event, ui::Event& out) {
    out = ui::Event{};
    apply_modifiers(event, out);
    switch (event.kind) {
    case WindowEventKind::pointer_moved:
        out.kind = ui::EventKind::MouseMotion;
        out.position = event.position;
        out.relative = event.delta;
        return true;
    case WindowEventKind::mouse_button:
        if (event.button == MouseButton::count) {
            return false;
        }
        out.kind = ui::EventKind::MouseButton;
        out.button = event.button;
        out.pressed = event.pressed;
        out.position = event.position;
        return true;
    case WindowEventKind::mouse_wheel:
        out.kind = ui::EventKind::MouseWheel;
        out.wheel = event.delta;
        out.position = event.position;
        return true;
    case WindowEventKind::key: {
        const Key key = key_from_physical(event.key);
        if (key == Key::unknown) {
            return false;
        }
        out.kind = ui::EventKind::Key;
        out.key = key;
        out.pressed = event.pressed;
        out.repeat = event.repeat;
        return true;
    }
    case WindowEventKind::text:
        out.kind = ui::EventKind::Text;
        out.text = event.text;
        return !out.text.empty();
    default:
        return false;
    }
}

} // namespace voxel
