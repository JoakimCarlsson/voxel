#pragma once

#include "scenarios/district.hpp"

#include <cstdint>
#include <voxel/scene.hpp>

namespace voxel::bench {

/**
 * A weather condition: clouds, fog, wind, precipitation and lightning.
 */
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

/** A lit district under a physical sky with rain and snow emitters. */
class AtmosphereScene {
  public:
    /** Builds the district, the sky and the rain and snow emitters. */
    void build(Scene& scene);
    /**
     * Sets the clouds, fog, haze, wind, surface wetness and snow for a
     * condition.
     */
    void apply(Scene& scene, const Condition& condition);
    /**
     * Follows the camera with the emitters and drives lightning flashes.
     */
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
