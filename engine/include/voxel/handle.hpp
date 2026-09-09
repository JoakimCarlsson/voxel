#pragma once

#include <cstdint>

namespace voxel {

template <class Tag> struct Handle {
    std::uint32_t index{};
    std::uint32_t generation{};

    [[nodiscard]] constexpr bool valid() const noexcept {
        return generation != 0;
    }

    [[nodiscard]] constexpr bool
    operator==(const Handle&) const noexcept = default;
};

struct CameraTag;
struct EntityTag;
struct VoxelGridTag;
struct DirectionalLightTag;
struct PointLightTag;
struct SpotLightTag;
struct RigidBodyTag;
struct StaticBodyTag;
struct VoxelBodyTag;

using CameraHandle = Handle<CameraTag>;
using EntityHandle = Handle<EntityTag>;
using VoxelGridHandle = Handle<VoxelGridTag>;
using DirectionalLightHandle = Handle<DirectionalLightTag>;
using PointLightHandle = Handle<PointLightTag>;
using SpotLightHandle = Handle<SpotLightTag>;
using RigidBodyHandle = Handle<RigidBodyTag>;
using StaticBodyHandle = Handle<StaticBodyTag>;
using VoxelBodyHandle = Handle<VoxelBodyTag>;

} // namespace voxel
