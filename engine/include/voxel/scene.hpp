#pragma once

#include <memory>
#include <span>
#include <voxel/camera.hpp>
#include <voxel/environment.hpp>
#include <voxel/handle.hpp>
#include <voxel/light.hpp>
#include <voxel/voxel_grid.hpp>

namespace voxel {

class Scene final {
  public:
    Scene();
    ~Scene();

    Scene(Scene&&) noexcept;
    Scene& operator=(Scene&&) noexcept;
    Scene(const Scene&) = delete;
    Scene& operator=(const Scene&) = delete;

    [[nodiscard]] CameraHandle create_camera();
    [[nodiscard]] Camera& camera(CameraHandle handle);
    [[nodiscard]] const Camera& camera(CameraHandle handle) const;
    [[nodiscard]] bool has_camera(CameraHandle handle) const noexcept;
    void destroy_camera(CameraHandle handle);
    void set_current_camera(CameraHandle handle);
    [[nodiscard]] CameraHandle current_camera() const noexcept;
    [[nodiscard]] const Camera* find_current_camera() const noexcept;

    [[nodiscard]] VoxelGridHandle create_voxel_grid(GridDims dims,
                                                    Vec3 origin = {});
    [[nodiscard]] VoxelGrid& voxel_grid(VoxelGridHandle handle);
    [[nodiscard]] const VoxelGrid& voxel_grid(VoxelGridHandle handle) const;
    [[nodiscard]] bool has_voxel_grid(VoxelGridHandle handle) const noexcept;
    void destroy_voxel_grid(VoxelGridHandle handle);
    [[nodiscard]] std::span<const VoxelGridHandle> voxel_grids() const noexcept;

    [[nodiscard]] DirectionalLight& sun() noexcept;
    [[nodiscard]] const DirectionalLight& sun() const noexcept;
    [[nodiscard]] Environment& environment() noexcept;
    [[nodiscard]] const Environment& environment() const noexcept;

  private:
    struct Impl;
    std::unique_ptr<Impl> impl_;
};

} // namespace voxel
