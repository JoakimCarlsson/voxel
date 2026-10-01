#pragma once

#include <optional>
#include <vector>
#include <voxel/particles.hpp>
#include <voxel/voxel_grid.hpp>

namespace voxel {

/** Particle collider that sweeps segments against a set of voxel grids. */
class GridParticleCollider final : public ParticleCollider {
  public:
    /** @brief Removes every registered grid. */
    void clear() noexcept;
    /**
     * @brief Registers a grid to collide against; it must outlive the
     * collider's use.
     * @param grid Grid to register.
     */
    void add(const VoxelGrid& grid);
    /** @brief Returns whether no grid is registered. */
    [[nodiscard]] bool empty() const noexcept;

    /**
     * @brief Finds the nearest solid voxel hit along a segment.
     * @param from Segment start in world space.
     * @param to Segment end in world space.
     * @return The nearest contact, or nothing if the segment hits no grid.
     */
    [[nodiscard]] std::optional<ParticleContact> sweep(Vec3 from,
                                                       Vec3 to) const override;

  private:
    /** A registered grid with its cached world bounds and inverse basis. */
    struct Entry {
        const VoxelGrid* grid{};
        Aabb bounds{};
        Basis inverse{};
    };

    /**
     * @brief Sweeps a segment against one grid.
     * @param entry Grid to test.
     * @param from Segment start in world space.
     * @param to Segment end in world space.
     * @param best Nearest hit distance so far; updated when a nearer hit is
     * found.
     * @return The contact if it is nearer than best, otherwise nothing.
     */
    [[nodiscard]] static std::optional<ParticleContact>
    sweep_grid(const Entry& entry, Vec3 from, Vec3 to, float& best);

    std::vector<Entry> entries_;
};

} // namespace voxel
