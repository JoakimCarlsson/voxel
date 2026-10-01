#include "scenario.hpp"
#include "scenarios/staging.hpp"

#include <algorithm>

namespace voxel::bench {

namespace {

constexpr std::uint32_t projectiles_per_wall = 40;
constexpr std::uint32_t wall_width = 240;
constexpr std::uint32_t wall_height = 60;
constexpr std::uint32_t wall_depth = 3;
constexpr float wall_pitch = 8.0F;

/**
 * Fires heavy projectiles at masonry walls, one wall per group of projectiles.
 */
class Barrage final : public Scenario {
  public:
    /** Returns the scenario name, "barrage". */
    [[nodiscard]] std::string_view name() const override {
        return "barrage";
    }

    /** Returns the load unit, "projectiles". */
    [[nodiscard]] std::string_view unit() const override {
        return "projectiles";
    }

    /** Returns the load of the first stage: 40. */
    [[nodiscard]] std::uint32_t first_units() const override {
        return 40;
    }

    /** Configures destruction and adds the camera and sun. */
    void build(Scene& scene) override {
        scene.destruction_settings().minimum_impact_speed = 4.0F;
        scene.destruction_settings().maximum_damage_radius = 0.25F;
        add_camera_and_sun(scene);
    }

    /** Adds projectiles, with a new arena and wall for each group. */
    void raise(Scene& scene, UnitRange range) override {
        for (std::uint32_t index = range.from; index < range.to; ++index) {
            const std::uint32_t wall = index / projectiles_per_wall;
            const std::uint32_t slot = index % projectiles_per_wall;
            const float z = static_cast<float>(wall) * wall_pitch;
            if (slot == 0) {
                add_arena(scene, {{-0.5F, 0.0F, z - 4.0F},
                                  max_grid_voxels,
                                  80,
                                  2,
                                  MaterialType::Unbreakable});
                add_masonry_wall(scene, {0.0F, 0.0F, z}, wall_width,
                                 wall_height, wall_depth);
            }
            add_projectile(scene,
                           {0.6F + 0.58F * static_cast<float>(slot),
                            0.5F + 5.0F * fraction(slot, 0.618F), z + 3.5F},
                           3, MaterialType::HeavyMetal, {0.0F, 0.0F, -15.0F});
        }
    }

    /** Frames all the walls. */
    [[nodiscard]] CameraShot shot(std::uint32_t units) const override {
        const std::uint32_t walls = std::max(
            1U, (units + projectiles_per_wall - 1) / projectiles_per_wall);
        const float depth = static_cast<float>(walls) * wall_pitch;
        return {{12.0F, 3.0F, 0.5F * depth},
                std::max(22.0F, 0.9F * depth),
                8.0F + 0.2F * depth};
    }
};

} // namespace

std::unique_ptr<Scenario> make_barrage() {
    return std::make_unique<Barrage>();
}

} // namespace voxel::bench
