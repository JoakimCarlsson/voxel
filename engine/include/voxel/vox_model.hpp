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

struct VoxObject {
    std::string name;
    GridDims dims{};
    std::vector<MaterialId> cells;
};

struct VoxPlacement {
    std::string name;
    Transform transform{};
    std::int32_t parent{-1};
    std::int32_t object{-1};
};

class VoxModel final {
  public:
    VoxModel() = default;

    [[nodiscard]] std::span<const VoxObject> objects() const noexcept {
        return objects_;
    }
    [[nodiscard]] const VoxObject*
    find_object(std::string_view name) const noexcept;
    [[nodiscard]] std::span<const VoxPlacement> placements() const noexcept {
        return placements_;
    }
    [[nodiscard]] std::span<const Material> palette() const noexcept {
        return palette_;
    }

  private:
    friend VoxModel read_vox_model(std::span<const std::byte> bytes);

    std::vector<VoxObject> objects_;
    std::vector<VoxPlacement> placements_;
    std::array<Material, VoxelGrid::palette_size> palette_{};
};

[[nodiscard]] VoxModel read_vox_model(std::span<const std::byte> bytes);
[[nodiscard]] VoxModel load_vox_model(const std::filesystem::path& path);

} // namespace voxel
