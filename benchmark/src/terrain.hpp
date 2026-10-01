#pragma once

#include <cstdint>
#include <vector>
#include <voxel/voxel_grid.hpp>

namespace voxel::bench {

inline constexpr std::uint32_t terrain_chunk_voxels = 128;
inline constexpr std::uint32_t terrain_max_height_voxels = 250;

/** The dimensions and cells of one generated terrain chunk. */
struct TerrainChunk {
    GridDims dims{};
    std::vector<MaterialId> cells;
};

/** The position of a chunk on the horizontal chunk grid. */
struct ChunkCoord {
    std::int32_t x{};
    std::int32_t z{};
};

/** A horizontal position in noise space. */
struct NoisePoint {
    float x{};
    float z{};
};

/** The octave count and seed offset of a noise sum. */
struct NoiseLayers {
    std::uint32_t octaves{};
    std::uint32_t salt{};
};

/** Generates seeded procedural terrain chunks. */
class TerrainGenerator {
  public:
    /** Creates a generator from a seed. */
    explicit TerrainGenerator(std::uint32_t seed);

    /**
     * Returns the terrain height in voxels at a world column, clamped to 4 up
     * to the maximum height.
     */
    [[nodiscard]] std::uint32_t height_at(std::int64_t world_x,
                                          std::int64_t world_z) const;
    /**
     * Generates a chunk with surface materials chosen by height and slope.
     */
    [[nodiscard]] TerrainChunk generate(ChunkCoord chunk) const;

  private:
    /** Returns smooth value noise in [0, 1]. */
    [[nodiscard]] float noise(NoisePoint point, std::uint32_t salt) const;
    /** Returns fractal noise in [0, 1], a sum of octaves. */
    [[nodiscard]] float fbm(NoisePoint point, NoiseLayers layers) const;
    /** Returns ridged fractal noise in [0, 1]. */
    [[nodiscard]] float ridged(NoisePoint point, NoiseLayers layers) const;

    std::uint32_t seed_{};
};

} // namespace voxel::bench
