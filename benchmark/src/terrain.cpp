#include "terrain.hpp"

#include <algorithm>
#include <cmath>
#include <voxel/material.hpp>

namespace voxel::bench {

namespace {

constexpr MaterialId rock = material_band_first(MaterialType::Rock);
constexpr MaterialId dirt = material_band_first(MaterialType::Dirt);
constexpr MaterialId grass = material_band_first(MaterialType::Foliage);
constexpr MaterialId snow = material_band_first(MaterialType::Plaster);
constexpr std::uint32_t grass_depth = 2;
constexpr std::uint32_t dirt_depth = 12;
constexpr std::uint32_t snow_line = 190;
constexpr std::uint32_t beach_line = 40;
constexpr float steep_slope = 1.1F;

/** Hashes a grid point and a seed to an integer. */
[[nodiscard]] std::uint32_t hash(std::uint32_t x, std::uint32_t z,
                                 std::uint32_t seed) noexcept {
    std::uint32_t h = x * 374761393U + z * 668265263U + seed * 2246822519U;
    h = (h ^ (h >> 13U)) * 1274126177U;
    return h ^ (h >> 16U);
}

/** Returns the smoothstep of t. */
[[nodiscard]] float smooth(float t) noexcept {
    return t * t * (3.0F - 2.0F * t);
}

/** Returns the smoothstep of a value between a low and a high bound. */
[[nodiscard]] float smooth_range(float low, float high, float value) noexcept {
    return smooth(std::clamp((value - low) / (high - low), 0.0F, 1.0F));
}

} // namespace

TerrainGenerator::TerrainGenerator(std::uint32_t seed) : seed_{seed} {}

float TerrainGenerator::noise(NoisePoint point, std::uint32_t salt) const {
    const float x = point.x;
    const float z = point.z;
    const float fx = std::floor(x);
    const float fz = std::floor(z);
    const auto ix = static_cast<std::uint32_t>(static_cast<std::int32_t>(fx));
    const auto iz = static_cast<std::uint32_t>(static_cast<std::int32_t>(fz));
    const float tx = smooth(x - fx);
    const float tz = smooth(z - fz);
    const auto corner = [&](std::uint32_t dx, std::uint32_t dz) {
        return static_cast<float>(hash(ix + dx, iz + dz, seed_ + salt) &
                                  0xFFFFU) /
               65535.0F;
    };
    const float low = corner(0, 0) + (corner(1, 0) - corner(0, 0)) * tx;
    const float high = corner(0, 1) + (corner(1, 1) - corner(0, 1)) * tx;
    return low + (high - low) * tz;
}

float TerrainGenerator::fbm(NoisePoint point, NoiseLayers layers) const {
    float x = point.x;
    float z = point.z;
    float sum = 0.0F;
    float amplitude = 0.5F;
    float total = 0.0F;
    for (std::uint32_t octave = 0; octave < layers.octaves; ++octave) {
        sum += amplitude * noise({x, z}, layers.salt + octave * 31U);
        total += amplitude;
        x = x * 2.03F + 17.0F;
        z = z * 2.03F - 11.0F;
        amplitude *= 0.5F;
    }
    return sum / total;
}

float TerrainGenerator::ridged(NoisePoint point, NoiseLayers layers) const {
    float x = point.x;
    float z = point.z;
    float sum = 0.0F;
    float amplitude = 0.5F;
    float total = 0.0F;
    for (std::uint32_t octave = 0; octave < layers.octaves; ++octave) {
        const float ridge =
            1.0F -
            std::abs(2.0F * noise({x, z}, layers.salt + octave * 47U) - 1.0F);
        sum += amplitude * ridge * ridge;
        total += amplitude;
        x = x * 2.1F + 5.0F;
        z = z * 2.1F - 3.0F;
        amplitude *= 0.5F;
    }
    return sum / total;
}

std::uint32_t TerrainGenerator::height_at(std::int64_t world_x,
                                          std::int64_t world_z) const {
    const auto x = static_cast<float>(world_x);
    const auto z = static_cast<float>(world_z);
    const float hills = fbm({x * 0.0022F, z * 0.0022F}, {5, 1});
    const float mask =
        smooth_range(0.36F, 0.6F, fbm({x * 0.0009F, z * 0.0009F}, {3, 200}));
    const float mountains = ridged({x * 0.0035F, z * 0.0035F}, {6, 300}) * mask;
    const float detail = fbm({x * 0.045F, z * 0.045F}, {4, 400}) - 0.5F;
    const float rolling = std::clamp((hills - 0.5F) * 2.6F, -1.0F, 1.0F);
    const float metres =
        6.0F + 5.0F * rolling + 13.0F * mountains + 1.0F * detail;
    const float voxels = metres / VoxelGrid::voxel_size_meters;
    return static_cast<std::uint32_t>(std::clamp(
        voxels, 4.0F, static_cast<float>(terrain_max_height_voxels)));
}

TerrainChunk TerrainGenerator::generate(ChunkCoord chunk) const {
    constexpr std::uint32_t side = terrain_chunk_voxels;
    constexpr std::uint32_t padded = side + 2;
    const std::int64_t origin_x = static_cast<std::int64_t>(chunk.x) * side;
    const std::int64_t origin_z = static_cast<std::int64_t>(chunk.z) * side;
    std::vector<std::uint32_t> heights(static_cast<std::size_t>(padded) *
                                       padded);
    std::uint32_t tallest = 1;
    for (std::uint32_t z = 0; z < padded; ++z) {
        for (std::uint32_t x = 0; x < padded; ++x) {
            const std::uint32_t h =
                height_at(origin_x + x - 1, origin_z + z - 1);
            heights[static_cast<std::size_t>(z) * padded + x] = h;
            tallest = std::max(tallest, h);
        }
    }
    TerrainChunk result;
    result.dims = {side, tallest, side};
    result.cells.assign(static_cast<std::size_t>(side) * tallest * side, 0);
    for (std::uint32_t z = 0; z < side; ++z) {
        for (std::uint32_t x = 0; x < side; ++x) {
            const auto at = [&](std::uint32_t dx, std::uint32_t dz) {
                return static_cast<float>(
                    heights[static_cast<std::size_t>(z + dz) * padded + x +
                            dx]);
            };
            const float slope = 0.5F * (std::abs(at(2, 1) - at(0, 1)) +
                                        std::abs(at(1, 2) - at(1, 0)));
            const std::uint32_t top =
                heights[static_cast<std::size_t>(z + 1) * padded + x + 1];
            MaterialId surface = grass;
            if (top >= snow_line) {
                surface = snow;
            } else if (slope > steep_slope) {
                surface = rock;
            } else if (top < beach_line) {
                surface = dirt;
            }
            for (std::uint32_t y = 0; y < top; ++y) {
                const std::uint32_t depth = top - 1 - y;
                MaterialId material = rock;
                if (depth < grass_depth) {
                    material = surface;
                } else if (depth < grass_depth + dirt_depth &&
                           surface != rock) {
                    material = dirt;
                }
                result.cells[x + static_cast<std::size_t>(side) *
                                     (y + static_cast<std::size_t>(tallest) *
                                              z)] = material;
            }
        }
    }
    return result;
}

} // namespace voxel::bench
