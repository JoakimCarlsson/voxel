#include "platform/window/input_window.hpp"

namespace voxel {

Key key_from_physical(PhysicalKey key) {
    switch (key) {
    case PhysicalKey::a:
        return Key::a;
    case PhysicalKey::b:
        return Key::b;
    case PhysicalKey::c:
        return Key::c;
    case PhysicalKey::d:
        return Key::d;
    case PhysicalKey::e:
        return Key::e;
    case PhysicalKey::f:
        return Key::f;
    case PhysicalKey::g:
        return Key::g;
    case PhysicalKey::h:
        return Key::h;
    case PhysicalKey::i:
        return Key::i;
    case PhysicalKey::j:
        return Key::j;
    case PhysicalKey::k:
        return Key::k;
    case PhysicalKey::l:
        return Key::l;
    case PhysicalKey::m:
        return Key::m;
    case PhysicalKey::n:
        return Key::n;
    case PhysicalKey::o:
        return Key::o;
    case PhysicalKey::p:
        return Key::p;
    case PhysicalKey::q:
        return Key::q;
    case PhysicalKey::r:
        return Key::r;
    case PhysicalKey::s:
        return Key::s;
    case PhysicalKey::t:
        return Key::t;
    case PhysicalKey::u:
        return Key::u;
    case PhysicalKey::v:
        return Key::v;
    case PhysicalKey::w:
        return Key::w;
    case PhysicalKey::x:
        return Key::x;
    case PhysicalKey::y:
        return Key::y;
    case PhysicalKey::z:
        return Key::z;
    case PhysicalKey::digit_0:
        return Key::digit_0;
    case PhysicalKey::digit_1:
        return Key::digit_1;
    case PhysicalKey::digit_2:
        return Key::digit_2;
    case PhysicalKey::digit_3:
        return Key::digit_3;
    case PhysicalKey::digit_4:
        return Key::digit_4;
    case PhysicalKey::digit_5:
        return Key::digit_5;
    case PhysicalKey::digit_6:
        return Key::digit_6;
    case PhysicalKey::digit_7:
        return Key::digit_7;
    case PhysicalKey::digit_8:
        return Key::digit_8;
    case PhysicalKey::digit_9:
        return Key::digit_9;
    case PhysicalKey::escape:
        return Key::escape;
    case PhysicalKey::enter:
        return Key::enter;
    case PhysicalKey::tab:
        return Key::tab;
    case PhysicalKey::space:
        return Key::space;
    case PhysicalKey::backspace:
        return Key::backspace;
    case PhysicalKey::insert:
        return Key::insert;
    case PhysicalKey::delete_key:
        return Key::delete_key;
    case PhysicalKey::home:
        return Key::home;
    case PhysicalKey::end:
        return Key::end;
    case PhysicalKey::page_up:
        return Key::page_up;
    case PhysicalKey::page_down:
        return Key::page_down;
    case PhysicalKey::left:
        return Key::left;
    case PhysicalKey::right:
        return Key::right;
    case PhysicalKey::up:
        return Key::up;
    case PhysicalKey::down:
        return Key::down;
    case PhysicalKey::left_shift:
        return Key::left_shift;
    case PhysicalKey::right_shift:
        return Key::right_shift;
    case PhysicalKey::left_control:
        return Key::left_control;
    case PhysicalKey::right_control:
        return Key::right_control;
    case PhysicalKey::left_alt:
        return Key::left_alt;
    case PhysicalKey::right_alt:
        return Key::right_alt;
    case PhysicalKey::f1:
        return Key::f1;
    case PhysicalKey::f2:
        return Key::f2;
    case PhysicalKey::f3:
        return Key::f3;
    case PhysicalKey::f4:
        return Key::f4;
    case PhysicalKey::f5:
        return Key::f5;
    case PhysicalKey::f6:
        return Key::f6;
    case PhysicalKey::f7:
        return Key::f7;
    case PhysicalKey::f8:
        return Key::f8;
    case PhysicalKey::f9:
        return Key::f9;
    case PhysicalKey::f10:
        return Key::f10;
    case PhysicalKey::f11:
        return Key::f11;
    case PhysicalKey::f12:
        return Key::f12;
    default:
        return Key::unknown;
    }
}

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

void InputAccess::process_event(Input& input, const WindowEvent& event,
                                bool capture_mouse, bool capture_keyboard) {
    const bool is_mouse_event = event.kind == WindowEventKind::mouse_button ||
                                event.kind == WindowEventKind::pointer_moved ||
                                event.kind == WindowEventKind::mouse_wheel;
    const bool is_keyboard_event = event.kind == WindowEventKind::key;
    if (capture_mouse && is_mouse_event) {
        input.release_mouse_buttons();
        return;
    }
    if (capture_keyboard && is_keyboard_event) {
        input.release_keys();
        return;
    }

    switch (event.kind) {
    case WindowEventKind::key:
        input.set_key(key_from_physical(event.key), event.pressed);
        break;
    case WindowEventKind::mouse_button:
        input.set_mouse_button(event.button, event.pressed);
        break;
    case WindowEventKind::pointer_moved:
        input.set_mouse_position(event.position);
        input.add_mouse_delta(event.delta);
        break;
    case WindowEventKind::mouse_wheel:
        input.add_wheel(event.delta);
        break;
    case WindowEventKind::focus_lost:
        input.release_all();
        break;
    default:
        break;
    }
}

} // namespace voxel
