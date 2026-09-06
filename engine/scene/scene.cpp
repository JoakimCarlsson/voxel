#include "core/slot_map.hpp"

#include <stdexcept>
#include <voxel/scene.hpp>

namespace voxel {

struct Scene::Impl {
    SlotMap<Camera, CameraTag> cameras;
    SlotMap<VoxelGrid, VoxelGridTag> grids;
    SlotMap<DirectionalLight, DirectionalLightTag> directional_lights;
    SlotMap<PointLight, PointLightTag> point_lights;
    SlotMap<SpotLight, SpotLightTag> spot_lights;
    CameraHandle current_camera{};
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

DirectionalLightHandle Scene::create_directional_light() {
    return impl_->directional_lights.emplace();
}

DirectionalLight& Scene::directional_light(DirectionalLightHandle handle) {
    return impl_->directional_lights.at(handle);
}

const DirectionalLight&
Scene::directional_light(DirectionalLightHandle handle) const {
    return impl_->directional_lights.at(handle);
}

bool Scene::has_directional_light(
    DirectionalLightHandle handle) const noexcept {
    return impl_->directional_lights.contains(handle);
}

void Scene::destroy_directional_light(DirectionalLightHandle handle) {
    impl_->directional_lights.erase(handle);
}

std::span<const DirectionalLightHandle>
Scene::directional_lights() const noexcept {
    return impl_->directional_lights.handles();
}

PointLightHandle Scene::create_point_light() {
    return impl_->point_lights.emplace();
}

PointLight& Scene::point_light(PointLightHandle handle) {
    return impl_->point_lights.at(handle);
}

const PointLight& Scene::point_light(PointLightHandle handle) const {
    return impl_->point_lights.at(handle);
}

bool Scene::has_point_light(PointLightHandle handle) const noexcept {
    return impl_->point_lights.contains(handle);
}

void Scene::destroy_point_light(PointLightHandle handle) {
    impl_->point_lights.erase(handle);
}

std::span<const PointLightHandle> Scene::point_lights() const noexcept {
    return impl_->point_lights.handles();
}

SpotLightHandle Scene::create_spot_light() {
    return impl_->spot_lights.emplace();
}

SpotLight& Scene::spot_light(SpotLightHandle handle) {
    return impl_->spot_lights.at(handle);
}

const SpotLight& Scene::spot_light(SpotLightHandle handle) const {
    return impl_->spot_lights.at(handle);
}

bool Scene::has_spot_light(SpotLightHandle handle) const noexcept {
    return impl_->spot_lights.contains(handle);
}

void Scene::destroy_spot_light(SpotLightHandle handle) {
    impl_->spot_lights.erase(handle);
}

std::span<const SpotLightHandle> Scene::spot_lights() const noexcept {
    return impl_->spot_lights.handles();
}

Environment& Scene::environment() noexcept {
    return impl_->environment;
}

const Environment& Scene::environment() const noexcept {
    return impl_->environment;
}

} // namespace voxel
