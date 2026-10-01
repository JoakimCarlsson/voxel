#include "scenario.hpp"
#include "scenarios/district.hpp"
#include "scenarios/staging.hpp"

#include <algorithm>
#include <cmath>
#include <set>

namespace voxel::bench {

namespace {

constexpr std::uint32_t plume_lattice = 64;
constexpr float plume_pitch = 4.0F;
constexpr float tile_size = 25.0F;

/** Returns the volumetric smoke effect. */
ParticleEffectAsset smoke_effect() {
    ParticleEffectAsset effect;
    effect.amount = 96;
    effect.lifetime = 4.0F;
    effect.direction = {0.0F, 1.0F, 0.0F};
    effect.spread_degrees = 20.0F;
    effect.gravity = {0.0F, 0.4F, 0.0F};
    effect.parameter(ParticleParameterId::InitialVelocity).minimum = 1.0F;
    effect.parameter(ParticleParameterId::InitialVelocity).maximum = 2.0F;
    effect.color = {0.55F, 0.55F, 0.58F};
    effect.draw.sprite = ParticleSprite::Smoke;
    effect.draw.shading = ParticleShading::Volumetric;
    effect.draw.size = 1.2F;
    return effect;
}

/** Volumetric smoke plumes on a lattice, one emitter per unit. */
class Smoke final : public Scenario {
  public:
    /** Prepares the order in which lattice cells are filled. */
    Smoke() : order_{centre_out_order(plume_lattice)} {}

    /** Returns the scenario name, "smoke". */
    [[nodiscard]] std::string_view name() const override {
        return "smoke";
    }

    /** Returns the load unit, "emitters". */
    [[nodiscard]] std::string_view unit() const override {
        return "emitters";
    }

    /** Returns the load of the first stage: 4. */
    [[nodiscard]] std::uint32_t first_units() const override {
        return 4;
    }

    /** Adds the camera and sun and registers the smoke effect. */
    void build(Scene& scene) override {
        add_camera_and_sun(scene);
        effect_ = scene.particles().add_effect(smoke_effect());
    }

    /**
     * Adds an emitter per unit, and the ground tile under it when it is new.
     */
    void raise(Scene& scene, UnitRange range) override {
        for (std::uint32_t index = range.from; index < range.to; ++index) {
            const std::uint32_t cell = order_[index % order_.size()];
            const float middle = 0.5F * static_cast<float>(plume_lattice - 1);
            const std::uint32_t row = cell / plume_lattice;
            const Vec3 position{
                (static_cast<float>(cell % plume_lattice) - middle) *
                    plume_pitch,
                0.1F, (static_cast<float>(row) - middle) * plume_pitch};
            const int tile_x =
                static_cast<int>(std::floor(position.x / tile_size));
            const int tile_z =
                static_cast<int>(std::floor(position.z / tile_size));
            if (tiles_.insert({tile_x, tile_z}).second) {
                add_ground_tile(scene,
                                {static_cast<float>(tile_x) * tile_size, 0.0F,
                                 static_cast<float>(tile_z) * tile_size});
            }
            const ParticleEmitterHandle handle =
                scene.particles().create_emitter();
            ParticleEmitter& emitter = scene.particles().emitter(handle);
            emitter.set_effect(effect_);
            emitter.set_seed(index + 1);
            Transform transform{};
            transform.origin = position;
            emitter.teleport(transform);
        }
    }

    /** Frames the field of plumes. */
    [[nodiscard]] CameraShot shot(std::uint32_t units) const override {
        const float extent =
            std::min(std::sqrt(static_cast<float>(std::max(units, 1U))),
                     static_cast<float>(plume_lattice)) *
            plume_pitch;
        return {
            {0.0F, 3.0F, 0.0F}, 0.8F * extent + 16.0F, 0.3F * extent + 8.0F};
    }

  private:
    std::vector<std::uint32_t> order_;
    std::set<std::pair<int, int>> tiles_;
    ParticleEffectHandle effect_{};
};

} // namespace

std::unique_ptr<Scenario> make_smoke() {
    return std::make_unique<Smoke>();
}

} // namespace voxel::bench
