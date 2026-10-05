#pragma once

#include <array>
#include <cstddef>
#include <cstdint>
#include <span>
#include <vector>
#include <voxel/material.hpp>
#include <voxel/math.hpp>

namespace voxel {

/** @brief Grid extent in voxels per axis. */
struct GridDims {
    std::uint32_t x{};
    std::uint32_t y{};
    std::uint32_t z{};
};

/** @brief Integer voxel coordinate. */
struct VoxelCoord {
    std::uint32_t x{};
    std::uint32_t y{};
    std::uint32_t z{};
};

/** @brief Inclusive box of voxel coordinates. */
struct VoxelBox {
    VoxelCoord min{};
    VoxelCoord max{};
};

/**
 * @brief Dense grid of palette-indexed voxels with a pose and a versioned
 * palette.
 *
 * The voxels, the palette and the versions live in the Rust crate
 * `voxel_grid`; this class names them and keeps a read copy of the voxels and
 * the palette that it refreshes when a view is asked for after a write.
 */
class VoxelGrid final {
  public:
    static constexpr float voxel_size_meters = 0.1F;
    static constexpr std::uint32_t max_dim = 256;
    static constexpr std::size_t palette_size = 256;

    /**
     * @brief Creates an empty grid with the default palette.
     * @param dims Extent, each axis within [1, max_dim].
     * @param origin World position of the grid.
     * @throws std::invalid_argument If a dimension is out of range.
     */
    explicit VoxelGrid(GridDims dims, Vec3 origin = {});
    /** @brief Destroys the grid and its Rust storage. */
    ~VoxelGrid();
    VoxelGrid(const VoxelGrid&) = delete;
    VoxelGrid& operator=(const VoxelGrid&) = delete;
    /** @brief Takes over the storage of another grid, which becomes empty. */
    VoxelGrid(VoxelGrid&& other) noexcept;
    /** @brief Takes over the storage of another grid, which becomes empty. */
    VoxelGrid& operator=(VoxelGrid&& other) noexcept;

    /** @brief Returns the grid extent. */
    [[nodiscard]] GridDims dims() const noexcept {
        return dims_;
    }
    /** @brief Returns the world position of the grid. */
    [[nodiscard]] Vec3 origin() const noexcept {
        return transform_.origin;
    }
    /**
     * @brief Moves the grid, bumping the transform version when the origin
     * changes.
     */
    void set_origin(Vec3 origin) noexcept;
    /** @brief Returns the grid pose. */
    [[nodiscard]] const Transform& transform() const noexcept {
        return transform_;
    }
    /**
     * @brief Sets the grid pose, bumping the transform version when it changes.
     */
    void set_transform(const Transform& transform) noexcept;

    /** @brief Reports whether a coordinate lies inside the grid. */
    [[nodiscard]] bool contains(VoxelCoord coord) const noexcept;
    /**
     * @brief Reads the material at a coordinate.
     * @throws std::out_of_range If the coordinate is outside the grid.
     */
    [[nodiscard]] MaterialId at(VoxelCoord coord) const;
    /**
     * @brief Writes the material at a coordinate and bumps the version.
     * @throws std::out_of_range If the coordinate is outside the grid.
     */
    void set(VoxelCoord coord, MaterialId material);
    /**
     * @brief Writes one material across an inclusive box and bumps the version.
     * @throws std::out_of_range If the box is outside the grid.
     * @throws std::invalid_argument If the box is inverted.
     */
    void fill(VoxelBox box, MaterialId material);

    /**
     * @brief Replaces every voxel and bumps the version.
     * @param cells One material per voxel, x fastest then y then z.
     * @throws std::invalid_argument If the count differs from the grid volume.
     */
    void set_cells(std::span<const MaterialId> cells);

    /** @brief Replaces one palette entry and bumps the version. */
    void set_material(MaterialId id, Material material) noexcept;
    /** @brief Returns one palette entry. */
    [[nodiscard]] const Material& material(MaterialId id) const noexcept;
    /**
     * @brief Replaces the whole palette and bumps the version.
     * @throws std::invalid_argument If the palette does not have palette_size
     * entries.
     */
    void set_palette(std::span<const Material> palette);

    /**
     * @brief Returns every voxel, x fastest then y then z.
     * @return A view that stays valid until the next write.
     */
    [[nodiscard]] std::span<const MaterialId> materials() const noexcept;
    /**
     * @brief Returns the palette.
     * @return A view that stays valid until the next write.
     */
    [[nodiscard]] std::span<const Material> palette() const noexcept;
    /**
     * @brief Returns the content version, bumped by every voxel or palette
     * write.
     */
    [[nodiscard]] std::uint64_t version() const noexcept {
        return version_;
    }
    /** @brief Returns the pose version, bumped when the pose changes. */
    [[nodiscard]] std::uint64_t transform_version() const noexcept {
        return transform_version_;
    }

  private:
    friend struct VoxelGridInternal;

    /** @brief Creates a grid over storage Rust already holds. */
    VoxelGrid(std::uint64_t token, GridDims dims) noexcept;
    /** @brief Copies the voxels and the palette from Rust when they changed
     * since the last copy. */
    void refresh_mirror() const noexcept;

    std::uint64_t token_{};
    GridDims dims_{};
    Transform transform_;
    std::uint64_t version_{};
    std::uint64_t transform_version_{};
    mutable std::vector<MaterialId> cells_;
    mutable std::vector<Material> palette_;
    mutable std::uint64_t mirrored_version_{};
};

} // namespace voxel
