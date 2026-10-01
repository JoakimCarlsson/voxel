#include "terrain.hpp"

#include "scenario.hpp"
#include "scenarios/staging.hpp"

#include <algorithm>
#include <atomic>
#include <cmath>
#include <cstdio>
#include <thread>
#include <unordered_map>
#include <utility>
#include <vector>

namespace voxel::bench {

namespace {

constexpr std::uint32_t terrain_seed = 1337;
constexpr float chunk_metres =
    static_cast<float>(terrain_chunk_voxels) * VoxelGrid::voxel_size_meters;
constexpr std::int32_t world_half_chunks = 20;
constexpr std::int32_t world_chunks = 2 * world_half_chunks;
constexpr std::int32_t load_radius = 8;
constexpr std::int32_t keep_radius = load_radius + 2;
constexpr float fixed_step = 1.0F / 60.0F;
constexpr float flight_height = 22.0F;
constexpr float loop_radius = 150.0F;

/** Packs a chunk coordinate into a map key. */
[[nodiscard]] std::uint64_t chunk_key(ChunkCoord chunk) {
    return (static_cast<std::uint64_t>(static_cast<std::uint32_t>(chunk.x))
            << 32U) |
           static_cast<std::uint32_t>(chunk.z);
}

/**
 * Flies the camera in a loop over procedural terrain that is streamed in and
 * out around it.
 */
class Terrain final : public Scenario {
  public:
    /** Creates the scenario with the terrain generator. */
    Terrain() : generator_{terrain_seed} {}

    /** Returns the scenario name, "terrain". */
    [[nodiscard]] std::string_view name() const override {
        return "terrain";
    }

    /** Returns the load unit, "m/s". */
    [[nodiscard]] std::string_view unit() const override {
        return "m/s";
    }

    /** Returns the load of the first stage: 2. */
    [[nodiscard]] std::uint32_t first_units() const override {
        return 2;
    }

    /** Reports that the scenario moves the camera itself. */
    [[nodiscard]] bool controls_camera() const override {
        return true;
    }

    /**
     * Returns the frames at the start of a stage that are not measured: 30.
     */
    [[nodiscard]] std::uint64_t warmup_frames() const override {
        return 30;
    }

    /**
     * Sets up the sky, generates the world, places the camera and streams the
     * first chunks.
     */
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
        scene.world_volume().set_size({102.4F, 25.6F, 102.4F});
        generate_world();
        place_camera(scene);
        stream(scene);
    }

    /**
     * Sets the flight speed to the stage load and resets the streamed chunk
     * count.
     */
    void raise(Scene&, UnitRange range) override {
        speed_ = static_cast<float>(range.to);
        streamed_this_stage_ = 0;
    }

    /** Advances along the path, places the camera and streams chunks. */
    void tick(Scene& scene, std::uint64_t) override {
        distance_ += speed_ * fixed_step;
        place_camera(scene);
        stream(scene);
    }

    /**
     * Reports how many chunks streamed in during the stage and how many are
     * resident.
     */
    [[nodiscard]] std::string verdict(const Scene&) const override {
        char text[96];
        std::snprintf(text, sizeof text, "%u chunks streamed in, %zu resident",
                      streamed_this_stage_, chunks_.size());
        return text;
    }

    /** Returns an unused default shot. */
    [[nodiscard]] CameraShot shot(std::uint32_t) const override {
        return {};
    }

  private:
    /** A resident chunk and its grid. */
    struct LoadedChunk {
        ChunkCoord coord{};
        VoxelGridHandle grid{};
    };

    /** Returns the point on the flight loop after a distance. */
    [[nodiscard]] static Vec3 path_at(float distance) {
        const float angle = distance / loop_radius;
        return {loop_radius * std::cos(angle), 0.0F,
                loop_radius * std::sin(angle)};
    }

    /** Reports whether a chunk lies inside the generated world. */
    [[nodiscard]] static bool in_world(ChunkCoord chunk) {
        return chunk.x >= -world_half_chunks && chunk.x < world_half_chunks &&
               chunk.z >= -world_half_chunks && chunk.z < world_half_chunks;
    }

    /** Generates every chunk of the world across all hardware threads. */
    void generate_world() {
        world_.resize(static_cast<std::size_t>(world_chunks) * world_chunks);
        std::atomic<std::size_t> next{0};
        const auto work = [&] {
            const auto side = static_cast<std::size_t>(world_chunks);
            for (std::size_t index = next++; index < world_.size();
                 index = next++) {
                const ChunkCoord chunk{static_cast<std::int32_t>(index % side) -
                                           world_half_chunks,
                                       static_cast<std::int32_t>(index / side) -
                                           world_half_chunks};
                world_[index] = generator_.generate(chunk);
            }
        };
        std::vector<std::jthread> workers;
        const unsigned count =
            std::max(std::thread::hardware_concurrency(), 1U);
        workers.reserve(count);
        for (unsigned i = 0; i < count; ++i) {
            workers.emplace_back(work);
        }
    }

    /**
     * Places the camera above the terrain and looks ahead along the path.
     */
    void place_camera(Scene& scene) {
        const Vec3 ground = path_at(distance_);
        const float terrain_metres =
            static_cast<float>(generator_.height_at(
                static_cast<std::int64_t>(ground.x * 10.0F),
                static_cast<std::int64_t>(ground.z * 10.0F))) *
            VoxelGrid::voxel_size_meters;
        position_ = {ground.x, terrain_metres + flight_height, ground.z};
        const Vec3 ahead = path_at(distance_ + 30.0F);
        scene.camera(scene.current_camera())
            .look_at_from(position_, {ahead.x, position_.y - 9.0F, ahead.z});
    }

    /** Moves the world volume to the chunk around the camera. */
    void follow_world_volume(Scene& scene) const {
        const float span = 102.4F;
        const float snap = chunk_metres;
        const Vec3 origin{std::floor(position_.x / snap) * snap - 0.5F * span,
                          -0.4F,
                          std::floor(position_.z / snap) * snap - 0.5F * span};
        if (scene.world_volume().origin() != origin) {
            scene.world_volume().set_origin(origin);
        }
    }

    /** Unloads far chunks, loads near ones and moves the world volume. */
    void stream(Scene& scene) {
        const ChunkCoord centre{
            static_cast<std::int32_t>(std::floor(position_.x / chunk_metres)),
            static_cast<std::int32_t>(std::floor(position_.z / chunk_metres))};
        unload_far(scene, centre);
        load_near(scene, centre);
        follow_world_volume(scene);
    }

    /** Destroys the chunks beyond the keep radius. */
    void unload_far(Scene& scene, ChunkCoord centre) {
        std::vector<std::uint64_t> stale;
        for (const auto& [key, chunk] : chunks_) {
            const std::int32_t dx = chunk.coord.x - centre.x;
            const std::int32_t dz = chunk.coord.z - centre.z;
            if (dx * dx + dz * dz > keep_radius * keep_radius) {
                stale.push_back(key);
            }
        }
        for (const std::uint64_t key : stale) {
            scene.destroy_entity(scene.voxel_grid_entity(chunks_[key].grid));
            chunks_.erase(key);
        }
    }

    /** Creates the missing chunks within the load radius, nearest first. */
    void load_near(Scene& scene, ChunkCoord centre) {
        std::vector<std::pair<std::int32_t, ChunkCoord>> missing;
        for (std::int32_t dz = -load_radius; dz <= load_radius; ++dz) {
            for (std::int32_t dx = -load_radius; dx <= load_radius; ++dx) {
                const std::int32_t distance = dx * dx + dz * dz;
                const ChunkCoord chunk{centre.x + dx, centre.z + dz};
                if (distance <= load_radius * load_radius && in_world(chunk) &&
                    !chunks_.contains(chunk_key(chunk))) {
                    missing.emplace_back(distance, chunk);
                }
            }
        }
        std::ranges::sort(missing, {},
                          &std::pair<std::int32_t, ChunkCoord>::first);
        for (const auto& [distance, chunk] : missing) {
            chunks_[chunk_key(chunk)] = {chunk, seed_chunk(scene, chunk)};
            ++streamed_this_stage_;
        }
    }

    /**
     * Creates the grid of a generated chunk and fills it with its cells.
     */
    [[nodiscard]] VoxelGridHandle seed_chunk(Scene& scene,
                                             ChunkCoord chunk) const {
        const std::int32_t column = chunk.x + world_half_chunks;
        const std::int32_t row = chunk.z + world_half_chunks;
        const TerrainChunk& data =
            world_[static_cast<std::size_t>(row) * world_chunks +
                   static_cast<std::size_t>(column)];
        const VoxelGridHandle handle = scene.create_voxel_grid(
            data.dims, {static_cast<float>(chunk.x) * chunk_metres, 0.0F,
                        static_cast<float>(chunk.z) * chunk_metres});
        VoxelGrid& grid = scene.voxel_grid(handle);
        for (const MaterialType type :
             {MaterialType::Rock, MaterialType::Dirt, MaterialType::Foliage,
              MaterialType::Plaster}) {
            const MaterialId id = material_band_first(type);
            grid.set_material(id, default_material(id));
        }
        grid.set_cells(data.cells);
        return handle;
    }

    TerrainGenerator generator_;
    std::vector<TerrainChunk> world_;
    std::unordered_map<std::uint64_t, LoadedChunk> chunks_;
    float speed_{};
    float distance_{};
    Vec3 position_{};
    std::uint32_t streamed_this_stage_{};
};

} // namespace

std::unique_ptr<Scenario> make_terrain() {
    return std::make_unique<Terrain>();
}

} // namespace voxel::bench
