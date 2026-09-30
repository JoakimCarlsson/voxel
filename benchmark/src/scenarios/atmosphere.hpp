#pragma once

#include "scenarios/district.hpp"

#include <cstdint>
#include <voxel/scene.hpp>

namespace voxel::bench {

struct Condition {
    const char* name{};
    float cloud_coverage{};
    float cloud_density{};
    float cloud_type{};
    float fog{};
    float wind{};
    float rain{};
    float snow{};
    float lightning{};
};

class AtmosphereScene {
  public:
    void build(Scene& scene);
    void apply(Scene& scene, const Condition& condition);
    void tick(Scene& scene, std::uint64_t frame);

    static constexpr std::uint32_t lit_buildings = 144;

  private:
    District district_;
    ParticleEmitterHandle rain_{};
    ParticleEmitterHandle snow_{};
    Condition current_{};
    DirectionalLightHandle sun_{};
};

} // namespace voxel::bench
