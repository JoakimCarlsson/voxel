#pragma once

#include <array>
#include <cstddef>
#include <cstdint>
#include <filesystem>
#include <span>
#include <string>
#include <string_view>
#include <vector>
#include <voxel/material.hpp>
#include <voxel/math.hpp>
#include <voxel/voxel_grid.hpp>

namespace voxel {

/** @brief One named voxel model of a vox file. */
struct VoxObject {
    std::string name;
    GridDims dims{};
    std::vector<MaterialId> cells;
};

/** @brief A placed instance of an object in the vox scene graph. */
struct VoxPlacement {
    std::string name;
    Transform transform{};
    std::int32_t parent{-1};
    std::int32_t object{-1};
};

/** @brief A parsed vox file: objects, placements and palette. */
class VoxModel final {
  public:
    /** @brief Creates an empty model. */
    VoxModel() = default;

    /** @brief Returns the objects in file order. */
    [[nodiscard]] std::span<const VoxObject> objects() const noexcept {
        return objects_;
    }
    /**
     * @brief Finds an object by name.
     * @return The first match, or nullptr.
     */
    [[nodiscard]] const VoxObject*
    find_object(std::string_view name) const noexcept;
    /** @brief Returns the placements in file order. */
    [[nodiscard]] std::span<const VoxPlacement> placements() const noexcept {
        return placements_;
    }
    /** @brief Returns the palette. */
    [[nodiscard]] std::span<const Material> palette() const noexcept {
        return palette_;
    }

  private:
    friend VoxModel read_vox_model(std::span<const std::byte> bytes);

    std::vector<VoxObject> objects_;
    std::vector<VoxPlacement> placements_;
    std::array<Material, VoxelGrid::palette_size> palette_{};
};

/**
 * @brief Parses vox file contents.
 * @param bytes The whole file.
 * @return The parsed model.
 */
[[nodiscard]] VoxModel read_vox_model(std::span<const std::byte> bytes);
/**
 * @brief Reads and parses a vox file.
 * @param path File to read.
 * @return The parsed model.
 * @throws std::runtime_error If the file cannot be opened or read.
 */
[[nodiscard]] VoxModel load_vox_model(const std::filesystem::path& path);

} // namespace voxel
