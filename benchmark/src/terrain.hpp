#pragma once

#include <cstdint>
#include <vector>
#include <voxel/voxel_grid.hpp>

namespace voxel::bench {

inline constexpr std::uint32_t terrain_chunk_voxels = 128;
inline constexpr std::uint32_t terrain_max_height_voxels = 250;

struct TerrainChunk {
    GridDims dims{};
    std::vector<MaterialId> cells;
};

struct ChunkCoord {
    std::int32_t x{};
    std::int32_t z{};
};

struct NoisePoint {
    float x{};
    float z{};
};

struct NoiseLayers {
    std::uint32_t octaves{};
    std::uint32_t salt{};
};

class TerrainGenerator {
  public:
    explicit TerrainGenerator(std::uint32_t seed);

    [[nodiscard]] std::uint32_t height_at(std::int64_t world_x,
                                          std::int64_t world_z) const;
    [[nodiscard]] TerrainChunk generate(ChunkCoord chunk) const;

  private:
    [[nodiscard]] float noise(NoisePoint point, std::uint32_t salt) const;
    [[nodiscard]] float fbm(NoisePoint point, NoiseLayers layers) const;
    [[nodiscard]] float ridged(NoisePoint point, NoiseLayers layers) const;

    std::uint32_t seed_{};
};

} // namespace voxel::bench
