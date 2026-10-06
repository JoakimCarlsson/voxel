# Input

```rust
use voxel_engine::{InputMap, InputState, Key, MouseButton};
```

The input API separates game actions from physical devices. A game defines
bindings in `App::configure_input`, then reads the engine-owned `InputState`
from `AppContext::input`. The `voxel_input` crate defines `Map` and `State`,
which `voxel_engine` re-exports as `InputMap` and `InputState`; winit types
remain inside the window layer.

```rust
fn configure_input(&mut self, map: &mut InputMap) {
    map.bind_key("move_forward", Key::W.code(), 1.0).expect("valid binding");
    map.bind_key("move_forward", Key::Up.code(), 1.0).expect("valid binding");
    map.bind_key("detonate", Key::H.code(), 1.0).expect("valid binding");
    map.bind_mouse_button("orbit", MouseButton::Right as usize, 1.0)
        .expect("valid binding");
}

fn update(&mut self, context: &mut AppContext<'_>, _frame: &FrameInfo) -> EngineResult {
    let input = context.input;
    let forward = input.action_strength("move_forward");
    if input.is_action_just_pressed("detonate") {
        self.detonate();
    }
    if input.is_action_pressed("orbit") {
        self.orbit(input.mouse_delta());
    }
    Ok(())
}
```

| Type | Members |
| --- | --- |
| `Key` | `Unknown`, `A` to `Z`, `Digit0` to `Digit9`, `Escape`, `Enter`, `Tab`, `Space`, `Backspace`, `Insert`, `Delete`, `Home`, `End`, `PageUp`, `PageDown`, `Left`, `Right`, `Up`, `Down`, `LeftShift`, `RightShift`, `LeftControl`, `RightControl`, `LeftAlt`, `RightAlt`, `F1` to `F12`; `Key::COUNT`; `code()` is the number the map and state address a key by |
| `MouseButton` | `Left`, `Middle`, `Right`, `Back`, `Forward`; `MOUSE_BUTTON_COUNT` is 5; `button as usize` is the code |
| `MouseMode` | `Visible`, `Captured`, `Confined`, in `voxel_engine::desktop` |

The map and the state work on plain numeric key and button codes, so the
bindings below take `usize`.

`InputMap` has `add_action`, `erase_action`, `clear_bindings`, `bind_key(action,
key, strength)`, `bind_mouse_button(action, button, strength)`, `has_action` and
`actions`. The binders and `add_action` return `Result<(), BindError>`; an
empty action name, an unknown or out-of-range key or button, and a strength
that is not finite or outside 0 to 1 are the errors.

`InputState` reads actions with `is_action_pressed`, `is_action_just_pressed`,
`is_action_just_released` and `action_strength`, and devices with
`is_key_pressed`, `is_mouse_button_pressed`, `mouse_position`,
`mouse_position_ndc`, `mouse_delta` and `mouse_wheel`, the last four as
`[f32; 2]`. There is no axis helper: subtract the strength of a negative
action from a positive one. Choose whether the cursor is visible, captured or
confined to the window with `desktop::set_mouse_mode`, which the engine applies
at the start of the next frame, and read it back with `desktop::mouse_mode`.

Bindings create a missing action automatically. Multiple bindings may drive
one action; its strength is the greatest active binding strength. Strengths
are between 0 and 1. `action_press(map, action, strength)` and
`action_release(map, action)` inject a strength programmatically, for tests
and virtual controls; `action_press` returns `ActionError` for an unknown
action or an invalid strength.

Just-pressed and just-released state lasts for one rendered update, and inside
`App::fixed_update` for one fixed step. `mouse_delta` and `mouse_wheel`
accumulate events for the current frame and then reset. Focus loss releases
physical inputs so actions cannot remain stuck, and so does the interface
taking the mouse or keyboard. Keys identify physical positions, making WASD-style
controls independent of the active keyboard layout.

`mouse_position()` is measured in logical window pixels from the upper-left.
`mouse_position_ndc()` converts it to normalized device coordinates in
`[-1, 1]` with y up, so `(-1, 1)` is the upper-left and `(1, -1)` the
lower-right, and `[0, 0]` while the viewport is empty. The engine updates the
conversion size after every resize. Pair it with `FrameInfo::aspect_ratio`
when passing the position to a camera projection query.

The state is borrowed from the `AppContext` of each callback, so gameplay code
that needs input receives it from the callback rather than from a global.
