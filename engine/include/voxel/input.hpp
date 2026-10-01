#pragma once

#include <cstdint>
#include <limits>
#include <string>
#include <string_view>
#include <unordered_map>
#include <vector>
#include <voxel/math.hpp>

namespace voxel {

/**
 * Keyboard keys the input service tracks.
 */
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

/**
 * Mouse buttons the input service tracks.
 */
enum class MouseButton : std::uint8_t {
    left,
    middle,
    right,
    side_back,
    side_forward,
    count
};

/**
 * How the mouse cursor is presented and constrained.
 */
enum class MouseMode : std::uint8_t { Visible, Captured, Confined };

/**
 * A single key or mouse button contributing strength to an action.
 */
struct InputBinding {
    enum class Type : std::uint8_t { key, mouse_button };
    Type type{};
    std::uint8_t code{};
    float strength{1.0F};
};

/**
 * Named actions and the physical inputs bound to them.
 */
class InputMap {
  public:
    /**
     * @brief Registers an action; does nothing if it already exists.
     * @param action Action name.
     * @throws std::invalid_argument If the name is empty.
     */
    void add_action(std::string action);
    /**
     * @brief Removes an action and all of its bindings.
     * @param action Action name.
     */
    void erase_action(std::string_view action);
    /**
     * @brief Removes every binding of an action but keeps the action.
     * @param action Action name.
     */
    void clear_bindings(std::string_view action);
    /**
     * @brief Binds a key to an action, creating the action if needed.
     * @param action Action name.
     * @param key Key to bind.
     * @param strength Strength contributed while pressed, in [0, 1].
     * @throws std::invalid_argument If the key or strength is invalid.
     */
    void bind_key(std::string_view action, Key key, float strength = 1.0F);
    /**
     * @brief Binds a mouse button to an action, creating the action if needed.
     * @param action Action name.
     * @param button Button to bind.
     * @param strength Strength contributed while pressed, in [0, 1].
     * @throws std::invalid_argument If the button or strength is invalid.
     */
    void bind_mouse_button(std::string_view action, MouseButton button,
                           float strength = 1.0F);
    /**
     * @brief Reports whether an action is registered.
     * @param action Action name.
     */
    [[nodiscard]] bool has_action(std::string_view action) const;

  private:
    friend class Input;
    std::unordered_map<std::string, std::vector<InputBinding>> actions_;
};

class InputAccess;

/**
 * Per-frame and per-fixed-step input state, queried by action name or device.
 */
class Input {
  public:
    /**
     * @brief Creates the active input service over a map that must outlive it.
     * @param map Action bindings.
     * @throws std::logic_error If another input service is active.
     */
    explicit Input(const InputMap& map);
    /**
     * @brief Deactivates the service.
     */
    ~Input();

    Input(const Input&) = delete;
    Input& operator=(const Input&) = delete;

    /**
     * @brief Returns the active input service.
     * @throws std::logic_error If none is active.
     */
    [[nodiscard]] static Input& get();

    /**
     * @brief Reports whether an action has nonzero strength.
     * @param action Action name.
     */
    [[nodiscard]] bool is_action_pressed(std::string_view action) const;
    /**
     * @brief Reports whether an action became pressed this frame, or this fixed
     * step when called inside one.
     * @param action Action name.
     */
    [[nodiscard]] bool is_action_just_pressed(std::string_view action) const;
    /**
     * @brief Reports whether an action was released this frame, or this fixed
     * step when called inside one.
     * @param action Action name.
     */
    [[nodiscard]] bool is_action_just_released(std::string_view action) const;
    /**
     * @brief Returns the strongest of the action's pressed bindings and
     * injected strength, or 0 if unknown.
     * @param action Action name.
     */
    [[nodiscard]] float get_action_strength(std::string_view action) const;
    /**
     * @brief Returns the positive action strength minus the negative one.
     * @param negative_action Action pulling toward -1.
     * @param positive_action Action pulling toward +1.
     */
    [[nodiscard]] float get_axis(std::string_view negative_action,
                                 std::string_view positive_action) const;
    /**
     * @brief Reports whether a key is held.
     * @param key Key to test.
     */
    [[nodiscard]] bool is_key_pressed(Key key) const noexcept;
    /**
     * @brief Reports whether a mouse button is held.
     * @param button Button to test.
     */
    [[nodiscard]] bool
    is_mouse_button_pressed(MouseButton button) const noexcept;
    /**
     * @brief Returns the cursor position in viewport pixels.
     */
    [[nodiscard]] Vec2 mouse_position() const noexcept;
    /**
     * @brief Returns the cursor position in normalized device coordinates with
     * y up, or zero if the viewport is empty.
     */
    [[nodiscard]] Vec2 mouse_position_ndc() const noexcept;
    /**
     * @brief Returns the cursor movement accumulated this frame.
     */
    [[nodiscard]] Vec2 mouse_delta() const noexcept;
    /**
     * @brief Returns the wheel scroll accumulated this frame.
     */
    [[nodiscard]] Vec2 mouse_wheel() const noexcept;

    /**
     * @brief Presses an action programmatically.
     * @param action Registered action name.
     * @param strength Injected strength, in [0, 1].
     * @throws std::invalid_argument If the action is unknown or the strength
     * invalid.
     */
    void action_press(std::string_view action, float strength = 1.0F);
    /**
     * @brief Clears an action's injected strength.
     * @param action Action name.
     */
    void action_release(std::string_view action);

    /**
     * @brief Sets the requested mouse mode.
     * @param mode New mode.
     */
    void set_mouse_mode(MouseMode mode) noexcept;
    /**
     * @brief Returns the requested mouse mode.
     */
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

    /**
     * @brief Starts a frame, advancing the frame tick and clearing mouse delta
     * and wheel.
     */
    void begin_frame();
    /**
     * @brief Marks the start of a fixed step.
     */
    void begin_step() noexcept;
    /**
     * @brief Marks the end of a fixed step and advances the step tick.
     */
    void end_step() noexcept;
    /**
     * @brief Records a key state change and refreshes actions.
     * @param key Key that changed.
     * @param pressed New state.
     */
    void set_key(Key key, bool pressed);
    /**
     * @brief Records a mouse button state change and refreshes actions.
     * @param button Button that changed.
     * @param pressed New state.
     */
    void set_mouse_button(MouseButton button, bool pressed);
    /**
     * @brief Records the cursor position.
     * @param position Position in viewport pixels.
     */
    void set_mouse_position(Vec2 position);
    /**
     * @brief Records the viewport size used for normalized coordinates.
     * @param size Size in pixels.
     */
    void set_viewport_size(Vec2 size) noexcept;
    /**
     * @brief Accumulates cursor movement for this frame.
     * @param delta Movement to add.
     */
    void add_mouse_delta(Vec2 delta);
    /**
     * @brief Accumulates wheel scroll for this frame.
     * @param delta Scroll to add.
     */
    void add_wheel(Vec2 delta);
    /**
     * @brief Marks every key as released and refreshes actions.
     */
    void release_keys();
    /**
     * @brief Marks every mouse button as released and refreshes actions.
     */
    void release_mouse_buttons();
    /**
     * @brief Releases all keys and mouse buttons.
     */
    void release_all();
    /**
     * @brief Recomputes each action's strength and records press and release
     * ticks.
     */
    void refresh_actions();
};

} // namespace voxel
