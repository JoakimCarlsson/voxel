#include "platform/sdl/ui_events_sdl.hpp"

#include "platform/sdl/input_sdl.hpp"

#include <SDL3/SDL_keyboard.h>

namespace voxel {
namespace {

/** @brief Copies the current shift, control and alt state into an event. */
void apply_modifiers(ui::Event& event) {
    const SDL_Keymod modifiers = SDL_GetModState();
    event.shift = (modifiers & SDL_KMOD_SHIFT) != 0;
    event.control = (modifiers & SDL_KMOD_CTRL) != 0;
    event.alt = (modifiers & SDL_KMOD_ALT) != 0;
}

} // namespace

bool translate_ui_event(const SDL_Event& event, ui::Event& out) {
    out = ui::Event{};
    apply_modifiers(out);
    switch (event.type) {
    case SDL_EVENT_MOUSE_MOTION:
        out.kind = ui::EventKind::MouseMotion;
        out.position = Vec2{event.motion.x, event.motion.y};
        out.relative = Vec2{event.motion.xrel, event.motion.yrel};
        return true;
    case SDL_EVENT_MOUSE_BUTTON_DOWN:
    case SDL_EVENT_MOUSE_BUTTON_UP: {
        const MouseButton button = mouse_button_from_sdl(event.button.button);
        if (button == MouseButton::count) {
            return false;
        }
        out.kind = ui::EventKind::MouseButton;
        out.button = button;
        out.pressed = event.type == SDL_EVENT_MOUSE_BUTTON_DOWN;
        out.position = Vec2{event.button.x, event.button.y};
        return true;
    }
    case SDL_EVENT_MOUSE_WHEEL: {
        float x{};
        float y{};
        SDL_GetMouseState(&x, &y);
        out.kind = ui::EventKind::MouseWheel;
        out.wheel = Vec2{event.wheel.x, event.wheel.y};
        out.position = Vec2{x, y};
        return true;
    }
    case SDL_EVENT_KEY_DOWN:
    case SDL_EVENT_KEY_UP: {
        const Key key = key_from_sdl(event.key.scancode);
        if (key == Key::unknown) {
            return false;
        }
        out.kind = ui::EventKind::Key;
        out.key = key;
        out.pressed = event.type == SDL_EVENT_KEY_DOWN;
        out.repeat = event.key.repeat;
        return true;
    }
    case SDL_EVENT_TEXT_INPUT:
        if (event.text.text == nullptr) {
            return false;
        }
        out.kind = ui::EventKind::Text;
        out.text = event.text.text;
        return !out.text.empty();
    default:
        return false;
    }
}

} // namespace voxel
