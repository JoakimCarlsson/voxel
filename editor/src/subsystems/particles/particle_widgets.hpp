#pragma once

#include <cstddef>
#include <voxel/particle_effect.hpp>

namespace voxel::editor {

/** The value range shown on the vertical axis of a curve editor. */
struct CurveRange {
    float low{};
    float high{1.0F};
};

/**
 * @brief Inserts a point, keeping the points ordered by offset.
 * @param curve Curve modified.
 * @param point Point to add; its offset is clamped to 0 to 1.
 * @return The index of the new point.
 */
[[nodiscard]] std::size_t insert_curve_point(ParticleCurve& curve,
                                             ParticleCurvePoint point);
/**
 * @brief Moves a point without letting it pass its neighbours.
 * @param curve Curve modified.
 * @param index Point to move; ignored when out of range.
 * @param point New offset and value.
 */
void move_curve_point(ParticleCurve& curve, std::size_t index,
                      ParticleCurvePoint point);
/**
 * @brief Removes a point.
 * @param curve Curve modified.
 * @param index Point to remove; ignored when out of range.
 */
void erase_curve_point(ParticleCurve& curve, std::size_t index);
/**
 * @brief Inserts a stop coloured by the gradient at that offset.
 * @param gradient Gradient modified.
 * @param offset Position of the stop, clamped to 0 to 1.
 * @return The index of the new stop.
 */
[[nodiscard]] std::size_t insert_gradient_stop(ParticleGradient& gradient,
                                               float offset);
/** A gradient stop index and the offset it moves to. */
struct GradientMove {
    std::size_t index{};
    float offset{};
};

/**
 * @brief Moves a stop, reordering the stops by offset.
 * @param gradient Gradient modified.
 * @param move Stop index and new offset, clamped to 0 to 1.
 * @return The stop's index after reordering, or the given index when out of
 * range.
 */
[[nodiscard]] std::size_t move_gradient_stop(ParticleGradient& gradient,
                                             GradientMove move);
/**
 * @brief Removes a stop.
 * @param gradient Gradient modified.
 * @param index Stop to remove; ignored when out of range.
 */
void erase_gradient_stop(ParticleGradient& gradient, std::size_t index);

/**
 * @brief Draws an interactive curve editor with smooth, preset and clear
 * controls.
 * @param id ImGui identifier scoping the editor state.
 * @param curve Edited curve; double-click adds a point, drag moves it,
 * right-click removes it.
 * @param range Value range of the vertical axis.
 * @return True when the curve changed this frame.
 */
bool curve_editor(const char* id, ParticleCurve& curve, CurveRange range);
/**
 * @brief Draws an interactive colour gradient editor with a colour and offset
 * editor for the selected stop.
 * @param id ImGui identifier scoping the editor state.
 * @param gradient Edited gradient; double-click adds a stop, drag moves it,
 * right-click removes it.
 * @return True when the gradient changed this frame.
 */
bool gradient_editor(const char* id, ParticleGradient& gradient);

} // namespace voxel::editor
