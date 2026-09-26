#pragma once

#include <cstddef>
#include <voxel/particle_effect.hpp>

namespace voxel::editor {

struct CurveRange {
    float low{};
    float high{1.0F};
};

[[nodiscard]] std::size_t insert_curve_point(ParticleCurve& curve,
                                             ParticleCurvePoint point);
void move_curve_point(ParticleCurve& curve, std::size_t index,
                      ParticleCurvePoint point);
void erase_curve_point(ParticleCurve& curve, std::size_t index);
[[nodiscard]] std::size_t insert_gradient_stop(ParticleGradient& gradient,
                                               float offset);
struct GradientMove {
    std::size_t index{};
    float offset{};
};

[[nodiscard]] std::size_t move_gradient_stop(ParticleGradient& gradient,
                                             GradientMove move);
void erase_gradient_stop(ParticleGradient& gradient, std::size_t index);

bool curve_editor(const char* id, ParticleCurve& curve, CurveRange range);
bool gradient_editor(const char* id, ParticleGradient& gradient);

} // namespace voxel::editor
