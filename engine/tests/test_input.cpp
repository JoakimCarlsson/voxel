#include "platform/sdl/input_sdl.hpp"
#include "tests/check.hpp"

#include <SDL3/SDL_events.h>

namespace voxel::test {

namespace {

void test_input_actions() {
    InputMap map;
    map.bind_key("move_forward", Key::w);
    map.bind_key("move_forward", Key::up);
    map.bind_key("move_back", Key::s);
    map.bind_mouse_button("fire", MouseButton::left);
    Input input{map};
    VOXEL_CHECK(&Input::get() == &input);
    InputAccess::set_viewport_size(input, Vec2{100.0F, 50.0F});

    InputAccess::begin_frame(input);
    SDL_Event event{};
    event.type = SDL_EVENT_KEY_DOWN;
    event.key.scancode = SDL_SCANCODE_W;
    InputAccess::process_event(input, event);
    VOXEL_CHECK(input.is_action_pressed("move_forward"));
    VOXEL_CHECK(input.is_action_just_pressed("move_forward"));
    VOXEL_CHECK(input.get_axis("move_back", "move_forward") == 1.0F);

    InputAccess::begin_frame(input);
    VOXEL_CHECK(input.is_action_pressed("move_forward"));
    VOXEL_CHECK(!input.is_action_just_pressed("move_forward"));

    event.key.scancode = SDL_SCANCODE_UP;
    InputAccess::process_event(input, event);
    event.type = SDL_EVENT_KEY_UP;
    event.key.scancode = SDL_SCANCODE_W;
    InputAccess::process_event(input, event);
    VOXEL_CHECK(input.is_action_pressed("move_forward"));
    VOXEL_CHECK(!input.is_action_just_released("move_forward"));
    event.key.scancode = SDL_SCANCODE_UP;
    InputAccess::process_event(input, event);
    VOXEL_CHECK(input.is_action_just_released("move_forward"));

    InputAccess::begin_frame(input);
    event.type = SDL_EVENT_MOUSE_MOTION;
    event.motion.x = 40.0F;
    event.motion.y = 20.0F;
    event.motion.xrel = 3.0F;
    event.motion.yrel = -2.0F;
    InputAccess::process_event(input, event);
    VOXEL_CHECK(approx(input.mouse_position().x, 40.0F));
    VOXEL_CHECK(approx(input.mouse_position().y, 20.0F));
    VOXEL_CHECK(approx(input.mouse_position_ndc(), Vec2{-0.2F, 0.2F}));
    VOXEL_CHECK(approx(input.mouse_delta().x, 3.0F));
    VOXEL_CHECK(approx(input.mouse_delta().y, -2.0F));
    InputAccess::begin_frame(input);
    VOXEL_CHECK(approx(input.mouse_delta().x, 0.0F));
    VOXEL_CHECK(approx(input.mouse_delta().y, 0.0F));

    input.action_press("fire", 0.5F);
    VOXEL_CHECK(input.get_action_strength("fire") == 0.5F);
    input.action_release("fire");
    VOXEL_CHECK(input.is_action_just_released("fire"));
}

void test_input_fixed_step() {
    InputMap map;
    map.bind_key("jump", Key::space);
    Input input{map};

    SDL_Event press{};
    press.type = SDL_EVENT_KEY_DOWN;
    press.key.scancode = SDL_SCANCODE_SPACE;

    InputAccess::begin_frame(input);
    InputAccess::process_event(input, press);
    VOXEL_CHECK(input.is_action_just_pressed("jump"));

    InputAccess::begin_frame(input);
    VOXEL_CHECK(!input.is_action_just_pressed("jump"));

    InputAccess::begin_step(input);
    VOXEL_CHECK(input.is_action_just_pressed("jump"));
    InputAccess::end_step(input);

    InputAccess::begin_step(input);
    VOXEL_CHECK(!input.is_action_just_pressed("jump"));
    InputAccess::end_step(input);

    SDL_Event release{};
    release.type = SDL_EVENT_KEY_UP;
    release.key.scancode = SDL_SCANCODE_SPACE;
    InputAccess::begin_frame(input);
    InputAccess::process_event(input, release);
    InputAccess::begin_step(input);
    VOXEL_CHECK(input.is_action_just_released("jump"));
    InputAccess::end_step(input);
}

} // namespace

void test_input() {
    test_input_actions();
    test_input_fixed_step();
}

} // namespace voxel::test
