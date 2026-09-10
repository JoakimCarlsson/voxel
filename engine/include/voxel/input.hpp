#pragma once

#include <cstdint>
#include <limits>
#include <string>
#include <string_view>
#include <unordered_map>
#include <vector>
#include <voxel/math.hpp>

namespace voxel {

enum class Key : std::uint8_t {
    unknown,
    a,
    b,
    c,
    d,
    e,
    f,
    g,
    h,
    i,
    j,
    k,
    l,
    m,
    n,
    o,
    p,
    q,
    r,
    s,
    t,
    u,
    v,
    w,
    x,
    y,
    z,
    digit_0,
    digit_1,
    digit_2,
    digit_3,
    digit_4,
    digit_5,
    digit_6,
    digit_7,
    digit_8,
    digit_9,
    escape,
    enter,
    tab,
    space,
    backspace,
    insert,
    delete_key,
    home,
    end,
    page_up,
    page_down,
    left,
    right,
    up,
    down,
    left_shift,
    right_shift,
    left_control,
    right_control,
    left_alt,
    right_alt,
    f1,
    f2,
    f3,
    f4,
    f5,
    f6,
    f7,
    f8,
    f9,
    f10,
    f11,
    f12,
    count
};

enum class MouseButton : std::uint8_t {
    left,
    middle,
    right,
    side_back,
    side_forward,
    count
};

enum class MouseMode : std::uint8_t { Visible, Captured, Confined };

struct InputBinding {
    enum class Type : std::uint8_t { key, mouse_button };
    Type type{};
    std::uint8_t code{};
    float strength{1.0F};
};

class InputMap {
  public:
    void add_action(std::string action);
    void erase_action(std::string_view action);
    void clear_bindings(std::string_view action);
    void bind_key(std::string_view action, Key key, float strength = 1.0F);
    void bind_mouse_button(std::string_view action, MouseButton button,
                           float strength = 1.0F);
    [[nodiscard]] bool has_action(std::string_view action) const;

  private:
    friend class Input;
    std::unordered_map<std::string, std::vector<InputBinding>> actions_;
};

class InputAccess;

class Input {
  public:
    explicit Input(const InputMap& map);
    ~Input();

    Input(const Input&) = delete;
    Input& operator=(const Input&) = delete;

    [[nodiscard]] static Input& get();

    [[nodiscard]] bool is_action_pressed(std::string_view action) const;
    [[nodiscard]] bool is_action_just_pressed(std::string_view action) const;
    [[nodiscard]] bool is_action_just_released(std::string_view action) const;
    [[nodiscard]] float get_action_strength(std::string_view action) const;
    [[nodiscard]] float get_axis(std::string_view negative_action,
                                 std::string_view positive_action) const;
    [[nodiscard]] bool is_key_pressed(Key key) const noexcept;
    [[nodiscard]] bool
    is_mouse_button_pressed(MouseButton button) const noexcept;
    [[nodiscard]] Vec2 mouse_position() const noexcept;
    [[nodiscard]] Vec2 mouse_position_ndc() const noexcept;
    [[nodiscard]] Vec2 mouse_delta() const noexcept;
    [[nodiscard]] Vec2 mouse_wheel() const noexcept;

    void action_press(std::string_view action, float strength = 1.0F);
    void action_release(std::string_view action);

    void set_mouse_mode(MouseMode mode) noexcept;
    [[nodiscard]] MouseMode mouse_mode() const noexcept;

  private:
    friend class InputAccess;

    static constexpr std::uint64_t no_tick =
        std::numeric_limits<std::uint64_t>::max();

    struct ActionState {
        float strength{};
        float injected_strength{};
        std::uint64_t pressed_frame{no_tick};
        std::uint64_t pressed_step{no_tick};
        std::uint64_t released_frame{no_tick};
        std::uint64_t released_step{no_tick};
    };

    const InputMap* map_{};
    std::unordered_map<std::string, ActionState> action_states_;
    std::vector<bool> keys_;
    std::vector<bool> mouse_buttons_;
    Vec2 mouse_position_{};
    Vec2 viewport_size_{};
    Vec2 mouse_delta_{};
    Vec2 mouse_wheel_{};
    MouseMode mouse_mode_{MouseMode::Visible};
    std::uint64_t frame_tick_{};
    std::uint64_t step_tick_{};
    bool in_fixed_step_{};

    void begin_frame();
    void begin_step() noexcept;
    void end_step() noexcept;
    void set_key(Key key, bool pressed);
    void set_mouse_button(MouseButton button, bool pressed);
    void set_mouse_position(Vec2 position);
    void set_viewport_size(Vec2 size) noexcept;
    void add_mouse_delta(Vec2 delta);
    void add_wheel(Vec2 delta);
    void release_keys();
    void release_mouse_buttons();
    void release_all();
    void refresh_actions();
};

} // namespace voxel
