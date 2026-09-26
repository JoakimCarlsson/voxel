#pragma once

#include <optional>
#include <vector>
#include <voxel/particles.hpp>
#include <voxel/voxel_grid.hpp>

namespace voxel {

class GridParticleCollider final : public ParticleCollider {
  public:
    void clear() noexcept;
    void add(const VoxelGrid& grid);
    [[nodiscard]] bool empty() const noexcept;

    [[nodiscard]] std::optional<ParticleContact> sweep(Vec3 from,
                                                       Vec3 to) const override;

  private:
    struct Entry {
        const VoxelGrid* grid{};
        Aabb bounds{};
        Basis inverse{};
    };

    [[nodiscard]] static std::optional<ParticleContact>
    sweep_grid(const Entry& entry, Vec3 from, Vec3 to, float& best);

    std::vector<Entry> entries_;
};

} // namespace voxel
