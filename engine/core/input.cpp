#include <algorithm>
#include <cmath>
#include <stdexcept>
#include <voxel/input.hpp>

namespace voxel {
namespace {

/** The live Input instance that Input::get returns, or null. */
Input* active_input{};

/**
 * @brief Validates a binding or action strength.
 * @param strength Strength to check.
 * @return The strength unchanged.
 * @throws std::invalid_argument When it is not finite or outside 0 to 1.
 */
float checked_strength(float strength) {
    if (!std::isfinite(strength) || strength < 0.0F || strength > 1.0F) {
        throw std::invalid_argument{"input strength must be between 0 and 1"};
    }
    return strength;
}

} // namespace

void InputMap::add_action(std::string action) {
    if (action.empty()) {
        throw std::invalid_argument{"input action must not be empty"};
    }
    actions_.try_emplace(std::move(action));
}

void InputMap::erase_action(std::string_view action) {
    actions_.erase(std::string{action});
}

void InputMap::clear_bindings(std::string_view action) {
    const auto found = actions_.find(std::string{action});
    if (found != actions_.end()) {
        found->second.clear();
    }
}

void InputMap::bind_key(std::string_view action, Key key, float strength) {
    if (key == Key::unknown || key == Key::count) {
        throw std::invalid_argument{"invalid input key"};
    }
    add_action(std::string{action});
    actions_.at(std::string{action})
        .push_back(InputBinding{InputBinding::Type::key,
                                static_cast<std::uint8_t>(key),
                                checked_strength(strength)});
}

void InputMap::bind_mouse_button(std::string_view action, MouseButton button,
                                 float strength) {
    if (button == MouseButton::count) {
        throw std::invalid_argument{"invalid mouse button"};
    }
    add_action(std::string{action});
    actions_.at(std::string{action})
        .push_back(InputBinding{InputBinding::Type::mouse_button,
                                static_cast<std::uint8_t>(button),
                                checked_strength(strength)});
}

bool InputMap::has_action(std::string_view action) const {
    return actions_.contains(std::string{action});
}

Input::Input(const InputMap& map)
    : map_{&map}, keys_(static_cast<std::size_t>(Key::count)),
      mouse_buttons_(static_cast<std::size_t>(MouseButton::count)) {
    if (active_input != nullptr) {
        throw std::logic_error{"only one input service may be active"};
    }
    refresh_actions();
    active_input = this;
}

Input::~Input() {
    active_input = nullptr;
}

Input& Input::get() {
    if (active_input == nullptr) {
        throw std::logic_error{"input service is not active"};
    }
    return *active_input;
}

bool Input::is_action_pressed(std::string_view action) const {
    return get_action_strength(action) > 0.0F;
}

bool Input::is_action_just_pressed(std::string_view action) const {
    const auto found = action_states_.find(std::string{action});
    if (found == action_states_.end()) {
        return false;
    }
    return in_fixed_step_ ? found->second.pressed_step == step_tick_
                          : found->second.pressed_frame == frame_tick_;
}

bool Input::is_action_just_released(std::string_view action) const {
    const auto found = action_states_.find(std::string{action});
    if (found == action_states_.end()) {
        return false;
    }
    return in_fixed_step_ ? found->second.released_step == step_tick_
                          : found->second.released_frame == frame_tick_;
}

float Input::get_action_strength(std::string_view action) const {
    const auto found = action_states_.find(std::string{action});
    return found == action_states_.end() ? 0.0F : found->second.strength;
}

float Input::get_axis(std::string_view negative_action,
                      std::string_view positive_action) const {
    return get_action_strength(positive_action) -
           get_action_strength(negative_action);
}

bool Input::is_key_pressed(Key key) const noexcept {
    const auto index = static_cast<std::size_t>(key);
    return index < keys_.size() && keys_[index];
}

bool Input::is_mouse_button_pressed(MouseButton button) const noexcept {
    const auto index = static_cast<std::size_t>(button);
    return index < mouse_buttons_.size() && mouse_buttons_[index];
}

Vec2 Input::mouse_position() const noexcept {
    return mouse_position_;
}

Vec2 Input::mouse_position_ndc() const noexcept {
    if (!(viewport_size_.x > 0.0F) || !(viewport_size_.y > 0.0F)) {
        return {};
    }
    return {2.0F * mouse_position_.x / viewport_size_.x - 1.0F,
            1.0F - 2.0F * mouse_position_.y / viewport_size_.y};
}
Vec2 Input::mouse_delta() const noexcept {
    return mouse_delta_;
}
Vec2 Input::mouse_wheel() const noexcept {
    return mouse_wheel_;
}

void Input::action_press(std::string_view action, float strength) {
    if (!map_->has_action(action)) {
        throw std::invalid_argument{"unknown input action"};
    }
    action_states_[std::string{action}].injected_strength =
        checked_strength(strength);
    refresh_actions();
}

void Input::action_release(std::string_view action) {
    const auto found = action_states_.find(std::string{action});
    if (found != action_states_.end()) {
        found->second.injected_strength = 0.0F;
        refresh_actions();
    }
}

void Input::begin_frame() {
    ++frame_tick_;
    mouse_delta_ = {};
    mouse_wheel_ = {};
}

void Input::begin_step() noexcept {
    in_fixed_step_ = true;
}

void Input::end_step() noexcept {
    in_fixed_step_ = false;
    ++step_tick_;
}

void Input::set_key(Key key, bool pressed) {
    const auto index = static_cast<std::size_t>(key);
    if (index < keys_.size()) {
        keys_[index] = pressed;
        refresh_actions();
    }
}

void Input::set_mouse_button(MouseButton button, bool pressed) {
    const auto index = static_cast<std::size_t>(button);
    if (index < mouse_buttons_.size()) {
        mouse_buttons_[index] = pressed;
        refresh_actions();
    }
}

void Input::set_mouse_position(Vec2 position) {
    mouse_position_ = position;
}

void Input::set_mouse_mode(MouseMode mode) noexcept {
    mouse_mode_ = mode;
}

MouseMode Input::mouse_mode() const noexcept {
    return mouse_mode_;
}

void Input::set_viewport_size(Vec2 size) noexcept {
    viewport_size_ = size;
}

void Input::add_mouse_delta(Vec2 delta) {
    mouse_delta_.x += delta.x;
    mouse_delta_.y += delta.y;
}

void Input::add_wheel(Vec2 delta) {
    mouse_wheel_.x += delta.x;
    mouse_wheel_.y += delta.y;
}

void Input::release_keys() {
    std::ranges::fill(keys_, false);
    refresh_actions();
}

void Input::release_mouse_buttons() {
    std::ranges::fill(mouse_buttons_, false);
    refresh_actions();
}

void Input::release_all() {
    release_keys();
    release_mouse_buttons();
}

void Input::refresh_actions() {
    for (const auto& [name, bindings] : map_->actions_) {
        ActionState& state = action_states_[name];
        float strength = state.injected_strength;
        for (const InputBinding& binding : bindings) {
            bool pressed = false;
            if (binding.type == InputBinding::Type::key) {
                pressed = keys_[binding.code];
            } else {
                pressed = mouse_buttons_[binding.code];
            }
            if (pressed) {
                strength = std::max(strength, binding.strength);
            }
        }
        if (state.strength == 0.0F && strength > 0.0F) {
            state.pressed_frame = frame_tick_;
            state.pressed_step = step_tick_;
        } else if (state.strength > 0.0F && strength == 0.0F) {
            state.released_frame = frame_tick_;
            state.released_step = step_tick_;
        }
        state.strength = strength;
    }
}

} // namespace voxel
