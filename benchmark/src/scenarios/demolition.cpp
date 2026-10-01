#include "scenario.hpp"
#include "scenarios/staging.hpp"

#include <algorithm>

namespace voxel::bench {

namespace {

constexpr std::uint32_t towers_per_row = 4;
constexpr float tower_pitch = 6.0F;
constexpr float row_pitch = 8.0F;
constexpr std::uint32_t tower_width = 24;
constexpr std::uint32_t tower_depth = 4;
constexpr std::uint32_t tower_height = 100;
constexpr std::uint32_t hammers_per_tower = 4;

/** Masonry towers, each hit by heavy projectiles. */
class Demolition final : public Scenario {
  public:
    /** Returns the scenario name, "demolition". */
    [[nodiscard]] std::string_view name() const override {
        return "demolition";
    }

    /** Returns the load unit, "towers". */
    [[nodiscard]] std::string_view unit() const override {
        return "towers";
    }

    /** Returns the load of the first stage: 4. */
    [[nodiscard]] std::uint32_t first_units() const override {
        return 4;
    }

    /** Configures destruction and adds the camera and sun. */
    void build(Scene& scene) override {
        scene.destruction_settings().minimum_impact_speed = 4.0F;
        scene.destruction_settings().maximum_damage_radius = 0.6F;
        add_camera_and_sun(scene);
    }

    /**
     * Adds towers, with a new arena per row, and the hammers aimed at each.
     */
    void raise(Scene& scene, UnitRange range) override {
        for (std::uint32_t index = range.from; index < range.to; ++index) {
            const std::uint32_t row = index / towers_per_row;
            const std::uint32_t column = index % towers_per_row;
            const float z = static_cast<float>(row) * row_pitch;
            const float x = static_cast<float>(column) * tower_pitch;
            if (column == 0) {
                add_arena(scene, {{-1.0F, 0.0F, z - 2.0F},
                                  max_grid_voxels,
                                  80,
                                  2,
                                  MaterialType::Unbreakable});
            }
            add_masonry_wall(scene, {x, 0.0F, z}, tower_width, tower_height,
                             tower_depth);
            for (std::uint32_t hit = 0; hit < hammers_per_tower; ++hit) {
                add_projectile(scene,
                               {x + 0.6F + 0.5F * static_cast<float>(hit),
                                1.5F + 2.2F * static_cast<float>(hit),
                                z + 4.5F + 0.9F * static_cast<float>(hit)},
                               6, MaterialType::HeavyMetal,
                               {0.0F, 0.0F, -15.0F});
            }
        }
    }

    /** Frames all the rows. */
    [[nodiscard]] CameraShot shot(std::uint32_t units) const override {
        const std::uint32_t rows =
            std::max(1U, (units + towers_per_row - 1) / towers_per_row);
        const float depth = static_cast<float>(rows) * row_pitch;
        return {{9.0F, 4.0F, 0.5F * depth},
                std::max(26.0F, 1.1F * depth),
                10.0F + 0.2F * depth};
    }
};

} // namespace

std::unique_ptr<Scenario> make_demolition() {
    return std::make_unique<Demolition>();
}

} // namespace voxel::bench
