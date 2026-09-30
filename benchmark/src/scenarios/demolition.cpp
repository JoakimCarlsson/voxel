#include "scenario.hpp"
#include "scenarios/staging.hpp"

#include <algorithm>

namespace voxel::bench {

namespace {

constexpr std::uint32_t towers_per_row = 4;
constexpr float tower_pitch = 6.0F;
constexpr std::uint32_t tower_footprint = 24;
constexpr std::uint32_t tower_height = 100;

class Demolition final : public Scenario {
  public:
    [[nodiscard]] std::string_view name() const override {
        return "demolition";
    }

    [[nodiscard]] std::string_view unit() const override {
        return "towers";
    }

    [[nodiscard]] std::uint32_t first_units() const override {
        return 4;
    }

    void build(Scene& scene) override {
        scene.destruction_settings().minimum_impact_speed = 4.0F;
        scene.destruction_settings().maximum_damage_radius = 0.35F;
        add_camera_and_sun(scene);
    }

    void raise(Scene& scene, UnitRange range) override {
        for (std::uint32_t index = range.from; index < range.to; ++index) {
            const std::uint32_t row = index / towers_per_row;
            const std::uint32_t column = index % towers_per_row;
            const float z = static_cast<float>(row) * tower_pitch;
            const float x = static_cast<float>(column) * tower_pitch;
            if (column == 0) {
                add_slab(scene, {-1.0F, -0.2F, z - 2.0F},
                         {max_grid_voxels, 2, 60}, MaterialType::Unbreakable,
                         VoxelBodyKind::Static);
            }
            add_masonry_wall(scene, {x, 0.0F, z}, tower_footprint, tower_height,
                             tower_footprint);
            add_projectile(scene, {x + 1.0F, 6.0F, z + 9.0F}, 8,
                           MaterialType::HeavyMetal, {0.0F, 1.0F, -22.0F});
        }
    }

    [[nodiscard]] CameraShot shot(std::uint32_t units) const override {
        const std::uint32_t rows =
            std::max(1U, (units + towers_per_row - 1) / towers_per_row);
        const float depth = static_cast<float>(rows) * tower_pitch;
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
