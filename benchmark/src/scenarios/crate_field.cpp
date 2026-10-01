#include "scenario.hpp"
#include "scenarios/staging.hpp"

#include <algorithm>
#include <cmath>
#include <numeric>
#include <string>
#include <vector>
#include <voxel/scene_debug.hpp>

namespace voxel::bench {

namespace {

constexpr std::uint32_t column_height = 8;
constexpr std::uint32_t side = 18;
constexpr std::uint32_t columns_per_slab = side * side;
constexpr std::uint32_t crates_per_slab = columns_per_slab * column_height;
constexpr float slab_pitch = 27.0F;

/** The crate size, drop and slab of one crate field scenario. */
struct FieldSpec {
    const char* name{};
    float crate_half_extent{};
    float drop_height{};
    float stack_gap{};
    MaterialType slab_material{};
    std::uint32_t first_units{};
    std::uint32_t drops_per_raise{};
};

/**
 * Fills slabs with columns of crates, and optionally drops towers on each
 * raise.
 */
class CrateField final : public Scenario {
  public:
    /** Creates the field from its specification. */
    explicit CrateField(FieldSpec spec) : spec_{spec} {
        order_ = centre_out_order(side);
    }

    /** Returns the scenario name from the specification. */
    [[nodiscard]] std::string_view name() const override {
        return spec_.name;
    }

    /** Returns the load unit, "crates". */
    [[nodiscard]] std::string_view unit() const override {
        return "crates";
    }

    /** Returns the load of the first stage from the specification. */
    [[nodiscard]] std::uint32_t first_units() const override {
        return spec_.first_units;
    }

    /** Configures destruction and adds the camera and sun. */
    void build(Scene& scene) override {
        scene.destruction_settings().minimum_impact_speed = 4.0F;
        scene.destruction_settings().maximum_damage_radius = 0.25F;
        add_camera_and_sun(scene);
    }

    /**
     * Adds crates column by column from the centre of each slab, a new arena
     * per slab, then drops towers.
     */
    void raise(Scene& scene, UnitRange range) override {
        const float pitch = spec_.crate_half_extent * 2.0F + 0.2F;
        const float margin =
            0.5F * (static_cast<float>(max_grid_voxels) * 0.1F -
                    static_cast<float>(side) * pitch);
        for (std::uint32_t index = range.from; index < range.to; ++index) {
            const std::uint32_t slab = index / crates_per_slab;
            if (index % crates_per_slab == 0) {
                add_arena(scene,
                          {{static_cast<float>(slab) * slab_pitch, 0.0F, 0.0F},
                           max_grid_voxels,
                           max_grid_voxels,
                           3,
                           spec_.slab_material});
            }
            const std::uint32_t column =
                order_[(index % crates_per_slab) / column_height];
            const std::uint32_t row = column / side;
            const std::uint32_t level = index % column_height;
            CrateSpawn spawn{};
            spawn.half_extent = spec_.crate_half_extent;
            spawn.count = 1;
            spawn.base = {static_cast<float>(slab) * slab_pitch + margin +
                              pitch * static_cast<float>(column % side) +
                              0.03F * static_cast<float>(column % 3),
                          spec_.drop_height + (spec_.crate_half_extent * 2.0F +
                                               spec_.stack_gap) *
                                                  static_cast<float>(level),
                          margin + pitch * static_cast<float>(row) +
                              0.02F * static_cast<float>(column % 5)};
            static_cast<void>(spawn_debug_crates(scene, spawn));
        }
        drop_towers(scene, range.to);
    }

    /** Frames all the slabs. */
    [[nodiscard]] CameraShot shot(std::uint32_t units) const override {
        const std::uint32_t slabs =
            std::max(1U, (units + crates_per_slab - 1) / crates_per_slab);
        const float width = static_cast<float>(slabs) * slab_pitch;
        return {{0.5F * width, 2.0F, 12.0F},
                std::max(24.0F, 0.6F * width + 14.0F),
                std::max(10.0F, 0.25F * width + 6.0F)};
    }

  private:
    /** Drops the specified number of three crate towers over the slab. */
    void drop_towers(Scene& scene, std::uint32_t seed) const {
        for (std::uint32_t drop = 0; drop < spec_.drops_per_raise; ++drop) {
            CrateSpawn spawn{};
            spawn.half_extent = spec_.crate_half_extent;
            spawn.count = 3;
            spawn.base = {2.0F + 3.0F * static_cast<float>(drop),
                          18.0F + fraction(seed + drop, 0.618F), 1.0F};
            static_cast<void>(spawn_debug_crates(scene, spawn));
        }
    }

    FieldSpec spec_;
    std::vector<std::uint32_t> order_;
};

} // namespace

std::unique_ptr<Scenario> make_pile() {
    return std::make_unique<CrateField>(
        FieldSpec{"pile", 0.5F, 0.02F, 0.01F, MaterialType::Unbreakable, 1000});
}

std::unique_ptr<Scenario> make_sparse() {
    return std::make_unique<CrateField>(FieldSpec{
        "sparse", 0.5F, 0.02F, 0.01F, MaterialType::Unbreakable, 1000, 8});
}

std::unique_ptr<Scenario> make_rain() {
    return std::make_unique<CrateField>(
        FieldSpec{"rain", 0.3F, 4.0F, 0.1F, MaterialType::Brick, 25});
}

} // namespace voxel::bench
