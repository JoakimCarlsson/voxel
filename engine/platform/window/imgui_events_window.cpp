#include "platform/window/imgui_events_window.hpp"

namespace voxel {

void dispatch_platform_event(const WindowEvent& event,
                             PlatformEventSink& sink) {
    sink.modifiers(event.modifiers);
    switch (event.kind) {
    case WindowEventKind::key:
        sink.key(event.key, event.character, event.pressed);
        break;
    case WindowEventKind::text:
        sink.text(event.text);
        break;
    case WindowEventKind::pointer_moved:
        sink.mouse_position(event.position);
        break;
    case WindowEventKind::pointer_left:
        sink.pointer_left();
        break;
    case WindowEventKind::mouse_button:
        if (event.button != MouseButton::count) {
            sink.mouse_button(event.button, event.pressed);
        }
        break;
    case WindowEventKind::mouse_wheel:
        sink.mouse_wheel(event.delta);
        break;
    case WindowEventKind::focus_gained:
        sink.focus(true);
        break;
    case WindowEventKind::focus_lost:
        sink.focus(false);
        break;
    default:
        break;
    }
}

} // namespace voxel
