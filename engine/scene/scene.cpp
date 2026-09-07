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
    PhysicsWorld physics;
    CameraHandle current_camera{};
    Environment environment{};
    WorldVolume world_volume{};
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
    for (const RigidBodyHandle body : impl_->physics.rigid_bodies()) {
        RigidBody& rigid = impl_->physics.rigid_body(body);
        if (rigid.voxel_grid() == handle) {
            rigid.set_voxel_grid(VoxelGridHandle{});
        }
    }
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

RigidBodyHandle Scene::create_rigid_body() {
    return impl_->physics.create_rigid_body();
}

RigidBody& Scene::rigid_body(RigidBodyHandle handle) {
    return impl_->physics.rigid_body(handle);
}

const RigidBody& Scene::rigid_body(RigidBodyHandle handle) const {
    return impl_->physics.rigid_body(handle);
}

bool Scene::has_rigid_body(RigidBodyHandle handle) const noexcept {
    return impl_->physics.has_rigid_body(handle);
}

void Scene::destroy_rigid_body(RigidBodyHandle handle) {
    impl_->physics.destroy_rigid_body(handle);
}

std::span<const RigidBodyHandle> Scene::rigid_bodies() const noexcept {
    return impl_->physics.rigid_bodies();
}

StaticBodyHandle Scene::create_static_body() {
    return impl_->physics.create_static_body();
}

StaticBody& Scene::static_body(StaticBodyHandle handle) {
    return impl_->physics.static_body(handle);
}

const StaticBody& Scene::static_body(StaticBodyHandle handle) const {
    return impl_->physics.static_body(handle);
}

bool Scene::has_static_body(StaticBodyHandle handle) const noexcept {
    return impl_->physics.has_static_body(handle);
}

void Scene::destroy_static_body(StaticBodyHandle handle) {
    impl_->physics.destroy_static_body(handle);
}

std::span<const StaticBodyHandle> Scene::static_bodies() const noexcept {
    return impl_->physics.static_bodies();
}

PhysicsWorld& Scene::physics() noexcept {
    return impl_->physics;
}

const PhysicsWorld& Scene::physics() const noexcept {
    return impl_->physics;
}

void Scene::step_physics() {
    impl_->physics.step();
    for (const RigidBodyHandle handle : impl_->physics.rigid_bodies()) {
        const RigidBody& body = impl_->physics.rigid_body(handle);
        VoxelGrid* grid = impl_->grids.find(body.voxel_grid());
        if (grid != nullptr) {
            grid->set_transform(body.transform());
        }
    }
}

Environment& Scene::environment() noexcept {
    return impl_->environment;
}

const Environment& Scene::environment() const noexcept {
    return impl_->environment;
}

WorldVolume& Scene::world_volume() noexcept {
    return impl_->world_volume;
}

const WorldVolume& Scene::world_volume() const noexcept {
    return impl_->world_volume;
}

} // namespace voxel
