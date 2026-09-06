#include "core/slot_map.hpp"

#include <stdexcept>
#include <voxel/scene.hpp>

namespace voxel {

struct Scene::Impl {
    SlotMap<Camera, CameraTag> cameras;
    SlotMap<VoxelGrid, VoxelGridTag> grids;
    CameraHandle current_camera{};
    DirectionalLight sun{};
    Environment environment{};
};

Scene::Scene() : impl_{std::make_unique<Impl>()} {}

Scene::~Scene() = default;

Scene::Scene(Scene&&) noexcept = default;

Scene& Scene::operator=(Scene&&) noexcept = default;

CameraHandle Scene::create_camera() {
    return impl_->cameras.emplace();
}

Camera& Scene::camera(CameraHandle handle) {
    return impl_->cameras.at(handle);
}

const Camera& Scene::camera(CameraHandle handle) const {
    return impl_->cameras.at(handle);
}

bool Scene::has_camera(CameraHandle handle) const noexcept {
    return impl_->cameras.contains(handle);
}

void Scene::destroy_camera(CameraHandle handle) {
    impl_->cameras.erase(handle);
    if (impl_->current_camera == handle) {
        impl_->current_camera = CameraHandle{};
    }
}

void Scene::set_current_camera(CameraHandle handle) {
    if (!impl_->cameras.contains(handle)) {
        throw std::out_of_range{"Handle does not refer to a live camera"};
    }
    impl_->current_camera = handle;
}

CameraHandle Scene::current_camera() const noexcept {
    return impl_->current_camera;
}

const Camera* Scene::find_current_camera() const noexcept {
    return impl_->cameras.find(impl_->current_camera);
}

VoxelGridHandle Scene::create_voxel_grid(GridDims dims, Vec3 origin) {
    return impl_->grids.emplace(dims, origin);
}

VoxelGrid& Scene::voxel_grid(VoxelGridHandle handle) {
    return impl_->grids.at(handle);
}

const VoxelGrid& Scene::voxel_grid(VoxelGridHandle handle) const {
    return impl_->grids.at(handle);
}

bool Scene::has_voxel_grid(VoxelGridHandle handle) const noexcept {
    return impl_->grids.contains(handle);
}

void Scene::destroy_voxel_grid(VoxelGridHandle handle) {
    impl_->grids.erase(handle);
}

std::span<const VoxelGridHandle> Scene::voxel_grids() const noexcept {
    return impl_->grids.handles();
}

DirectionalLight& Scene::sun() noexcept {
    return impl_->sun;
}

const DirectionalLight& Scene::sun() const noexcept {
    return impl_->sun;
}

Environment& Scene::environment() noexcept {
    return impl_->environment;
}

const Environment& Scene::environment() const noexcept {
    return impl_->environment;
}

} // namespace voxel
