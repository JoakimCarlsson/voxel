# Input

```cpp
#include <voxel/input.hpp>
```

The input API separates game actions from physical devices. A game defines
bindings in `App::configure_input`, then reads the `Input` passed to
`App::update`. SDL types remain inside the platform backend.

```cpp
void configure_input(voxel::InputMap& map) override {
    map.bind_key("move_forward", voxel::Key::w);
    map.bind_key("move_forward", voxel::Key::up);
    map.bind_key("detonate", voxel::Key::h);
    map.bind_mouse_button("orbit", voxel::MouseButton::right);
}

void update(voxel::Scene&, const voxel::FrameInfo&,
            const voxel::Input& input) override {
    const float forward = input.get_action_strength("move_forward");
    if (input.is_action_just_pressed("detonate")) {
        detonate();
    }
    if (input.is_action_pressed("orbit")) {
        orbit(input.mouse_delta());
    }
}
```

Bindings create a missing action automatically. Multiple bindings may drive
one action; its strength is the greatest active binding strength. Strengths
are between 0 and 1. `get_axis` subtracts a negative action from a positive
one. `action_press` and `action_release` support tests and future virtual
controls.

Just-pressed and just-released state lasts for one rendered update.
`mouse_delta` and `mouse_wheel` accumulate events for the current frame and
then reset. Focus loss releases physical inputs so actions cannot remain
stuck. Keys identify physical positions, making WASD-style controls independent
of the active keyboard layout.
