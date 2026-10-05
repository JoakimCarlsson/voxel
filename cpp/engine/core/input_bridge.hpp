#pragma once

#include <cstddef>
#include <cstdint>

/**
 * The boundary to the Rust input crate: an action map and the device state
 * evaluated against it. Statuses are 0 accepted, 1 empty action, 2 invalid
 * key, 3 invalid strength, 4 invalid button and 5 unknown action. The calls
 * mirror `engine/rust/voxel_native/src/ffi/input.rs`.
 */
extern "C" {

/** @brief Creates an action map for the given number of key and button codes.
 */
std::uint64_t voxel_input_map_create(std::size_t key_count,
                                     std::size_t button_count);
/** @brief Copies an action map. */
std::uint64_t voxel_input_map_clone(std::uint64_t map);
/** @brief Replaces the contents of a map with those of another. */
void voxel_input_map_assign(std::uint64_t target, std::uint64_t source);
/** @brief Drops an action map. */
void voxel_input_map_destroy(std::uint64_t map);
/** @brief Registers an action. */
std::uint32_t voxel_input_map_add_action(std::uint64_t map,
                                         const std::uint8_t* action,
                                         std::size_t length);
/** @brief Removes an action and its bindings. */
void voxel_input_map_erase_action(std::uint64_t map, const std::uint8_t* action,
                                  std::size_t length);
/** @brief Removes every binding of an action. */
void voxel_input_map_clear_bindings(std::uint64_t map,
                                    const std::uint8_t* action,
                                    std::size_t length);
/** @brief Binds a key to an action. */
std::uint32_t voxel_input_map_bind_key(std::uint64_t map,
                                       const std::uint8_t* action,
                                       std::size_t length, std::uint32_t key,
                                       float strength);
/** @brief Binds a mouse button to an action. */
std::uint32_t voxel_input_map_bind_mouse_button(std::uint64_t map,
                                                const std::uint8_t* action,
                                                std::size_t length,
                                                std::uint32_t button,
                                                float strength);
/** @brief Reports whether an action is registered. */
std::uint32_t voxel_input_map_has_action(std::uint64_t map,
                                         const std::uint8_t* action,
                                         std::size_t length);

/** @brief Creates the device state of a map, which must outlive it. */
std::uint64_t voxel_input_create(std::uint64_t map);
/** @brief Drops a device state. */
void voxel_input_destroy(std::uint64_t input);
/** @brief Returns the strength of an action, 0 if unknown. */
float voxel_input_action_strength(std::uint64_t input,
                                  const std::uint8_t* action,
                                  std::size_t length);
/** @brief Reports whether an action became pressed this frame or step. */
std::uint32_t voxel_input_action_just_pressed(std::uint64_t input,
                                              const std::uint8_t* action,
                                              std::size_t length);
/** @brief Reports whether an action was released this frame or step. */
std::uint32_t voxel_input_action_just_released(std::uint64_t input,
                                               const std::uint8_t* action,
                                               std::size_t length);
/** @brief Presses an action programmatically. */
std::uint32_t voxel_input_action_press(std::uint64_t input,
                                       const std::uint8_t* action,
                                       std::size_t length, float strength);
/** @brief Clears an action's injected strength. */
void voxel_input_action_release(std::uint64_t input, const std::uint8_t* action,
                                std::size_t length);
/** @brief Reports whether a key is held. */
std::uint32_t voxel_input_key_pressed(std::uint64_t input, std::uint32_t key);
/** @brief Reports whether a mouse button is held. */
std::uint32_t voxel_input_mouse_button_pressed(std::uint64_t input,
                                               std::uint32_t button);
/** @brief Writes the cursor position in pixels. */
void voxel_input_mouse_position(std::uint64_t input, float* out);
/** @brief Writes the cursor position in normalized device coordinates. */
void voxel_input_mouse_position_ndc(std::uint64_t input, float* out);
/** @brief Writes the cursor movement of this frame. */
void voxel_input_mouse_delta(std::uint64_t input, float* out);
/** @brief Writes the wheel scroll of this frame. */
void voxel_input_mouse_wheel(std::uint64_t input, float* out);
/** @brief Sets the requested mouse mode. */
void voxel_input_set_mouse_mode(std::uint64_t input, std::uint32_t mode);
/** @brief Returns the requested mouse mode. */
std::uint32_t voxel_input_mouse_mode(std::uint64_t input);
/** @brief Starts a frame. */
void voxel_input_begin_frame(std::uint64_t input);
/** @brief Marks the start of a fixed step. */
void voxel_input_begin_step(std::uint64_t input);
/** @brief Marks the end of a fixed step. */
void voxel_input_end_step(std::uint64_t input);
/** @brief Records a key state change. */
void voxel_input_set_key(std::uint64_t input, std::uint32_t key,
                         std::uint32_t pressed);
/** @brief Records a mouse button state change. */
void voxel_input_set_mouse_button(std::uint64_t input, std::uint32_t button,
                                  std::uint32_t pressed);
/** @brief Records the cursor position. */
void voxel_input_set_mouse_position(std::uint64_t input, float x, float y);
/** @brief Records the viewport size. */
void voxel_input_set_viewport_size(std::uint64_t input, float width,
                                   float height);
/** @brief Accumulates cursor movement. */
void voxel_input_add_mouse_delta(std::uint64_t input, float x, float y);
/** @brief Accumulates wheel scroll. */
void voxel_input_add_wheel(std::uint64_t input, float x, float y);
/** @brief Releases every key. */
void voxel_input_release_keys(std::uint64_t input);
/** @brief Releases every mouse button. */
void voxel_input_release_mouse_buttons(std::uint64_t input);
/** @brief Releases every key and mouse button. */
void voxel_input_release_all(std::uint64_t input);

} // extern "C"
