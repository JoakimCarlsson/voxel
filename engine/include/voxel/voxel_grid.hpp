#pragma once

#include <array>
#include <cstddef>
#include <cstdint>
#include <limits>
#include <span>
#include <vector>
#include <voxel/math.hpp>

namespace voxel {

using MaterialId = std::uint8_t;

struct Material {
    Color color{};
    float density{1000.0F};
    float strength{std::numeric_limits<float>::infinity()};
    float friction{0.6F};
    float restitution{};
    float rolling_resistance{};
};

struct GridDims {
    std::uint32_t x{};
    std::uint32_t y{};
    std::uint32_t z{};
};

struct VoxelCoord {
    std::uint32_t x{};
    std::uint32_t y{};
    std::uint32_t z{};
};

struct VoxelBox {
    VoxelCoord min{};
    VoxelCoord max{};
};

class VoxelGrid final {
  public:
    static constexpr float voxel_size_meters = 0.1F;
    static constexpr std::uint32_t max_dim = 256;
    static constexpr std::size_t palette_size = 256;

    explicit VoxelGrid(GridDims dims, Vec3 origin = {});

    [[nodiscard]] GridDims dims() const noexcept {
        return dims_;
    }
    [[nodiscard]] Vec3 origin() const noexcept {
        return transform_.origin;
    }
    void set_origin(Vec3 origin) noexcept;
    [[nodiscard]] const Transform& transform() const noexcept {
        return transform_;
    }
    void set_transform(const Transform& transform) noexcept;

    [[nodiscard]] bool contains(VoxelCoord coord) const noexcept;
    [[nodiscard]] MaterialId at(VoxelCoord coord) const;
    void set(VoxelCoord coord, MaterialId material);
    void fill(VoxelBox box, MaterialId material);

    void set_material(MaterialId id, Material material) noexcept;
    [[nodiscard]] const Material& material(MaterialId id) const noexcept;

    [[nodiscard]] std::span<const MaterialId> materials() const noexcept;
    [[nodiscard]] std::span<const Material> palette() const noexcept;
    [[nodiscard]] std::uint64_t version() const noexcept {
        return version_;
    }
    [[nodiscard]] std::uint64_t transform_version() const noexcept {
        return transform_version_;
    }

  private:
    [[nodiscard]] std::size_t index_of(VoxelCoord coord) const noexcept;

    GridDims dims_;
    Transform transform_;
    std::vector<MaterialId> voxels_;
    std::array<Material, palette_size> palette_{};
    std::uint64_t version_{1};
    std::uint64_t transform_version_{1};
};

} // namespace voxel
