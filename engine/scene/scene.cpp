#include "core/profiling.hpp"
#include "core/slot_map.hpp"
#include "physics/physics_world_impl.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstdint>
#include <limits>
#include <queue>
#include <stdexcept>
#include <vector>
#include <voxel/scene.hpp>

namespace voxel {

namespace {

struct VoxelBodyState {
    VoxelGridHandle grid{};
    RigidBodyHandle rigid{};
    StaticBodyHandle fixed{};
    VoxelBodyKind kind{VoxelBodyKind::Static};
    std::int32_t anchor_below{-1};
    std::uint64_t collider_version{};
};

[[nodiscard]] std::size_t cell_index(GridDims dims, VoxelCoord coord) noexcept {
    return coord.x + static_cast<std::size_t>(dims.x) *
                         (coord.y + static_cast<std::size_t>(dims.y) * coord.z);
}

[[nodiscard]] VoxelCoord cell_coord(GridDims dims, std::size_t index) noexcept {
    const auto x = static_cast<std::uint32_t>(index % dims.x);
    index /= dims.x;
    const auto y = static_cast<std::uint32_t>(index % dims.y);
    return {x, y, static_cast<std::uint32_t>(index / dims.y)};
}

[[nodiscard]] PhysicsMaterial physics_material(const Material& material) {
    return {std::max(material.density, 0.001F),
            std::max(material.friction, 0.0F),
            std::max(material.restitution, 0.0F),
            std::max(material.rolling_resistance, 0.0F)};
}

template <class Body>
void build_voxel_colliders(Body& body, const VoxelGrid& grid) {
    body.clear_shapes();
    const GridDims dims = grid.dims();
    const auto cells = grid.materials();
    std::vector<bool> covered(cells.size());
    for (std::uint32_t z = 0; z < dims.z; ++z) {
        for (std::uint32_t y = 0; y < dims.y; ++y) {
            for (std::uint32_t x = 0; x < dims.x; ++x) {
                const VoxelCoord start{x, y, z};
                const std::size_t start_index = cell_index(dims, start);
                const MaterialId material = cells[start_index];
                if (!material_is_solid(material) || covered[start_index]) {
                    continue;
                }
                std::uint32_t end_x = x;
                while (end_x + 1 < dims.x) {
                    const std::size_t next =
                        cell_index(dims, {end_x + 1, y, z});
                    if (covered[next] || cells[next] != material) {
                        break;
                    }
                    ++end_x;
                }
                std::uint32_t end_y = y;
                for (; end_y + 1 < dims.y; ++end_y) {
                    bool valid = true;
                    for (std::uint32_t test_x = x; test_x <= end_x; ++test_x) {
                        const std::size_t next =
                            cell_index(dims, {test_x, end_y + 1, z});
                        valid =
                            valid && !covered[next] && cells[next] == material;
                    }
                    if (!valid) {
                        break;
                    }
                }
                std::uint32_t end_z = z;
                for (; end_z + 1 < dims.z; ++end_z) {
                    bool valid = true;
                    for (std::uint32_t test_y = y; test_y <= end_y; ++test_y) {
                        for (std::uint32_t test_x = x; test_x <= end_x;
                             ++test_x) {
                            const std::size_t next =
                                cell_index(dims, {test_x, test_y, end_z + 1});
                            valid = valid && !covered[next] &&
                                    cells[next] == material;
                        }
                    }
                    if (!valid) {
                        break;
                    }
                }
                for (std::uint32_t fill_z = z; fill_z <= end_z; ++fill_z) {
                    for (std::uint32_t fill_y = y; fill_y <= end_y; ++fill_y) {
                        for (std::uint32_t fill_x = x; fill_x <= end_x;
                             ++fill_x) {
                            covered[cell_index(
                                dims, {fill_x, fill_y, fill_z})] = true;
                        }
                    }
                }
                const float size = VoxelGrid::voxel_size_meters;
                const Vec3 half{static_cast<float>(end_x - x + 1) * size * 0.5F,
                                static_cast<float>(end_y - y + 1) * size * 0.5F,
                                static_cast<float>(end_z - z + 1) * size *
                                    0.5F};
                const Vec3 center{
                    (static_cast<float>(x + end_x + 1)) * size * 0.5F,
                    (static_cast<float>(y + end_y + 1)) * size * 0.5F,
                    (static_cast<float>(z + end_z + 1)) * size * 0.5F};
                body.add_box(
                    BoxShape{half, Transform{{}, center},
                             physics_material(grid.material(material))});
            }
        }
    }
}

} // namespace

struct Scene::Impl {
    SlotMap<Camera, CameraTag> cameras;
    SlotMap<VoxelGrid, VoxelGridTag> grids;
    SlotMap<DirectionalLight, DirectionalLightTag> directional_lights;
    SlotMap<PointLight, PointLightTag> point_lights;
    SlotMap<SpotLight, SpotLightTag> spot_lights;
    SlotMap<VoxelBodyState, VoxelBodyTag> voxel_bodies;
    PhysicsWorld physics;
    DestructionSettings destruction_settings{};
    DestructionStats destruction_stats{};
    std::vector<VoxelBodyHandle> rigid_owners;
    std::vector<VoxelBodyHandle> static_owners;
    std::vector<std::size_t> damage_indices;
    CameraHandle current_camera{};
    Environment environment{};
    WorldVolume world_volume{};

    void synchronize_voxel_colliders();
    void process_destruction();
};

namespace {

struct Component {
    std::vector<std::size_t> cells;
    VoxelCoord min{};
    VoxelCoord max{};
    bool anchored{};
};

[[nodiscard]] std::vector<VoxelBodyHandle>
ordered_voxel_bodies(const auto& impl) {
    std::vector<VoxelBodyHandle> result(impl.voxel_bodies.handles().begin(),
                                        impl.voxel_bodies.handles().end());
    std::ranges::sort(result, {}, &VoxelBodyHandle::index);
    return result;
}

[[nodiscard]] std::vector<Component>
connected_components(const VoxelGrid& grid, const std::vector<bool>& selected,
                     std::int32_t anchor_below) {
    const GridDims dims = grid.dims();
    std::vector<bool> visited(selected.size());
    std::vector<Component> result;
    constexpr std::array<std::array<std::int32_t, 3>, 6> offsets{{
        {{-1, 0, 0}},
        {{1, 0, 0}},
        {{0, -1, 0}},
        {{0, 1, 0}},
        {{0, 0, -1}},
        {{0, 0, 1}},
    }};
    for (std::size_t start = 0; start < selected.size(); ++start) {
        if (!selected[start] || visited[start]) {
            continue;
        }
        Component component{};
        component.min = cell_coord(dims, start);
        component.max = component.min;
        std::queue<std::size_t> pending;
        pending.push(start);
        visited[start] = true;
        while (!pending.empty()) {
            const std::size_t current = pending.front();
            pending.pop();
            component.cells.push_back(current);
            const VoxelCoord coord = cell_coord(dims, current);
            component.min = {std::min(component.min.x, coord.x),
                             std::min(component.min.y, coord.y),
                             std::min(component.min.z, coord.z)};
            component.max = {std::max(component.max.x, coord.x),
                             std::max(component.max.y, coord.y),
                             std::max(component.max.z, coord.z)};
            component.anchored =
                component.anchored ||
                static_cast<std::int32_t>(coord.y) <= anchor_below;
            for (const auto& offset : offsets) {
                const std::int32_t x =
                    static_cast<std::int32_t>(coord.x) + offset[0];
                const std::int32_t y =
                    static_cast<std::int32_t>(coord.y) + offset[1];
                const std::int32_t z =
                    static_cast<std::int32_t>(coord.z) + offset[2];
                if (x < 0 || y < 0 || z < 0 ||
                    x >= static_cast<std::int32_t>(dims.x) ||
                    y >= static_cast<std::int32_t>(dims.y) ||
                    z >= static_cast<std::int32_t>(dims.z)) {
                    continue;
                }
                const std::size_t next =
                    cell_index(dims, {static_cast<std::uint32_t>(x),
                                      static_cast<std::uint32_t>(y),
                                      static_cast<std::uint32_t>(z)});
                if (selected[next] && !visited[next]) {
                    visited[next] = true;
                    pending.push(next);
                }
            }
        }
        result.push_back(std::move(component));
    }
    return result;
}

[[nodiscard]] Transform state_transform(const auto& impl,
                                        const VoxelBodyState& state) {
    if (state.kind == VoxelBodyKind::Dynamic) {
        return impl.physics.rigid_body(state.rigid).transform();
    }
    return impl.physics.static_body(state.fixed).transform();
}

struct MotionState {
    Vec3 linear{};
    Vec3 angular{};
};

void set_state_kind(auto& impl, VoxelBodyState& state, VoxelBodyKind kind,
                    Transform transform, const MotionState& motion) {
    if (state.kind == kind) {
        return;
    }
    if (state.rigid.valid()) {
        impl.physics.destroy_rigid_body(state.rigid);
        state.rigid = {};
    }
    if (state.fixed.valid()) {
        impl.physics.destroy_static_body(state.fixed);
        state.fixed = {};
    }
    state.kind = kind;
    if (kind == VoxelBodyKind::Dynamic) {
        state.rigid = impl.physics.create_rigid_body();
        RigidBody& body = impl.physics.rigid_body(state.rigid);
        body.set_transform(transform);
        body.set_linear_velocity(motion.linear);
        body.set_angular_velocity(motion.angular);
        body.set_voxel_grid(state.grid);
    } else {
        state.fixed = impl.physics.create_static_body();
        impl.physics.static_body(state.fixed).set_transform(transform);
    }
    state.collider_version = 0;
}

[[nodiscard]] VoxelBodyHandle
create_piece(auto& impl, GridDims source_dims,
             const std::array<Material, VoxelGrid::palette_size>& palette,
             std::span<const MaterialId> source_cells,
             const Component& component, VoxelBodyKind kind,
             std::int32_t anchor_below, Transform source_transform,
             const MotionState& motion) {
    const GridDims dims{component.max.x - component.min.x + 1,
                        component.max.y - component.min.y + 1,
                        component.max.z - component.min.z + 1};
    const float size = VoxelGrid::voxel_size_meters;
    Transform transform = source_transform;
    transform.origin = transform_point(
        source_transform, Vec3{static_cast<float>(component.min.x) * size,
                               static_cast<float>(component.min.y) * size,
                               static_cast<float>(component.min.z) * size});
    const VoxelGridHandle grid = impl.grids.emplace(dims);
    VoxelGrid& target = impl.grids.at(grid);
    target.set_transform(transform);
    target.set_palette(palette);
    std::vector<MaterialId> cells(
        static_cast<std::size_t>(dims.x) * dims.y * dims.z, MaterialId{0});
    for (const std::size_t index : component.cells) {
        const VoxelCoord coord = cell_coord(source_dims, index);
        cells[cell_index(dims, VoxelCoord{coord.x - component.min.x,
                                          coord.y - component.min.y,
                                          coord.z - component.min.z})] =
            source_cells[index];
    }
    target.set_cells(cells);
    VoxelBodyState state{};
    state.grid = grid;
    state.kind = kind;
    state.anchor_below =
        anchor_below - static_cast<std::int32_t>(component.min.y);
    if (kind == VoxelBodyKind::Dynamic) {
        state.rigid = impl.physics.create_rigid_body();
        RigidBody& body = impl.physics.rigid_body(state.rigid);
        body.set_transform(transform);
        body.set_linear_velocity(motion.linear);
        body.set_angular_velocity(motion.angular);
        body.set_voxel_grid(grid);
    } else {
        state.fixed = impl.physics.create_static_body();
        impl.physics.static_body(state.fixed).set_transform(transform);
    }
    return impl.voxel_bodies.emplace(state);
}

} // namespace

void Scene::Impl::synchronize_voxel_colliders() {
    VOXEL_PROFILE_ZONE("voxel colliders");
    for (const VoxelBodyHandle handle : ordered_voxel_bodies(*this)) {
        VoxelBodyState& state = voxel_bodies.at(handle);
        const VoxelGrid& grid = grids.at(state.grid);
        if (state.collider_version == grid.version()) {
            continue;
        }
        if (state.kind == VoxelBodyKind::Dynamic) {
            build_voxel_colliders(physics.rigid_body(state.rigid), grid);
        } else {
            build_voxel_colliders(physics.static_body(state.fixed), grid);
        }
        state.collider_version = grid.version();
    }
}

void Scene::Impl::process_destruction() {
    VOXEL_PROFILE_ZONE("voxel destruction");
    destruction_stats = {};
    if (!destruction_settings.enabled) {
        return;
    }
    const auto& impacts = PhysicsWorldInternal::of(physics).impacts;
    if (std::ranges::none_of(impacts, [this](const ImpactSample& impact) {
            return impact.closing_speed >=
                   destruction_settings.minimum_impact_speed;
        })) {
        return;
    }
    struct DamageBuffer {
        VoxelBodyHandle body{};
        std::vector<float> stress;
        Vec3 impulse{};
    };
    struct DamagePoint {
        Vec3 world{};
        Vec3 direction{};
    };
    std::vector<DamageBuffer> damage;
    rigid_owners.clear();
    static_owners.clear();
    damage_indices.clear();
    constexpr std::size_t no_damage = std::numeric_limits<std::size_t>::max();
    for (const VoxelBodyHandle handle : voxel_bodies.handles()) {
        const VoxelBodyState& state = voxel_bodies.at(handle);
        if (state.rigid.valid()) {
            if (rigid_owners.size() <= state.rigid.index) {
                rigid_owners.resize(state.rigid.index + 1);
            }
            rigid_owners[state.rigid.index] = handle;
        }
        if (state.fixed.valid()) {
            if (static_owners.size() <= state.fixed.index) {
                static_owners.resize(state.fixed.index + 1);
            }
            static_owners[state.fixed.index] = handle;
        }
        if (damage_indices.size() <= handle.index) {
            damage_indices.resize(handle.index + 1, no_damage);
        }
    }
    const auto body_handle_of = [&](ShapeRef shape) {
        const auto& owners = shape.is_static() ? static_owners : rigid_owners;
        const auto index =
            shape.is_static() ? shape.fixed.index : shape.rigid.index;
        if (index < owners.size() && owners[index].valid()) {
            const auto handle = owners[index];
            const auto& state = voxel_bodies.at(handle);
            if (shape.is_static() ? state.fixed == shape.fixed
                                  : state.rigid == shape.rigid) {
                return handle;
            }
        }
        return VoxelBodyHandle{};
    };
    const auto accumulate = [&](VoxelBodyHandle handle,
                                const DamagePoint& point, float impulse) {
        if (!handle.valid()) {
            return;
        }
        const VoxelBodyState& state = voxel_bodies.at(handle);
        const VoxelGrid& grid = grids.at(state.grid);
        const GridDims dims = grid.dims();
        std::size_t& damage_index = damage_indices[handle.index];
        if (damage_index == no_damage) {
            damage_index = damage.size();
            damage.push_back(DamageBuffer{
                handle, std::vector<float>(grid.materials().size()), {}});
        }
        DamageBuffer* found = &damage[damage_index];
        found->impulse = found->impulse + point.direction * impulse;
        const Transform transform = state_transform(*this, state);
        const Vec3 local =
            transposed(transform.basis) * (point.world - transform.origin);
        const float size = VoxelGrid::voxel_size_meters;
        const float radius = destruction_settings.maximum_damage_radius;
        const std::int32_t min_x = std::max(
            0,
            static_cast<std::int32_t>(std::floor((local.x - radius) / size)));
        const std::int32_t min_y = std::max(
            0,
            static_cast<std::int32_t>(std::floor((local.y - radius) / size)));
        const std::int32_t min_z = std::max(
            0,
            static_cast<std::int32_t>(std::floor((local.z - radius) / size)));
        const std::int32_t max_x = std::min(
            static_cast<std::int32_t>(dims.x) - 1,
            static_cast<std::int32_t>(std::floor((local.x + radius) / size)));
        const std::int32_t max_y = std::min(
            static_cast<std::int32_t>(dims.y) - 1,
            static_cast<std::int32_t>(std::floor((local.y + radius) / size)));
        const std::int32_t max_z = std::min(
            static_cast<std::int32_t>(dims.z) - 1,
            static_cast<std::int32_t>(std::floor((local.z + radius) / size)));
        const float force = impulse / physics.settings().fixed_step_seconds;
        const float base_stress = force / (size * size);
        const float falloff =
            std::max(destruction_settings.stress_falloff_radius, size * 0.5F);
        for (std::int32_t z = min_z; z <= max_z; ++z) {
            for (std::int32_t y = min_y; y <= max_y; ++y) {
                for (std::int32_t x = min_x; x <= max_x; ++x) {
                    const VoxelCoord coord{static_cast<std::uint32_t>(x),
                                           static_cast<std::uint32_t>(y),
                                           static_cast<std::uint32_t>(z)};
                    const std::size_t index = cell_index(dims, coord);
                    if (grid.materials()[index] == 0) {
                        continue;
                    }
                    const Vec3 center{(static_cast<float>(x) + 0.5F) * size,
                                      (static_cast<float>(y) + 0.5F) * size,
                                      (static_cast<float>(z) + 0.5F) * size};
                    const float distance = length(center - local);
                    if (distance <= radius) {
                        const float ratio = distance / falloff;
                        found->stress[index] +=
                            base_stress / (1.0F + ratio * ratio);
                    }
                }
            }
        }
    };

    for (const ImpactSample& impact : impacts) {
        if (impact.closing_speed < destruction_settings.minimum_impact_speed) {
            continue;
        }
        ++destruction_stats.impacts;
        const float offset = VoxelGrid::voxel_size_meters * 0.25F;
        accumulate(body_handle_of(impact.shape_a),
                   {impact.point - impact.normal * offset, -impact.normal},
                   impact.impulse);
        accumulate(body_handle_of(impact.shape_b),
                   {impact.point + impact.normal * offset, impact.normal},
                   impact.impulse);
    }

    std::ranges::sort(damage, {},
                      [](const DamageBuffer& item) { return item.body.index; });
    for (DamageBuffer& buffer : damage) {
        if (!voxel_bodies.contains(buffer.body)) {
            continue;
        }
        VoxelBodyState& state = voxel_bodies.at(buffer.body);
        VoxelGrid& source = grids.at(state.grid);
        const GridDims dims = source.dims();
        std::vector<MaterialId> cells(source.materials().begin(),
                                      source.materials().end());
        std::array<Material, VoxelGrid::palette_size> palette{};
        std::ranges::copy(source.palette(), palette.begin());
        std::vector<bool> failed(cells.size());
        std::vector<bool> remaining(cells.size());
        for (std::size_t i = 0; i < cells.size(); ++i) {
            if (cells[i] == 0) {
                continue;
            }
            const float strength = palette[cells[i]].strength;
            failed[i] = std::isfinite(strength) && buffer.stress[i] >= strength;
            remaining[i] = !failed[i];
            destruction_stats.failed_voxels += failed[i] ? 1U : 0U;
        }
        if (std::ranges::none_of(failed, [](bool value) { return value; })) {
            continue;
        }
        const Transform transform = state_transform(*this, state);
        const VoxelBodyKind source_kind = state.kind;
        const std::int32_t anchor_below = state.anchor_below;
        MotionState motion{};
        if (state.kind == VoxelBodyKind::Dynamic) {
            const RigidBody& body = physics.rigid_body(state.rigid);
            motion.linear = body.linear_velocity();
            motion.angular = body.angular_velocity();
        }
        std::vector<Component> solid_components =
            connected_components(source, remaining, anchor_below);
        std::vector<Component> failed_components;
        for (std::size_t i = 0; i < failed.size(); ++i) {
            if (!failed[i]) {
                continue;
            }
            const VoxelCoord coord = cell_coord(dims, i);
            failed_components.push_back(Component{{i}, coord, coord, false});
        }
        std::size_t retained = std::numeric_limits<std::size_t>::max();
        for (std::size_t i = 0; i < solid_components.size(); ++i) {
            const bool eligible = source_kind == VoxelBodyKind::Dynamic ||
                                  solid_components[i].anchored;
            if (eligible &&
                (retained == std::numeric_limits<std::size_t>::max() ||
                 solid_components[i].cells.size() >
                     solid_components[retained].cells.size())) {
                retained = i;
            }
        }
        if (retained == std::numeric_limits<std::size_t>::max() &&
            !solid_components.empty()) {
            retained = static_cast<std::size_t>(std::distance(
                solid_components.begin(),
                std::ranges::max_element(solid_components, {},
                                         [](const Component& component) {
                                             return component.cells.size();
                                         })));
        }
        if (retained != std::numeric_limits<std::size_t>::max()) {
            std::vector<bool> keep(cells.size());
            for (const std::size_t index : solid_components[retained].cells) {
                keep[index] = true;
            }
            for (std::size_t i = 0; i < cells.size(); ++i) {
                if (!keep[i] && source.materials()[i] != 0) {
                    source.set(cell_coord(dims, i), 0);
                }
            }
            const VoxelBodyKind retained_kind =
                source_kind == VoxelBodyKind::Static &&
                        solid_components[retained].anchored
                    ? VoxelBodyKind::Static
                    : VoxelBodyKind::Dynamic;
            set_state_kind(*this, state, retained_kind, transform, motion);
            state.collider_version = 0;
        } else {
            const VoxelBodyState removed = state;
            if (removed.rigid.valid()) {
                physics.destroy_rigid_body(removed.rigid);
            }
            if (removed.fixed.valid()) {
                physics.destroy_static_body(removed.fixed);
            }
            grids.erase(removed.grid);
            voxel_bodies.erase(buffer.body);
        }
        for (std::size_t i = 0; i < solid_components.size(); ++i) {
            if (i == retained) {
                continue;
            }
            const VoxelBodyKind kind = source_kind == VoxelBodyKind::Static &&
                                               solid_components[i].anchored
                                           ? VoxelBodyKind::Static
                                           : VoxelBodyKind::Dynamic;
            static_cast<void>(create_piece(*this, dims, palette, cells,
                                           solid_components[i], kind,
                                           anchor_below, transform, motion));
            ++destruction_stats.bodies_created;
        }
        float failed_mass{};
        for (const Component& component : failed_components) {
            for (const std::size_t index : component.cells) {
                failed_mass += std::max(palette[cells[index]].density, 0.001F) *
                               std::pow(VoxelGrid::voxel_size_meters, 3.0F);
            }
        }
        const Vec3 released_velocity =
            source_kind == VoxelBodyKind::Static
                ? buffer.impulse / std::max(failed_mass, 0.001F)
                : motion.linear;
        const MotionState released{released_velocity, motion.angular};
        for (const Component& component : failed_components) {
            static_cast<void>(create_piece(*this, dims, palette, cells,
                                           component, VoxelBodyKind::Dynamic,
                                           -1, transform, released));
            ++destruction_stats.bodies_created;
        }
    }
}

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
    for (const VoxelBodyHandle body : impl_->voxel_bodies.handles()) {
        if (impl_->voxel_bodies.at(body).grid == handle) {
            destroy_voxel_body(body);
            return;
        }
    }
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

VoxelBodyHandle Scene::create_voxel_body(const VoxelBodyConfig& config) {
    const VoxelGridHandle grid = impl_->grids.emplace(config.dims);
    VoxelGrid& voxel_grid = impl_->grids.at(grid);
    voxel_grid.set_transform(config.transform);
    VoxelBodyState state{};
    state.grid = grid;
    state.kind = config.kind;
    state.anchor_below = config.anchor_below;
    if (config.kind == VoxelBodyKind::Dynamic) {
        state.rigid = impl_->physics.create_rigid_body();
        RigidBody& rigid = impl_->physics.rigid_body(state.rigid);
        rigid.set_transform(config.transform);
        rigid.set_voxel_grid(grid);
    } else {
        state.fixed = impl_->physics.create_static_body();
        impl_->physics.static_body(state.fixed).set_transform(config.transform);
    }
    return impl_->voxel_bodies.emplace(state);
}

bool Scene::has_voxel_body(VoxelBodyHandle handle) const noexcept {
    return impl_->voxel_bodies.contains(handle);
}

void Scene::destroy_voxel_body(VoxelBodyHandle handle) {
    const VoxelBodyState state = impl_->voxel_bodies.at(handle);
    if (state.rigid.valid() && impl_->physics.has_rigid_body(state.rigid)) {
        impl_->physics.destroy_rigid_body(state.rigid);
    }
    if (state.fixed.valid() && impl_->physics.has_static_body(state.fixed)) {
        impl_->physics.destroy_static_body(state.fixed);
    }
    if (impl_->grids.contains(state.grid)) {
        impl_->grids.erase(state.grid);
    }
    impl_->voxel_bodies.erase(handle);
}

std::span<const VoxelBodyHandle> Scene::voxel_bodies() const noexcept {
    return impl_->voxel_bodies.handles();
}

VoxelGridHandle Scene::voxel_body_grid(VoxelBodyHandle handle) const {
    return impl_->voxel_bodies.at(handle).grid;
}

VoxelBodyKind Scene::voxel_body_kind(VoxelBodyHandle handle) const {
    return impl_->voxel_bodies.at(handle).kind;
}

RigidBodyHandle Scene::voxel_body_rigid_body(VoxelBodyHandle handle) const {
    return impl_->voxel_bodies.at(handle).rigid;
}

StaticBodyHandle Scene::voxel_body_static_body(VoxelBodyHandle handle) const {
    return impl_->voxel_bodies.at(handle).fixed;
}

DestructionSettings& Scene::destruction_settings() noexcept {
    return impl_->destruction_settings;
}

const DestructionSettings& Scene::destruction_settings() const noexcept {
    return impl_->destruction_settings;
}

const DestructionStats& Scene::destruction_stats() const noexcept {
    return impl_->destruction_stats;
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
    for (const VoxelBodyHandle body : impl_->voxel_bodies.handles()) {
        if (impl_->voxel_bodies.at(body).rigid == handle) {
            destroy_voxel_body(body);
            return;
        }
    }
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
    for (const VoxelBodyHandle body : impl_->voxel_bodies.handles()) {
        if (impl_->voxel_bodies.at(body).fixed == handle) {
            destroy_voxel_body(body);
            return;
        }
    }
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
    impl_->synchronize_voxel_colliders();
    impl_->physics.step();
    impl_->process_destruction();
    impl_->synchronize_voxel_colliders();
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
