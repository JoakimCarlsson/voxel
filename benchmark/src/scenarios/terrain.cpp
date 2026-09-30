#include "terrain.hpp"

#include "scenario.hpp"
#include "scenarios/staging.hpp"

#include <algorithm>
#include <cmath>

namespace voxel::bench {

namespace {

constexpr std::uint32_t terrain_side = 32;
constexpr std::uint32_t terrain_seed = 1337;
constexpr float chunk_metres =
    static_cast<float>(terrain_chunk_voxels) * VoxelGrid::voxel_size_meters;

class Terrain final : public Scenario {
  public:
    Terrain()
        : generator_{terrain_seed}, order_{centre_out_order(terrain_side)} {}

    [[nodiscard]] std::string_view name() const override {
        return "terrain";
    }

    [[nodiscard]] std::string_view unit() const override {
        return "chunks";
    }

    [[nodiscard]] std::uint32_t first_units() const override {
        return 9;
    }

    [[nodiscard]] std::uint32_t last_units() const override {
        return terrain_side * terrain_side;
    }

    void build(Scene& scene) override {
        const DirectionalLightHandle sun = add_camera_and_sun(scene);
        scene.directional_light(sun).set_direction({0.35F, -0.85F, 0.4F});
        Environment& environment = scene.environment();
        environment.set_background_mode(BackgroundMode::Sky);
        environment.set_sky_model(SkyModel::Physical);
        Clouds clouds = environment.clouds();
        clouds.enabled = true;
        environment.set_clouds(clouds);
        scene.world_volume().set_enabled(true);
        scene.world_volume().set_origin({-51.2F, -0.4F, -51.2F});
        scene.world_volume().set_size({102.4F, 25.6F, 102.4F});
    }

    void raise(Scene& scene, UnitRange range) override {
        const std::int32_t middle = static_cast<std::int32_t>(terrain_side / 2);
        for (std::uint32_t index = range.from;
             index < range.to && index < order_.size(); ++index) {
            const std::uint32_t cell = order_[index];
            const ChunkCoord chunk{
                static_cast<std::int32_t>(cell % terrain_side) - middle,
                static_cast<std::int32_t>(cell / terrain_side) - middle};
            const TerrainChunk data = generator_.generate(chunk);
            const VoxelGridHandle handle = scene.create_voxel_grid(
                data.dims, {static_cast<float>(chunk.x) * chunk_metres, 0.0F,
                            static_cast<float>(chunk.z) * chunk_metres});
            VoxelGrid& grid = scene.voxel_grid(handle);
            for (const MaterialId id :
                 {material_band_first(MaterialType::Rock),
                  material_band_first(MaterialType::Dirt),
                  material_band_first(MaterialType::Foliage),
                  material_band_first(MaterialType::Plaster)}) {
                grid.set_material(id, default_material(id));
            }
            grid.set_cells(data.cells);
        }
    }

    [[nodiscard]] CameraShot shot(std::uint32_t units) const override {
        const float extent =
            std::min(std::sqrt(static_cast<float>(std::max(units, 1U))),
                     static_cast<float>(terrain_side)) *
            chunk_metres;
        return {
            {0.0F, 6.0F, 0.0F}, 0.55F * extent + 25.0F, 0.25F * extent + 15.0F};
    }

  private:
    TerrainGenerator generator_;
    std::vector<std::uint32_t> order_;
};

} // namespace

std::unique_ptr<Scenario> make_terrain() {
    return std::make_unique<Terrain>();
}

} // namespace voxel::bench
