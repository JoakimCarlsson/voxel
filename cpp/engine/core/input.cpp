#include "core/input_bridge.hpp"

#include <array>
#include <stdexcept>
#include <utility>
#include <voxel/input.hpp>

namespace voxel {
namespace {

/** The live Input instance that Input::get returns, or null. */
Input* active_input{};

constexpr auto key_count = static_cast<std::size_t>(Key::count);
constexpr auto button_count = static_cast<std::size_t>(MouseButton::count);

/**
 * @brief Views an action name as the bytes the bridge takes.
 * @param action Action name.
 * @return A pointer to its first byte.
 */
[[nodiscard]] const std::uint8_t* bytes_of(std::string_view action) noexcept {
    return reinterpret_cast<const std::uint8_t*>(action.data());
}

/**
 * @brief Raises the exception a refused bridge status stands for.
 * @param status Status the bridge returned; 0 does nothing.
 * @throws std::invalid_argument For every other status.
 */
void check_status(std::uint32_t status) {
    switch (status) {
    case 0:
        return;
    case 1:
        throw std::invalid_argument{"input action must not be empty"};
    case 2:
        throw std::invalid_argument{"invalid input key"};
    case 3:
        throw std::invalid_argument{"input strength must be between 0 and 1"};
    case 4:
        throw std::invalid_argument{"invalid mouse button"};
    default:
        throw std::invalid_argument{"unknown input action"};
    }
}

/**
 * @brief Reads a vector the bridge writes as two floats.
 * @param read Callable taking a float pointer.
 * @return The vector.
 */
template <typename Read> [[nodiscard]] Vec2 read_vec2(Read&& read) noexcept {
    std::array<float, 2> value{};
    read(value.data());
    return {value[0], value[1]};
}

} // namespace

InputMap::InputMap()
    : token_{voxel_input_map_create(key_count, button_count)} {}

InputMap::InputMap(const InputMap& other)
    : token_{voxel_input_map_clone(other.token_)} {}

InputMap& InputMap::operator=(const InputMap& other) {
    if (this != &other) {
        voxel_input_map_assign(token_, other.token_);
    }
    return *this;
}

InputMap::InputMap(InputMap&& other) noexcept
    : token_{std::exchange(other.token_, 0)} {}

InputMap& InputMap::operator=(InputMap&& other) noexcept {
    if (this != &other) {
        voxel_input_map_destroy(token_);
        token_ = std::exchange(other.token_, 0);
    }
    return *this;
}

InputMap::~InputMap() {
    voxel_input_map_destroy(token_);
}

void InputMap::add_action(std::string_view action) const {
    check_status(
        voxel_input_map_add_action(token_, bytes_of(action), action.size()));
}

void InputMap::erase_action(std::string_view action) const {
    voxel_input_map_erase_action(token_, bytes_of(action), action.size());
}

void InputMap::clear_bindings(std::string_view action) const {
    voxel_input_map_clear_bindings(token_, bytes_of(action), action.size());
}

void InputMap::bind_key(std::string_view action, Key key,
                        float strength) const {
    check_status(
        voxel_input_map_bind_key(token_, bytes_of(action), action.size(),
                                 static_cast<std::uint32_t>(key), strength));
}

void InputMap::bind_mouse_button(std::string_view action, MouseButton button,
                                 float strength) const {
    check_status(voxel_input_map_bind_mouse_button(
        token_, bytes_of(action), action.size(),
        static_cast<std::uint32_t>(button), strength));
}

bool InputMap::has_action(std::string_view action) const {
    return voxel_input_map_has_action(token_, bytes_of(action),
                                      action.size()) != 0;
}

Input::Input(const InputMap& map) {
    if (active_input != nullptr) {
        throw std::logic_error{"only one input service may be active"};
    }
    token_ = voxel_input_create(map.token_);
    active_input = this;
}

Input::~Input() {
    voxel_input_destroy(token_);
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
    return voxel_input_action_just_pressed(token_, bytes_of(action),
                                           action.size()) != 0;
}

bool Input::is_action_just_released(std::string_view action) const {
    return voxel_input_action_just_released(token_, bytes_of(action),
                                            action.size()) != 0;
}

float Input::get_action_strength(std::string_view action) const {
    return voxel_input_action_strength(token_, bytes_of(action), action.size());
}

float Input::get_axis(std::string_view negative_action,
                      std::string_view positive_action) const {
    return get_action_strength(positive_action) -
           get_action_strength(negative_action);
}

bool Input::is_key_pressed(Key key) const noexcept {
    return voxel_input_key_pressed(token_, static_cast<std::uint32_t>(key)) !=
           0;
}

bool Input::is_mouse_button_pressed(MouseButton button) const noexcept {
    return voxel_input_mouse_button_pressed(
               token_, static_cast<std::uint32_t>(button)) != 0;
}

Vec2 Input::mouse_position() const noexcept {
    return read_vec2(
        [this](float* out) { voxel_input_mouse_position(token_, out); });
}

Vec2 Input::mouse_position_ndc() const noexcept {
    return read_vec2(
        [this](float* out) { voxel_input_mouse_position_ndc(token_, out); });
}

Vec2 Input::mouse_delta() const noexcept {
    return read_vec2(
        [this](float* out) { voxel_input_mouse_delta(token_, out); });
}

Vec2 Input::mouse_wheel() const noexcept {
    return read_vec2(
        [this](float* out) { voxel_input_mouse_wheel(token_, out); });
}

void Input::action_press(std::string_view action, float strength) const {
    check_status(voxel_input_action_press(token_, bytes_of(action),
                                          action.size(), strength));
}

void Input::action_release(std::string_view action) const {
    voxel_input_action_release(token_, bytes_of(action), action.size());
}

void Input::begin_frame() const {
    voxel_input_begin_frame(token_);
}

void Input::begin_step() const noexcept {
    voxel_input_begin_step(token_);
}

void Input::end_step() const noexcept {
    voxel_input_end_step(token_);
}

void Input::set_key(Key key, bool pressed) const {
    voxel_input_set_key(token_, static_cast<std::uint32_t>(key),
                        pressed ? 1U : 0U);
}

void Input::set_mouse_button(MouseButton button, bool pressed) const {
    voxel_input_set_mouse_button(token_, static_cast<std::uint32_t>(button),
                                 pressed ? 1U : 0U);
}

void Input::set_mouse_position(Vec2 position) const {
    voxel_input_set_mouse_position(token_, position.x, position.y);
}

void Input::set_mouse_mode(MouseMode mode) const noexcept {
    voxel_input_set_mouse_mode(token_, static_cast<std::uint32_t>(mode));
}

MouseMode Input::mouse_mode() const noexcept {
    return static_cast<MouseMode>(voxel_input_mouse_mode(token_));
}

void Input::set_viewport_size(Vec2 size) const noexcept {
    voxel_input_set_viewport_size(token_, size.x, size.y);
}

void Input::add_mouse_delta(Vec2 delta) const {
    voxel_input_add_mouse_delta(token_, delta.x, delta.y);
}

void Input::add_wheel(Vec2 delta) const {
    voxel_input_add_wheel(token_, delta.x, delta.y);
}

void Input::release_keys() const {
    voxel_input_release_keys(token_);
}

void Input::release_mouse_buttons() const {
    voxel_input_release_mouse_buttons(token_);
}

void Input::release_all() const {
    voxel_input_release_all(token_);
}

} // namespace voxel
