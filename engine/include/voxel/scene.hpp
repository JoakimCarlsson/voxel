#pragma once

#include <memory>
#include <span>
#include <voxel/camera.hpp>
#include <voxel/environment.hpp>
#include <voxel/handle.hpp>
#include <voxel/light.hpp>
#include <voxel/physics_world.hpp>
#include <voxel/voxel_body.hpp>
#include <voxel/voxel_grid.hpp>
#include <voxel/world_volume.hpp>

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

    [[nodiscard]] VoxelBodyHandle
    create_voxel_body(const VoxelBodyConfig& config);
    [[nodiscard]] bool has_voxel_body(VoxelBodyHandle handle) const noexcept;
    void destroy_voxel_body(VoxelBodyHandle handle);
    [[nodiscard]] std::span<const VoxelBodyHandle>
    voxel_bodies() const noexcept;
    [[nodiscard]] VoxelGridHandle voxel_body_grid(VoxelBodyHandle handle) const;
    [[nodiscard]] VoxelBodyKind voxel_body_kind(VoxelBodyHandle handle) const;
    [[nodiscard]] RigidBodyHandle
    voxel_body_rigid_body(VoxelBodyHandle handle) const;
    [[nodiscard]] StaticBodyHandle
    voxel_body_static_body(VoxelBodyHandle handle) const;
    [[nodiscard]] DestructionSettings& destruction_settings() noexcept;
    [[nodiscard]] const DestructionSettings&
    destruction_settings() const noexcept;
    [[nodiscard]] const DestructionStats& destruction_stats() const noexcept;

    [[nodiscard]] DirectionalLightHandle create_directional_light();
    [[nodiscard]] DirectionalLight&
    directional_light(DirectionalLightHandle handle);
    [[nodiscard]] const DirectionalLight&
    directional_light(DirectionalLightHandle handle) const;
    [[nodiscard]] bool
    has_directional_light(DirectionalLightHandle handle) const noexcept;
    void destroy_directional_light(DirectionalLightHandle handle);
    [[nodiscard]] std::span<const DirectionalLightHandle>
    directional_lights() const noexcept;

    [[nodiscard]] PointLightHandle create_point_light();
    [[nodiscard]] PointLight& point_light(PointLightHandle handle);
    [[nodiscard]] const PointLight& point_light(PointLightHandle handle) const;
    [[nodiscard]] bool has_point_light(PointLightHandle handle) const noexcept;
    void destroy_point_light(PointLightHandle handle);
    [[nodiscard]] std::span<const PointLightHandle>
    point_lights() const noexcept;

    [[nodiscard]] SpotLightHandle create_spot_light();
    [[nodiscard]] SpotLight& spot_light(SpotLightHandle handle);
    [[nodiscard]] const SpotLight& spot_light(SpotLightHandle handle) const;
    [[nodiscard]] bool has_spot_light(SpotLightHandle handle) const noexcept;
    void destroy_spot_light(SpotLightHandle handle);
    [[nodiscard]] std::span<const SpotLightHandle> spot_lights() const noexcept;

    [[nodiscard]] RigidBodyHandle create_rigid_body();
    [[nodiscard]] RigidBody& rigid_body(RigidBodyHandle handle);
    [[nodiscard]] const RigidBody& rigid_body(RigidBodyHandle handle) const;
    [[nodiscard]] bool has_rigid_body(RigidBodyHandle handle) const noexcept;
    void destroy_rigid_body(RigidBodyHandle handle);
    [[nodiscard]] std::span<const RigidBodyHandle>
    rigid_bodies() const noexcept;

    [[nodiscard]] StaticBodyHandle create_static_body();
    [[nodiscard]] StaticBody& static_body(StaticBodyHandle handle);
    [[nodiscard]] const StaticBody& static_body(StaticBodyHandle handle) const;
    [[nodiscard]] bool has_static_body(StaticBodyHandle handle) const noexcept;
    void destroy_static_body(StaticBodyHandle handle);
    [[nodiscard]] std::span<const StaticBodyHandle>
    static_bodies() const noexcept;

    [[nodiscard]] PhysicsWorld& physics() noexcept;
    [[nodiscard]] const PhysicsWorld& physics() const noexcept;
    void step_physics();

    [[nodiscard]] Environment& environment() noexcept;
    [[nodiscard]] const Environment& environment() const noexcept;

    [[nodiscard]] WorldVolume& world_volume() noexcept;
    [[nodiscard]] const WorldVolume& world_volume() const noexcept;

  private:
    struct Impl;
    std::unique_ptr<Impl> impl_;
};

} // namespace voxel
