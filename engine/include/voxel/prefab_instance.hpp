#pragma once

#include <string>
#include <vector>
#include <voxel/asset_library.hpp>
#include <voxel/handle.hpp>
#include <voxel/math.hpp>
#include <voxel/prefab.hpp>
#include <voxel/scene.hpp>

namespace voxel {

struct PrefabLocation {
    std::string name;
    Transform transform{};
};

struct PrefabInstanceConfig {
    std::string name{"Prefab"};
    Transform transform{};
    EntityHandle parent{};
    // Make the instantiated scene camera the one the renderer draws from.
    // The editor leaves this false so a Camera node cannot hijack the
    // editor viewport camera.
    bool activate_camera{false};
};

struct PrefabInstance {
    EntityHandle root{};
    std::vector<EntityHandle> entities;
    std::vector<VoxelGridHandle> grids;
    std::vector<VoxelBodyHandle> bodies;
    std::vector<CameraHandle> cameras;
    std::vector<DirectionalLightHandle> directional_lights;
    std::vector<PointLightHandle> point_lights;
    std::vector<SpotLightHandle> spot_lights;
    std::vector<PrefabLocation> locations;
};

[[nodiscard]] PrefabInstance
instantiate_prefab(Scene& scene, AssetLibrary& assets, const Prefab& prefab,
                   const PrefabInstanceConfig& config);

void destroy_prefab_instance(Scene& scene, const PrefabInstance& instance);

} // namespace voxel
