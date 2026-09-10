#include "platform/sdl/input_sdl.hpp"

#include <SDL3/SDL_scancode.h>

namespace voxel {
namespace {

Key key_from_sdl(SDL_Scancode code) {
    if (code >= SDL_SCANCODE_A && code <= SDL_SCANCODE_Z) {
        return static_cast<Key>(static_cast<int>(Key::a) + code -
                                SDL_SCANCODE_A);
    }
    if (code >= SDL_SCANCODE_1 && code <= SDL_SCANCODE_9) {
        return static_cast<Key>(static_cast<int>(Key::digit_1) + code -
                                SDL_SCANCODE_1);
    }
    switch (code) {
    case SDL_SCANCODE_0:
        return Key::digit_0;
    case SDL_SCANCODE_ESCAPE:
        return Key::escape;
    case SDL_SCANCODE_RETURN:
        return Key::enter;
    case SDL_SCANCODE_TAB:
        return Key::tab;
    case SDL_SCANCODE_SPACE:
        return Key::space;
    case SDL_SCANCODE_BACKSPACE:
        return Key::backspace;
    case SDL_SCANCODE_INSERT:
        return Key::insert;
    case SDL_SCANCODE_DELETE:
        return Key::delete_key;
    case SDL_SCANCODE_HOME:
        return Key::home;
    case SDL_SCANCODE_END:
        return Key::end;
    case SDL_SCANCODE_PAGEUP:
        return Key::page_up;
    case SDL_SCANCODE_PAGEDOWN:
        return Key::page_down;
    case SDL_SCANCODE_LEFT:
        return Key::left;
    case SDL_SCANCODE_RIGHT:
        return Key::right;
    case SDL_SCANCODE_UP:
        return Key::up;
    case SDL_SCANCODE_DOWN:
        return Key::down;
    case SDL_SCANCODE_LSHIFT:
        return Key::left_shift;
    case SDL_SCANCODE_RSHIFT:
        return Key::right_shift;
    case SDL_SCANCODE_LCTRL:
        return Key::left_control;
    case SDL_SCANCODE_RCTRL:
        return Key::right_control;
    case SDL_SCANCODE_LALT:
        return Key::left_alt;
    case SDL_SCANCODE_RALT:
        return Key::right_alt;
    case SDL_SCANCODE_F1:
        return Key::f1;
    case SDL_SCANCODE_F2:
        return Key::f2;
    case SDL_SCANCODE_F3:
        return Key::f3;
    case SDL_SCANCODE_F4:
        return Key::f4;
    case SDL_SCANCODE_F5:
        return Key::f5;
    case SDL_SCANCODE_F6:
        return Key::f6;
    case SDL_SCANCODE_F7:
        return Key::f7;
    case SDL_SCANCODE_F8:
        return Key::f8;
    case SDL_SCANCODE_F9:
        return Key::f9;
    case SDL_SCANCODE_F10:
        return Key::f10;
    case SDL_SCANCODE_F11:
        return Key::f11;
    case SDL_SCANCODE_F12:
        return Key::f12;
    default:
        return Key::unknown;
    }
}

MouseButton mouse_button_from_sdl(std::uint8_t button) {
    switch (button) {
    case SDL_BUTTON_LEFT:
        return MouseButton::left;
    case SDL_BUTTON_MIDDLE:
        return MouseButton::middle;
    case SDL_BUTTON_RIGHT:
        return MouseButton::right;
    case SDL_BUTTON_X1:
        return MouseButton::side_back;
    case SDL_BUTTON_X2:
        return MouseButton::side_forward;
    default:
        return MouseButton::count;
    }
}

} // namespace

void InputAccess::begin_frame(Input& input) {
    input.begin_frame();
}

void InputAccess::begin_step(Input& input) noexcept {
    input.begin_step();
}

void InputAccess::end_step(Input& input) noexcept {
    input.end_step();
}

void InputAccess::set_viewport_size(Input& input, Vec2 size) noexcept {
    input.set_viewport_size(size);
}

void InputAccess::process_event(Input& input, const SDL_Event& event,
                                bool capture_mouse, bool capture_keyboard) {
    const bool is_mouse_event = event.type == SDL_EVENT_MOUSE_BUTTON_DOWN ||
                                event.type == SDL_EVENT_MOUSE_BUTTON_UP ||
                                event.type == SDL_EVENT_MOUSE_MOTION ||
                                event.type == SDL_EVENT_MOUSE_WHEEL;
    const bool is_keyboard_event =
        event.type == SDL_EVENT_KEY_DOWN || event.type == SDL_EVENT_KEY_UP;
    if (capture_mouse && is_mouse_event) {
        input.release_mouse_buttons();
        return;
    }
    if (capture_keyboard && is_keyboard_event) {
        input.release_keys();
        return;
    }

    switch (event.type) {
    case SDL_EVENT_KEY_DOWN:
    case SDL_EVENT_KEY_UP:
        input.set_key(key_from_sdl(event.key.scancode),
                      event.type == SDL_EVENT_KEY_DOWN);
        break;
    case SDL_EVENT_MOUSE_BUTTON_DOWN:
    case SDL_EVENT_MOUSE_BUTTON_UP:
        input.set_mouse_button(mouse_button_from_sdl(event.button.button),
                               event.type == SDL_EVENT_MOUSE_BUTTON_DOWN);
        break;
    case SDL_EVENT_MOUSE_MOTION:
        input.set_mouse_position(Vec2{event.motion.x, event.motion.y});
        input.add_mouse_delta(Vec2{event.motion.xrel, event.motion.yrel});
        break;
    case SDL_EVENT_MOUSE_WHEEL:
        input.add_wheel(Vec2{event.wheel.x, event.wheel.y});
        break;
    case SDL_EVENT_WINDOW_FOCUS_LOST:
        input.release_all();
        break;
    default:
        break;
    }
}

} // namespace voxel
