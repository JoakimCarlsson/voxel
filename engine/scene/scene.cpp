#include "core/profiling.hpp"
#include "core/slot_map.hpp"
#include "physics/physics_world_impl.hpp"
#include "scene/entity_components.hpp"
#include "scene/entity_transforms.hpp"
#include "scene/particle_collider.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstdint>
#include <limits>
#include <queue>
#include <stdexcept>
#include <string>
#include <string_view>
#include <vector>
#include <voxel/scene.hpp>

namespace voxel {

namespace {

/** Grid, physics body and destruction bookkeeping of one voxel body. */
struct VoxelBodyState {
    VoxelGridHandle grid{};
    RigidBodyHandle rigid{};
    StaticBodyHandle fixed{};
    VoxelBodyKind kind{VoxelBodyKind::Static};
    std::int32_t anchor_below{-1};
    std::uint64_t collider_version{};
    std::uint64_t created_step{};
};

/** Physics steps after creation during which a body is treated as settling. */
inline constexpr std::uint64_t destruction_settle_steps = 8;
/** Squared speed below which a body no longer moves particles. */
inline constexpr float particle_mover_rest_speed_squared = 0.05F * 0.05F;

/**
 * @brief Returns whether a voxel body kind is simulated as a rigid body.
 * @param kind Body kind.
 */
[[nodiscard]] constexpr bool is_dynamic(VoxelBodyKind kind) noexcept {
    return kind == VoxelBodyKind::Dynamic;
}

/**
 * @brief Converts cell coordinates to a linear index in x-major, then y, then z
 * order.
 * @param dims Grid dimensions.
 * @param coord Cell coordinates inside the grid.
 */
[[nodiscard]] std::size_t cell_index(GridDims dims, VoxelCoord coord) noexcept {
    return coord.x + static_cast<std::size_t>(dims.x) *
                         (coord.y + static_cast<std::size_t>(dims.y) * coord.z);
}

/**
 * @brief Converts a linear cell index back to coordinates; the inverse of
 * cell_index.
 * @param dims Grid dimensions.
 * @param index Linear cell index.
 */
[[nodiscard]] VoxelCoord cell_coord(GridDims dims, std::size_t index) noexcept {
    const auto x = static_cast<std::uint32_t>(index % dims.x);
    index /= dims.x;
    const auto y = static_cast<std::uint32_t>(index % dims.y);
    return {x, y, static_cast<std::uint32_t>(index / dims.y)};
}

/**
 * @brief Converts a voxel material to a physics material with density,
 * friction, restitution and rolling resistance clamped to valid ranges.
 * @param material Voxel material.
 */
[[nodiscard]] PhysicsMaterial physics_material(const Material& material) {
    return {std::max(material.density, 0.001F),
            std::max(material.friction, 0.0F),
            std::max(material.restitution, 0.0F),
            std::max(material.rolling_resistance, 0.0F)};
}

template <class Body>
/**
 * @brief Replaces a body's shapes with boxes that greedily cover the grid's
 * solid cells of equal material.
 * @param body Rigid or static body that receives the boxes.
 * @param grid Grid to cover.
 */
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

/** State of a scene: entities, components, the physics, audio, animation and
 * particle worlds, transform caches and the change log. */
struct Scene::Impl {
    SlotMap<Entity, EntityTag> entities;
    ui::Ui interface;
    std::vector<EntityHandle> ui_entities;
    SlotMap<Camera, CameraTag> cameras;
    SlotMap<VoxelGrid, VoxelGridTag> grids;
    SlotMap<DirectionalLight, DirectionalLightTag> directional_lights;
    SlotMap<PointLight, PointLightTag> point_lights;
    SlotMap<SpotLight, SpotLightTag> spot_lights;
    SlotMap<VoxelBodyState, VoxelBodyTag> voxel_bodies;
    PhysicsWorld physics;
    AudioWorld audio;
    AnimationWorld animations;
    ParticleWorld particles;
    GridParticleCollider particle_collider;
    std::vector<ParticleMover> particle_movers;
    /** Pose that animation wrote for an entity during the current update. */
    struct PosedEntity {
        EntityHandle entity{};
        Vec3 position{};
        Quat rotation{};
        Vec3 scale{1.0F, 1.0F, 1.0F};
    };

    std::vector<AnimationEvent> animation_events;
    std::vector<AnimationStatusEvent> animation_status_events;
    std::vector<PosedEntity> posed;
    std::uint64_t physics_step{};
    DestructionSettings destruction_settings{};
    DestructionStats destruction_stats{};
    std::vector<VoxelBodySplit> voxel_body_splits;
    std::vector<VoxelBreak> voxel_breaks;
    std::vector<VoxelBodyHandle> rigid_owners;
    std::vector<VoxelBodyHandle> static_owners;
    std::vector<std::size_t> damage_indices;
    EntityComponentTable entity_components;
    TransformCache transforms;
    RigidPoseTable poses;
    std::vector<EntityHandle> dirty_roots;
    std::vector<EntityHandle> resolve_scratch;
    std::vector<RigidBodyHandle> ordered_rigid;
    TransformStats transform_stats{};
    std::size_t dirty_roots_seen{};
    std::uint64_t invalidated_transforms{};
    std::uint64_t resolved_transforms{};
    std::uint64_t synchronized_transforms{};
    bool interpolation_enabled{true};
    bool interpolation_applied{};
    ComponentOwners<CameraTag> camera_owners;
    ComponentOwners<VoxelGridTag> grid_owners;
    ComponentOwners<VoxelBodyTag> voxel_body_owners;
    ComponentOwners<DirectionalLightTag> directional_light_owners;
    ComponentOwners<PointLightTag> point_light_owners;
    ComponentOwners<SpotLightTag> spot_light_owners;
    ComponentOwners<RigidBodyTag> rigid_body_owners;
    ComponentOwners<StaticBodyTag> static_body_owners;
    ComponentOwners<AudioSourceTag> audio_source_owners;
    ComponentOwners<AnimationPlayerTag> animation_player_owners;
    ComponentOwners<ParticleEmitterTag> particle_emitter_owners;
    ComponentOwners<AudioListenerTag> audio_listener_owners;
    ComponentOwners<AudioZoneTag> audio_zone_owners;
    std::vector<EntityHandle> destroy_queue;
    std::vector<std::string> group_names;
    std::vector<std::vector<EntityHandle>> group_members;
    std::vector<SceneChange> changes;
    std::uint64_t change_sequence{};
    std::uint64_t generated_name{};
    CameraHandle current_camera{};
    Environment environment{};
    Weather weather{};
    WorldVolume world_volume{};

    /** @brief Rebuilds the colliders of every voxel body whose grid changed
     * since they were last built. */
    void synchronize_voxel_colliders();
    /**
     * @brief Advances the destruction step: turns this step's impacts into
     * damage, breaks voxels, and splits bodies into pieces. Records the voxel
     * body splits and breaks and fills the destruction statistics.
     */
    void process_destruction();
    /** @brief Re-establishes the owner entity and component handles of every
     * voxel body and its physics body. */
    void synchronize_voxel_owners();
    /**
     * @brief Copies simulated rigid body poses into their owning entities and
     * records them for interpolation. Bodies without an entity write to their
     * grid directly.
     */
    void apply_body_transforms();
    /**
     * @brief Returns the global transform of an entity, resolving stale
     * ancestors on the way.
     * @param entity Entity to resolve.
     * @return The global transform, or the identity if the entity is not live.
     */
    [[nodiscard]] Transform resolve_global(EntityHandle entity) noexcept;
    /**
     * @brief Marks an entity and all its descendants stale and pending
     * synchronization.
     * @param entity Root of the subtree.
     */
    void mark_subtree(EntityHandle entity) noexcept;
    /**
     * @brief Marks an entity's subtree stale and queues the entity as a dirty
     * root unless it is already pending.
     * @param entity Entity whose transform changed.
     */
    void invalidate_transform(EntityHandle entity);
    /**
     * @brief Writes a global transform to every transform-consuming component
     * of an entity.
     * @param entity Entity that owns the components.
     * @param global Global transform to write.
     * @param physics_bodies Whether rigid and static bodies are written as well
     * as render and audio consumers.
     */
    void synchronize_consumers(EntityHandle entity, const Transform& global,
                               bool physics_bodies) noexcept;
    /**
     * @brief Resolves and writes the transforms of an entity and its
     * descendants, clearing their pending flags.
     * @param entity Root of the subtree.
     * @param physics_bodies Whether physics bodies receive the transforms.
     */
    void synchronize_subtree(EntityHandle entity, bool physics_bodies) noexcept;
    /** @brief Synchronizes every subtree queued as a dirty root, in entity
     * index order. */
    void resolve_transforms() noexcept;
    /** @brief Publishes the transform counters gathered since the last call and
     * resets them. */
    void publish_transform_stats() noexcept;
    /**
     * @brief Writes a global transform and its descendants' derived transforms
     * to render consumers only.
     * @param entity Root of the subtree.
     * @param global Global transform of the root.
     */
    void write_render_subtree(EntityHandle entity,
                              const Transform& global) noexcept;
    /** @brief Rewrites render consumers of rigid body owners with their
     * resolved, non-interpolated transforms. */
    void restore_render_transforms();
    /**
     * @brief Writes render transforms of simulated rigid bodies interpolated
     * between their last two poses. When interpolation is disabled it only
     * restores the resolved transforms once.
     * @param alpha Fraction between the previous and current pose, clamped to
     * [0, 1].
     */
    void apply_interpolation(float alpha);
    /** @brief Returns the rigid bodies sorted by handle index for deterministic
     * iteration. */
    [[nodiscard]] std::span<const RigidBodyHandle> ordered_rigid_bodies();
    /**
     * @brief Applies an entity's activity in the hierarchy to its bodies and
     * particle emitter.
     * @param entity Entity whose components are updated.
     * @param active_in_hierarchy Whether the entity and all its ancestors are
     * active.
     */
    void apply_active(EntityHandle entity, bool active_in_hierarchy);
    /**
     * @brief Recomputes activity in the hierarchy for an entity and its
     * descendants, recording changes.
     * @param entity Entity to refresh.
     * @param parent_active Whether the parent is active in the hierarchy.
     */
    void refresh_active(EntityHandle entity, bool parent_active);

    /** @brief Returns the entities that have no parent. */
    [[nodiscard]] std::vector<EntityHandle> root_entities() const {
        std::vector<EntityHandle> roots;
        for (const EntityHandle handle : entities.handles()) {
            if (!entities.at(handle).parent_.valid()) {
                roots.push_back(handle);
            }
        }
        return roots;
    }
    /**
     * @brief Removes an entity from every group, dropping groups left empty.
     * @param entity Entity to remove.
     */
    void leave_all_groups(EntityHandle entity);
    /**
     * @brief Adds an entity to a named group, creating the group if needed.
     * @param entity Entity to add.
     * @param group Group name.
     * @throws std::invalid_argument If the name is empty.
     */
    void join_group(EntityHandle entity, std::string_view group);
    /**
     * @brief Copies the groups and activity of one entity to another.
     * @param source Entity to copy from.
     * @param target Entity that receives the state.
     */
    void inherit_entity_state(EntityHandle source, EntityHandle target);
    /**
     * @brief Reapplies an entity's current activity to its components.
     * @param entity Entity to refresh.
     */
    void refresh_component_active(EntityHandle entity);

    [[nodiscard]] std::size_t
    /**
     * @brief Finds the index of a group by name.
     * @param group Group name.
     * @return The index in the sorted group list, or its size if absent.
     */
    find_group(std::string_view group) const noexcept {
        const auto position = std::ranges::lower_bound(group_names, group);
        if (position == group_names.end() || *position != group) {
            return group_names.size();
        }
        return static_cast<std::size_t>(
            std::distance(group_names.begin(), position));
    }

    /**
     * @brief Appends a numbered entry to the change log.
     * @param kind What changed.
     * @param entity Entity concerned.
     * @param related Second entity concerned, if any.
     * @param component Component concerned, if any.
     */
    void record(SceneChangeKind kind, EntityHandle entity, EntityHandle related,
                SceneComponentRef component) {
        changes.push_back(
            SceneChange{++change_sequence, kind, entity, related, component});
    }

    /**
     * @brief Logs the creation of an entity.
     * @param entity Entity created.
     */
    void record_created(EntityHandle entity) {
        record(SceneChangeKind::EntityCreated, entity, {}, {});
    }

    /**
     * @brief Logs the destruction of an entity.
     * @param entity Entity destroyed.
     */
    void record_destroyed(EntityHandle entity) {
        record(SceneChangeKind::EntityDestroyed, entity, {}, {});
    }

    template <class Tag>
    /**
     * @brief Logs the attachment of a component to an entity.
     * @param entity Owner of the component.
     * @param kind Component kind.
     * @param handle Component handle.
     */
    void record_attached(EntityHandle entity, SceneComponentKind kind,
                         Handle<Tag> handle) {
        record(SceneChangeKind::ComponentAttached, entity, {},
               component_ref(kind, handle));
    }

    template <class Tag>
    /**
     * @brief Logs the removal of a component from an entity.
     * @param entity Owner of the component.
     * @param kind Component kind.
     * @param handle Component handle.
     */
    void record_removed(EntityHandle entity, SceneComponentKind kind,
                        Handle<Tag> handle) {
        record(SceneChangeKind::ComponentRemoved, entity, {},
               component_ref(kind, handle));
    }

    /**
     * @brief Stores a voxel body split and logs it.
     * @param split Split that happened.
     */
    void push_split(const VoxelBodySplit& split) {
        voxel_body_splits.push_back(split);
        record(SceneChangeKind::VoxelBodySplit, split.source, split.piece,
               component_ref(SceneComponentKind::VoxelBody, split.body));
    }

    /**
     * @brief Logs the removal of a voxel body and the grid and physics body
     * that belong to it.
     * @param owner Entity that owned the body.
     * @param state State of the body.
     * @param handle Handle of the voxel body.
     */
    void remove_voxel_body_components(EntityHandle owner,
                                      const VoxelBodyState& state,
                                      VoxelBodyHandle handle) {
        record_removed(owner, SceneComponentKind::VoxelBody, handle);
        if (state.rigid.valid()) {
            record_removed(owner, SceneComponentKind::RigidBody, state.rigid);
        }
        if (state.fixed.valid()) {
            record_removed(owner, SceneComponentKind::StaticBody, state.fixed);
        }
        record_removed(owner, SceneComponentKind::VoxelGrid, state.grid);
    }

    /**
     * @brief Returns an owner if it is still a live entity.
     * @param owner Entity to check.
     * @return The owner, or an invalid handle.
     */
    [[nodiscard]] EntityHandle live_owner(EntityHandle owner) const noexcept {
        return entities.contains(owner) ? owner : EntityHandle{};
    }
};

namespace {

/**
 * @brief Throws when a component slot is already occupied.
 * @param occupied Whether the slot is occupied.
 * @param message Message of the exception.
 * @throws std::invalid_argument If occupied.
 */
void require_unattached(bool occupied, const char* message) {
    if (occupied) {
        throw std::invalid_argument{message};
    }
}

/**
 * @brief Requires that an entity has no voxel, rigid or static body.
 * @param components Components of the entity.
 * @throws std::invalid_argument If a body is attached.
 */
void require_free_physics_body(const EntityComponents& components) {
    require_unattached(components.voxel_body.valid(),
                       "Entity already has a voxel body");
    require_unattached(components.rigid_body.valid(),
                       "Entity already has a rigid body");
    require_unattached(components.static_body.valid(),
                       "Entity already has a static body");
}

/**
 * @brief Requires that an entity has no voxel body or voxel grid.
 * @param components Components of the entity.
 * @throws std::invalid_argument If either is attached.
 */
void require_free_voxel_grid(const EntityComponents& components) {
    require_unattached(components.voxel_body.valid(),
                       "Entity already has a voxel body");
    require_unattached(components.voxel_grid.valid(),
                       "Entity already has a voxel grid");
}

/**
 * @brief Creates an entity and registers it in the component table, transform
 * cache and change log.
 * @param impl Scene state.
 * @param config Configuration of the entity.
 * @return Handle of the new entity.
 */
[[nodiscard]] EntityHandle emplace_entity(auto& impl, EntityConfig config) {
    const EntityHandle handle = impl.entities.emplace(std::move(config));
    impl.entity_components.add(handle);
    impl.transforms.add(handle);
    impl.record_created(handle);
    return handle;
}

/**
 * @brief Clears the voxel body, grid, rigid body and static body handles of a
 * component set.
 * @param components Component set to clear.
 */
void detach_voxel_body(EntityComponents& components) noexcept {
    components.voxel_body = {};
    components.voxel_grid = {};
    components.rigid_body = {};
    components.static_body = {};
}

/**
 * @brief Stores the physics body of a voxel body state as the entity's rigid or
 * static body, clearing the other.
 * @param components Component set to update.
 * @param state Voxel body state.
 */
void attach_body_slot(EntityComponents& components, const auto& state) {
    if (state.rigid.valid()) {
        components.rigid_body = state.rigid;
        components.static_body = {};
    } else {
        components.static_body = state.fixed;
        components.rigid_body = {};
    }
}

/** Connected group of solid cells found when a grid splits, with its bounds and
 * whether it is anchored. */
struct Component {
    std::vector<std::size_t> cells;
    VoxelCoord min{};
    VoxelCoord max{};
    bool anchored{};
};

[[nodiscard]] std::
    vector<VoxelBodyHandle>
    /**
     * @brief Returns the voxel bodies sorted by handle index for deterministic
     * iteration.
     * @param impl Scene state.
     */
    ordered_voxel_bodies(const auto& impl) {
    std::vector<VoxelBodyHandle> result(impl.voxel_bodies.handles().begin(),
                                        impl.voxel_bodies.handles().end());
    std::ranges::sort(result, {}, &VoxelBodyHandle::index);
    return result;
}

[[nodiscard]] std::
    vector<Component>
    /**
     * @brief Finds the face-connected groups of selected cells with a
     * breadth-first search.
     * @param grid Grid that defines the dimensions.
     * @param selected One flag per cell saying whether it is part of a group.
     * @param anchor_below Cells at or below this layer anchor their group;
     * negative anchors none.
     * @return The groups in order of their first cell.
     */
    connected_components(const VoxelGrid& grid,
                         const std::vector<bool>& selected,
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

/**
 * @brief Reads the current transform of a voxel body's physics body.
 * @param impl Scene state.
 * @param state State of the voxel body.
 */
[[nodiscard]] Transform state_transform(const auto& impl,
                                        const VoxelBodyState& state) {
    if (is_dynamic(state.kind)) {
        return impl.physics.rigid_body(state.rigid).transform();
    }
    return impl.physics.static_body(state.fixed).transform();
}

/** Linear and angular velocity handed to a new physics body. */
struct MotionState {
    Vec3 linear{};
    Vec3 angular{};
};

/**
 * @brief Replaces the physics body of a voxel body to give it another kind,
 * keeping its pose and velocity. Does nothing if the kind is unchanged.
 * @param impl Scene state.
 * @param state State of the voxel body.
 * @param owner Entity that owns the body.
 * @param kind New kind.
 * @param transform Pose of the new body.
 * @param motion Velocities of the new body when it is dynamic.
 */
void set_state_kind(auto& impl, VoxelBodyState& state, EntityHandle owner,
                    VoxelBodyKind kind, Transform transform,
                    const MotionState& motion) {
    if (state.kind == kind) {
        return;
    }
    if (state.rigid.valid()) {
        impl.physics.destroy_rigid_body(state.rigid);
        impl.rigid_body_owners.clear(state.rigid);
        impl.record_removed(owner, SceneComponentKind::RigidBody, state.rigid);
        state.rigid = {};
    }
    if (state.fixed.valid()) {
        impl.physics.destroy_static_body(state.fixed);
        impl.static_body_owners.clear(state.fixed);
        impl.record_removed(owner, SceneComponentKind::StaticBody, state.fixed);
        state.fixed = {};
    }
    state.kind = kind;
    if (is_dynamic(kind)) {
        state.rigid = impl.physics.create_rigid_body();
        RigidBody& body = impl.physics.rigid_body(state.rigid);
        body.set_transform(transform);
        body.set_linear_velocity(motion.linear);
        body.set_angular_velocity(motion.angular);
        body.set_voxel_grid(state.grid);
    } else {
        state.fixed = impl.physics.create_static_body();
        StaticBody& fixed = impl.physics.static_body(state.fixed);
        fixed.set_transform(transform);
        fixed.set_kinematic(kind == VoxelBodyKind::Kinematic);
    }
    if (state.rigid.valid()) {
        impl.rigid_body_owners.set(state.rigid, owner);
        impl.record_attached(owner, SceneComponentKind::RigidBody, state.rigid);
    }
    if (state.fixed.valid()) {
        impl.static_body_owners.set(state.fixed, owner);
        impl.record_attached(owner, SceneComponentKind::StaticBody,
                             state.fixed);
    }
    if (EntityComponents* components = impl.entity_components.find(owner);
        components != nullptr) {
        attach_body_slot(*components, state);
    }
    impl.refresh_component_active(owner);
    state.collider_version = 0;
}

[[nodiscard]] VoxelBodyHandle
/**
 * @brief Creates a new voxel body, grid and entity for a connected group of cells split off a source body.
 * The piece inherits the source entity's groups and activity.
 * @param impl Scene state.
 * @param source Entity of the source body.
 * @param source_dims Dimensions of the source grid.
 * @param palette Palette copied to the piece.
 * @param source_cells Cells of the source grid.
 * @param component Group of cells that forms the piece.
 * @param kind Kind of the new body.
 * @param anchor_below Anchor layer of the source body.
 * @param source_transform Transform of the source grid.
 * @param motion Velocities of the new body when it is dynamic.
 * @return Handle of the new voxel body.
 */
create_piece(auto& impl, EntityHandle source, GridDims source_dims,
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
    state.created_step = impl.physics_step;
    if (is_dynamic(kind)) {
        state.rigid = impl.physics.create_rigid_body();
        RigidBody& body = impl.physics.rigid_body(state.rigid);
        body.set_transform(transform);
        body.set_linear_velocity(motion.linear);
        body.set_angular_velocity(motion.angular);
        body.set_voxel_grid(grid);
    } else {
        state.fixed = impl.physics.create_static_body();
        StaticBody& fixed = impl.physics.static_body(state.fixed);
        fixed.set_transform(transform);
        fixed.set_kinematic(kind == VoxelBodyKind::Kinematic);
    }
    const EntityHandle entity = emplace_entity(
        impl, EntityConfig{"VoxelPiece" + std::to_string(++impl.generated_name),
                           transform});
    impl.grid_owners.set(grid, entity);
    impl.record_attached(entity, SceneComponentKind::VoxelGrid, grid);
    if (state.rigid.valid()) {
        impl.rigid_body_owners.set(state.rigid, entity);
        impl.record_attached(entity, SceneComponentKind::RigidBody,
                             state.rigid);
    }
    if (state.fixed.valid()) {
        impl.static_body_owners.set(state.fixed, entity);
        impl.record_attached(entity, SceneComponentKind::StaticBody,
                             state.fixed);
    }
    const VoxelBodyHandle handle = impl.voxel_bodies.emplace(state);
    impl.voxel_body_owners.set(handle, entity);
    impl.record_attached(entity, SceneComponentKind::VoxelBody, handle);
    EntityComponents& components = impl.entity_components.at(entity);
    components.voxel_body = handle;
    components.voxel_grid = grid;
    attach_body_slot(components, state);
    impl.inherit_entity_state(source, entity);
    return handle;
}

} // namespace

void Scene::Impl::apply_active(EntityHandle entity, bool active_in_hierarchy) {
    const EntityComponents* components = entity_components.find(entity);
    if (components == nullptr) {
        return;
    }
    if (physics.has_rigid_body(components->rigid_body)) {
        physics.rigid_body(components->rigid_body)
            .set_simulated(active_in_hierarchy);
    }
    if (physics.has_static_body(components->static_body)) {
        physics.static_body(components->static_body)
            .set_simulated(active_in_hierarchy);
    }
    if (particles.has_emitter(components->particle_emitter)) {
        particles.emitter(components->particle_emitter)
            .set_suspended(!active_in_hierarchy);
    }
}

void Scene::Impl::refresh_active(EntityHandle entity, bool parent_active) {
    Entity& value = entities.at(entity);
    const bool active = parent_active && value.active_;
    if (value.active_in_hierarchy_ == active) {
        return;
    }
    value.active_in_hierarchy_ = active;
    apply_active(entity, active);
    record(SceneChangeKind::EntityActiveChanged, entity, {}, {});
    const std::vector<EntityHandle> children = value.children_;
    for (const EntityHandle child : children) {
        refresh_active(child, active);
    }
}

void Scene::Impl::join_group(EntityHandle entity, std::string_view group) {
    if (group.empty()) {
        throw std::invalid_argument{"Group name must not be empty"};
    }
    Entity& value = entities.at(entity);
    const auto member = std::ranges::lower_bound(value.groups_, group);
    if (member != value.groups_.end() && *member == group) {
        return;
    }
    value.groups_.insert(member, std::string{group});
    const auto position = std::ranges::lower_bound(group_names, group);
    const auto index = std::distance(group_names.begin(), position);
    if (position == group_names.end() || *position != group) {
        group_names.insert(position, std::string{group});
        group_members.insert(group_members.begin() + index,
                             std::vector<EntityHandle>{});
    }
    std::vector<EntityHandle>& members =
        group_members[static_cast<std::size_t>(index)];
    members.insert(std::ranges::lower_bound(members, entity.index, {},
                                            &EntityHandle::index),
                   entity);
}

void Scene::Impl::refresh_component_active(EntityHandle entity) {
    if (entities.contains(entity)) {
        apply_active(entity, entities.at(entity).active_in_hierarchy_);
    }
}

void Scene::Impl::inherit_entity_state(EntityHandle source,
                                       EntityHandle target) {
    if (source == target || !entities.contains(source)) {
        return;
    }
    const std::vector<std::string> groups = entities.at(source).groups_;
    const bool active = entities.at(source).active_in_hierarchy_;
    for (const std::string& group : groups) {
        join_group(target, group);
    }
    entities.at(target).active_ = active;
    refresh_active(target, true);
}

void Scene::Impl::leave_all_groups(EntityHandle entity) {
    Entity& value = entities.at(entity);
    for (const std::string& group : value.groups_) {
        const std::size_t index = find_group(group);
        if (index == group_names.size()) {
            continue;
        }
        std::erase(group_members[index], entity);
        if (group_members[index].empty()) {
            group_names.erase(group_names.begin() +
                              static_cast<std::ptrdiff_t>(index));
            group_members.erase(group_members.begin() +
                                static_cast<std::ptrdiff_t>(index));
        }
    }
    value.groups_.clear();
}

std::span<const RigidBodyHandle> Scene::Impl::ordered_rigid_bodies() {
    const std::span<const RigidBodyHandle> handles = physics.rigid_bodies();
    ordered_rigid.assign(handles.begin(), handles.end());
    std::ranges::sort(ordered_rigid, {}, &RigidBodyHandle::index);
    return ordered_rigid;
}

Transform Scene::Impl::resolve_global(EntityHandle entity) noexcept {
    const TransformSlot* slot = transforms.find(entity);
    const Entity* value = entities.find(entity);
    if (slot == nullptr || value == nullptr) {
        return Transform{};
    }
    if (!slot->stale) {
        return slot->global;
    }
    const Transform global =
        value->parent_.valid()
            ? resolve_global(value->parent_) * value->transform_
            : value->transform_;
    TransformSlot* target = transforms.find(entity);
    target->global = global;
    target->stale = false;
    ++resolved_transforms;
    return global;
}

void Scene::Impl::mark_subtree(EntityHandle entity) noexcept {
    TransformSlot* slot = transforms.find(entity);
    const Entity* value = entities.find(entity);
    if (slot == nullptr || value == nullptr) {
        return;
    }
    slot->stale = true;
    slot->pending = true;
    ++invalidated_transforms;
    const std::span<const EntityHandle> children = value->children_;
    for (const EntityHandle child : children) {
        mark_subtree(child);
    }
}

void Scene::Impl::invalidate_transform(EntityHandle entity) {
    const TransformSlot* slot = transforms.find(entity);
    if (slot == nullptr) {
        return;
    }
    if (!slot->pending) {
        dirty_roots.push_back(entity);
    }
    mark_subtree(entity);
}

void Scene::Impl::synchronize_consumers(EntityHandle entity,
                                        const Transform& global,
                                        bool physics_bodies) noexcept {
    const EntityComponents* components = entity_components.find(entity);
    if (components == nullptr) {
        return;
    }
    if (Camera* component = cameras.find(components->camera);
        component != nullptr) {
        component->set_transform(global);
    }
    if (DirectionalLight* component =
            directional_lights.find(components->directional_light);
        component != nullptr) {
        component->set_transform(global);
    }
    if (PointLight* component = point_lights.find(components->point_light);
        component != nullptr) {
        component->set_transform(global);
    }
    if (SpotLight* component = spot_lights.find(components->spot_light);
        component != nullptr) {
        component->set_transform(global);
    }
    if (VoxelGrid* component = grids.find(components->voxel_grid);
        component != nullptr) {
        component->set_transform(global);
    }
    if (audio.has_source(components->audio_source)) {
        audio.source(components->audio_source).set_transform(global);
    }
    if (audio.has_listener(components->audio_listener)) {
        audio.listener(components->audio_listener).set_transform(global);
    }
    if (audio.has_zone(components->audio_zone)) {
        audio.zone(components->audio_zone).set_transform(global);
    }
    if (particles.has_emitter(components->particle_emitter)) {
        particles.emitter(components->particle_emitter).set_transform(global);
    }
    if (!physics_bodies) {
        return;
    }
    if (physics.has_rigid_body(components->rigid_body)) {
        physics.rigid_body(components->rigid_body).set_transform(global);
    }
    if (physics.has_static_body(components->static_body)) {
        physics.static_body(components->static_body).set_transform(global);
    }
}

void Scene::Impl::synchronize_subtree(EntityHandle entity,
                                      bool physics_bodies) noexcept {
    const Entity* value = entities.find(entity);
    if (value == nullptr) {
        return;
    }
    synchronize_consumers(entity, resolve_global(entity), physics_bodies);
    ++synchronized_transforms;
    if (TransformSlot* slot = transforms.find(entity); slot != nullptr) {
        slot->pending = false;
    }
    const std::span<const EntityHandle> children = value->children_;
    for (const EntityHandle child : children) {
        synchronize_subtree(child, physics_bodies);
    }
}

void Scene::Impl::resolve_transforms() noexcept {
    if (dirty_roots.empty()) {
        return;
    }
    VOXEL_PROFILE_ZONE("resolve transforms");
    resolve_scratch.swap(dirty_roots);
    dirty_roots.clear();
    std::ranges::sort(resolve_scratch, {}, &EntityHandle::index);
    dirty_roots_seen += resolve_scratch.size();
    for (const EntityHandle root : resolve_scratch) {
        const TransformSlot* slot = transforms.find(root);
        if (slot == nullptr || !slot->pending) {
            continue;
        }
        synchronize_subtree(root, true);
    }
    resolve_scratch.clear();
}

void Scene::Impl::publish_transform_stats() noexcept {
    transform_stats.dirty = dirty_roots_seen;
    transform_stats.invalidated = invalidated_transforms;
    transform_stats.resolved = resolved_transforms;
    transform_stats.synchronized = synchronized_transforms;
    dirty_roots_seen = 0;
    invalidated_transforms = 0;
    resolved_transforms = 0;
    synchronized_transforms = 0;
}

void Scene::Impl::write_render_subtree(EntityHandle entity,
                                       const Transform& global) noexcept {
    const Entity* value = entities.find(entity);
    if (value == nullptr) {
        return;
    }
    synchronize_consumers(entity, global, false);
    const std::span<const EntityHandle> children = value->children_;
    for (const EntityHandle child : children) {
        const Entity* child_value = entities.find(child);
        if (child_value != nullptr) {
            write_render_subtree(child, global * child_value->transform_);
        }
    }
}

void Scene::Impl::restore_render_transforms() {
    for (const RigidBodyHandle handle : ordered_rigid_bodies()) {
        const EntityHandle owner = rigid_body_owners.owner(handle);
        if (entities.contains(owner)) {
            write_render_subtree(owner, resolve_global(owner));
            continue;
        }
        const RigidBody& body = physics.rigid_body(handle);
        if (VoxelGrid* grid = grids.find(body.voxel_grid()); grid != nullptr) {
            grid->set_transform(body.transform());
        }
    }
}

void Scene::Impl::apply_interpolation(float alpha) {
    transform_stats.interpolated = 0;
    if (!interpolation_enabled) {
        if (interpolation_applied) {
            restore_render_transforms();
            interpolation_applied = false;
        }
        return;
    }
    VOXEL_PROFILE_ZONE("transform interpolation");
    const float fraction = std::clamp(alpha, 0.0F, 1.0F);
    for (const RigidBodyHandle handle : ordered_rigid_bodies()) {
        const RigidBody& body = physics.rigid_body(handle);
        if (!body.simulated()) {
            continue;
        }
        const RigidPose* pose = poses.find(handle);
        if (pose == nullptr) {
            continue;
        }
        const Transform global =
            to_transform(interpolate(pose->previous, pose->current, fraction));
        const EntityHandle owner = rigid_body_owners.owner(handle);
        if (entities.contains(owner)) {
            write_render_subtree(owner, global);
        } else if (VoxelGrid* grid = grids.find(body.voxel_grid());
                   grid != nullptr) {
            grid->set_transform(global);
        } else {
            continue;
        }
        ++transform_stats.interpolated;
    }
    interpolation_applied = true;
}

void Scene::Impl::apply_body_transforms() {
    VOXEL_PROFILE_ZONE("body transforms");
    for (const RigidBodyHandle handle : ordered_rigid_bodies()) {
        const RigidBody& body = physics.rigid_body(handle);
        poses.record(handle, Pose{body.position(), body.rotation()});
        if (!body.simulated()) {
            continue;
        }
        const Transform global = body.transform();
        const EntityHandle owner = rigid_body_owners.owner(handle);
        if (!entities.contains(owner)) {
            if (VoxelGrid* grid = grids.find(body.voxel_grid());
                grid != nullptr) {
                grid->set_transform(global);
            }
            continue;
        }
        Entity& entity = entities.at(owner);
        entity.transform_ =
            entity.parent_.valid()
                ? inverse_orthonormal(resolve_global(entity.parent_)) * global
                : global;
        mark_subtree(owner);
        TransformSlot* slot = transforms.find(owner);
        slot->global = global;
        slot->stale = false;
        synchronize_subtree(owner, false);
    }
}

void Scene::Impl::synchronize_voxel_colliders() {
    VOXEL_PROFILE_ZONE("voxel colliders");
    for (const VoxelBodyHandle handle : ordered_voxel_bodies(*this)) {
        VoxelBodyState& state = voxel_bodies.at(handle);
        const VoxelGrid& grid = grids.at(state.grid);
        if (state.collider_version == grid.version()) {
            continue;
        }
        if (is_dynamic(state.kind)) {
            build_voxel_colliders(physics.rigid_body(state.rigid), grid);
        } else {
            build_voxel_colliders(physics.static_body(state.fixed), grid);
        }
        state.collider_version = grid.version();
    }
}

void Scene::Impl::synchronize_voxel_owners() {
    for (const VoxelBodyHandle handle : voxel_bodies.handles()) {
        const VoxelBodyState& state = voxel_bodies.at(handle);
        const EntityHandle owner = voxel_body_owners.owner(handle);
        if (state.rigid.valid()) {
            rigid_body_owners.set(state.rigid, owner);
        }
        if (state.fixed.valid()) {
            static_body_owners.set(state.fixed, owner);
        }
        if (EntityComponents* components = entity_components.find(owner);
            components != nullptr) {
            components->voxel_body = handle;
            components->voxel_grid = state.grid;
            attach_body_slot(*components, state);
        }
    }
}

void Scene::Impl::process_destruction() {
    VOXEL_PROFILE_ZONE("voxel destruction");
    ++physics_step;
    destruction_stats = {};
    voxel_body_splits.clear();
    voxel_breaks.clear();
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
        float closing_speed{};
    };
    struct DamagePoint {
        Vec3 world{};
        Vec3 direction{};
        float closing_speed{};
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
        found->closing_speed =
            std::max(found->closing_speed, point.closing_speed);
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

    const auto settled = [&](VoxelBodyHandle handle) {
        return !handle.valid() ||
               physics_step - voxel_bodies.at(handle).created_step >=
                   destruction_settle_steps;
    };

    for (const ImpactSample& impact : impacts) {
        if (impact.closing_speed < destruction_settings.minimum_impact_speed) {
            continue;
        }
        const VoxelBodyHandle first = body_handle_of(impact.shape_a);
        const VoxelBodyHandle second = body_handle_of(impact.shape_b);
        if (!settled(first) || !settled(second)) {
            continue;
        }
        ++destruction_stats.impacts;
        const float offset = VoxelGrid::voxel_size_meters * 0.25F;
        accumulate(first,
                   {impact.point - impact.normal * offset, -impact.normal,
                    impact.closing_speed},
                   impact.impulse);
        accumulate(second,
                   {impact.point + impact.normal * offset, impact.normal,
                    impact.closing_speed},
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
        const EntityHandle source_entity = voxel_body_owners.owner(buffer.body);
        const VoxelBodyKind source_kind = state.kind;
        const std::int32_t anchor_below = state.anchor_below;
        MotionState motion{};
        if (is_dynamic(state.kind)) {
            const RigidBody& body = physics.rigid_body(state.rigid);
            motion.linear = body.linear_velocity();
            motion.angular = body.angular_velocity();
        } else if (state.kind == VoxelBodyKind::Kinematic) {
            const StaticBody& body = physics.static_body(state.fixed);
            motion.linear = body.linear_velocity();
            motion.angular = body.angular_velocity();
        }
        const float size = VoxelGrid::voxel_size_meters;
        for (std::size_t i = 0;
             i < cells.size() && voxel_breaks.size() < voxel_break_limit; ++i) {
            if (!failed[i]) {
                continue;
            }
            const VoxelCoord coord = cell_coord(dims, i);
            const Vec3 local{(static_cast<float>(coord.x) + 0.5F) * size,
                             (static_cast<float>(coord.y) + 0.5F) * size,
                             (static_cast<float>(coord.z) + 0.5F) * size};
            const Vec3 world = transform_point(transform, local);
            voxel_breaks.push_back(VoxelBreak{
                source_entity, buffer.body, world,
                motion.linear + cross(motion.angular, world - transform.origin),
                cells[i], palette[cells[i]].color});
        }
        std::vector<Component> solid_components =
            connected_components(source, remaining, anchor_below);
        std::vector<Component> failed_components =
            connected_components(source, failed, -1);
        std::size_t retained = std::numeric_limits<std::size_t>::max();
        for (std::size_t i = 0; i < solid_components.size(); ++i) {
            const bool eligible =
                is_dynamic(source_kind) || solid_components[i].anchored;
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
                !is_dynamic(source_kind) && solid_components[retained].anchored
                    ? source_kind
                    : VoxelBodyKind::Dynamic;
            set_state_kind(*this, state, source_entity, retained_kind,
                           transform, motion);
            state.collider_version = 0;
            push_split({source_entity, source_entity, buffer.body, true});
        } else {
            const VoxelBodyState removed = state;
            if (removed.rigid.valid()) {
                physics.destroy_rigid_body(removed.rigid);
                rigid_body_owners.clear(removed.rigid);
            }
            if (removed.fixed.valid()) {
                physics.destroy_static_body(removed.fixed);
                static_body_owners.clear(removed.fixed);
            }
            grids.erase(removed.grid);
            grid_owners.clear(removed.grid);
            voxel_bodies.erase(buffer.body);
            voxel_body_owners.clear(buffer.body);
            if (EntityComponents* components =
                    entity_components.find(source_entity);
                components != nullptr) {
                detach_voxel_body(*components);
            }
            remove_voxel_body_components(source_entity, removed, buffer.body);
        }
        for (std::size_t i = 0; i < solid_components.size(); ++i) {
            if (i == retained) {
                continue;
            }
            const VoxelBodyKind kind =
                !is_dynamic(source_kind) && solid_components[i].anchored
                    ? source_kind
                    : VoxelBodyKind::Dynamic;
            const VoxelBodyHandle piece = create_piece(
                *this, source_entity, dims, palette, cells, solid_components[i],
                kind, anchor_below, transform, motion);
            push_split(
                {source_entity, voxel_body_owners.owner(piece), piece, false});
            ++destruction_stats.bodies_created;
        }
        float failed_mass{};
        for (const Component& component : failed_components) {
            for (const std::size_t index : component.cells) {
                failed_mass += std::max(palette[cells[index]].density, 0.001F) *
                               std::pow(VoxelGrid::voxel_size_meters, 3.0F);
            }
        }
        const float released_impulse = length(buffer.impulse);
        const float released_speed =
            std::min(released_impulse / std::max(failed_mass, 0.001F),
                     buffer.closing_speed);
        const Vec3 released_velocity =
            source_kind == VoxelBodyKind::Static && released_impulse > 0.0F
                ? buffer.impulse * (released_speed / released_impulse)
                : (source_kind == VoxelBodyKind::Static ? Vec3{}
                                                        : motion.linear);
        const MotionState released{released_velocity, motion.angular};
        for (const Component& component : failed_components) {
            const VoxelBodyHandle piece = create_piece(
                *this, source_entity, dims, palette, cells, component,
                VoxelBodyKind::Dynamic, -1, transform, released);
            push_split(
                {source_entity, voxel_body_owners.owner(piece), piece, false});
            ++destruction_stats.bodies_created;
        }
    }
}

Scene::Scene() : impl_{std::make_unique<Impl>()} {}

Scene::~Scene() = default;

Scene::Scene(Scene&&) noexcept = default;

Scene& Scene::operator=(Scene&&) noexcept = default;

EntityHandle Scene::create_entity(EntityConfig config) {
    if (config.parent.valid() && !impl_->entities.contains(config.parent)) {
        throw std::out_of_range{"Entity parent is not live"};
    }
    const EntityHandle handle = emplace_entity(*impl_, std::move(config));
    const EntityHandle parent = impl_->entities.at(handle).parent_;
    if (parent.valid()) {
        impl_->entities.at(parent).children_.push_back(handle);
    }
    impl_->refresh_active(handle,
                          !parent.valid() ||
                              impl_->entities.at(parent).active_in_hierarchy_);
    return handle;
}

bool Scene::has_entity(EntityHandle handle) const noexcept {
    return impl_->entities.contains(handle);
}

Entity& Scene::entity(EntityHandle handle) {
    return impl_->entities.at(handle);
}

const Entity& Scene::entity(EntityHandle handle) const {
    return impl_->entities.at(handle);
}

std::span<const EntityHandle> Scene::entities() const noexcept {
    return impl_->entities.handles();
}

Transform Scene::entity_global_transform(EntityHandle handle) const {
    static_cast<void>(impl_->entities.at(handle));
    return impl_->resolve_global(handle);
}

void Scene::resolve_transforms() {
    impl_->resolve_transforms();
    impl_->publish_transform_stats();
}

void Scene::apply_transform_interpolation(float alpha) {
    impl_->apply_interpolation(alpha);
}

void Scene::set_transform_interpolation(bool enabled) noexcept {
    impl_->interpolation_enabled = enabled;
}

bool Scene::transform_interpolation() const noexcept {
    return impl_->interpolation_enabled;
}

const TransformStats& Scene::transform_stats() const noexcept {
    return impl_->transform_stats;
}

void Scene::set_entity_name(EntityHandle handle, std::string name) {
    if (name.empty()) {
        throw std::invalid_argument{"Entity name must not be empty"};
    }
    impl_->entities.at(handle).name_ = std::move(name);
}

void Scene::set_entity_transform(EntityHandle handle,
                                 const Transform& transform) {
    impl_->entities.at(handle).transform_ = transform;
    impl_->invalidate_transform(handle);
}

void Scene::set_entity_global_transform(EntityHandle handle,
                                        const Transform& transform) {
    const EntityHandle parent = impl_->entities.at(handle).parent_;
    set_entity_transform(
        handle,
        parent.valid()
            ? inverse_orthonormal(entity_global_transform(parent)) * transform
            : transform);
}

void Scene::reparent_entity(EntityHandle handle, EntityHandle parent,
                            bool keep_global) {
    if (handle == parent || (parent.valid() && !has_entity(parent))) {
        throw std::invalid_argument{"Entity parent is invalid"};
    }
    for (EntityHandle ancestor = parent; ancestor.valid();
         ancestor = impl_->entities.at(ancestor).parent_) {
        if (ancestor == handle) {
            throw std::invalid_argument{
                "Entity hierarchy cannot contain a cycle"};
        }
    }
    Entity& value = impl_->entities.at(handle);
    const Transform global = entity_global_transform(handle);
    if (value.parent_.valid()) {
        auto& children = impl_->entities.at(value.parent_).children_;
        std::erase(children, handle);
    }
    value.parent_ = parent;
    if (parent.valid()) {
        Entity& new_parent = impl_->entities.at(parent);
        new_parent.children_.push_back(handle);
    }
    impl_->refresh_active(handle,
                          !parent.valid() ||
                              impl_->entities.at(parent).active_in_hierarchy_);
    if (keep_global) {
        set_entity_global_transform(handle, global);
    } else {
        set_entity_transform(handle, value.transform_);
    }
}

void Scene::set_entity_active(EntityHandle handle, bool active) {
    Entity& value = impl_->entities.at(handle);
    if (value.active_ == active) {
        return;
    }
    value.active_ = active;
    const EntityHandle parent = value.parent_;
    impl_->refresh_active(handle,
                          !parent.valid() ||
                              impl_->entities.at(parent).active_in_hierarchy_);
}

bool Scene::is_entity_active(EntityHandle handle) const noexcept {
    const Entity* value = impl_->entities.find(handle);
    return value != nullptr && value->active_;
}

bool Scene::is_entity_active_in_hierarchy(EntityHandle handle) const noexcept {
    const Entity* value = impl_->entities.find(handle);
    return value != nullptr && value->active_in_hierarchy_;
}

void Scene::add_entity_to_group(EntityHandle handle, std::string_view group) {
    impl_->join_group(handle, group);
}

void Scene::remove_entity_from_group(EntityHandle handle,
                                     std::string_view group) {
    Entity& value = impl_->entities.at(handle);
    const auto member = std::ranges::lower_bound(value.groups_, group);
    if (member == value.groups_.end() || *member != group) {
        return;
    }
    value.groups_.erase(member);
    const std::size_t index = impl_->find_group(group);
    if (index == impl_->group_names.size()) {
        return;
    }
    std::erase(impl_->group_members[index], handle);
    if (impl_->group_members[index].empty()) {
        impl_->group_names.erase(impl_->group_names.begin() +
                                 static_cast<std::ptrdiff_t>(index));
        impl_->group_members.erase(impl_->group_members.begin() +
                                   static_cast<std::ptrdiff_t>(index));
    }
}

bool Scene::entity_in_group(EntityHandle handle,
                            std::string_view group) const noexcept {
    const Entity* value = impl_->entities.find(handle);
    if (value == nullptr) {
        return false;
    }
    const auto member = std::ranges::lower_bound(value->groups_, group);
    return member != value->groups_.end() && *member == group;
}

std::span<const EntityHandle>
Scene::group_entities(std::string_view group) const noexcept {
    const std::size_t index = impl_->find_group(group);
    if (index == impl_->group_names.size()) {
        return {};
    }
    return impl_->group_members[index];
}

std::span<const std::string> Scene::group_names() const noexcept {
    return impl_->group_names;
}

EntityHandle Scene::find_entity(EntityHandle root,
                                std::string_view path) const {
    EntityHandle current = root;
    while (!path.empty()) {
        const std::size_t separator = path.find('/');
        const std::string_view part = path.substr(0, separator);
        if (part.empty()) {
            return {};
        }
        EntityHandle found{};
        const std::vector<EntityHandle> candidates =
            current.valid() ? impl_->entities.at(current).children_
                            : impl_->root_entities();
        for (const EntityHandle child : candidates) {
            if (impl_->entities.at(child).name_ == part) {
                found = child;
                break;
            }
        }
        if (!found.valid()) {
            return {};
        }
        current = found;
        path = separator == std::string_view::npos ? std::string_view{}
                                                   : path.substr(separator + 1);
    }
    return current;
}

void Scene::destroy_entity(EntityHandle handle) {
    const auto children = impl_->entities.at(handle).children_;
    for (const EntityHandle child : children) {
        destroy_entity(child);
    }
    const EntityComponents components = impl_->entity_components.at(handle);
    if (components.voxel_body.valid()) {
        destroy_voxel_body(components.voxel_body);
    }
    if (components.camera.valid()) {
        destroy_camera(components.camera);
    }
    if (components.directional_light.valid()) {
        destroy_directional_light(components.directional_light);
    }
    if (components.point_light.valid()) {
        destroy_point_light(components.point_light);
    }
    if (components.spot_light.valid()) {
        destroy_spot_light(components.spot_light);
    }
    if (has_voxel_grid(components.voxel_grid)) {
        destroy_voxel_grid(components.voxel_grid);
    }
    if (has_rigid_body(components.rigid_body)) {
        destroy_rigid_body(components.rigid_body);
    }
    if (has_static_body(components.static_body)) {
        destroy_static_body(components.static_body);
    }
    if (components.audio_source.valid()) {
        destroy_audio_source(components.audio_source);
    }
    if (components.audio_listener.valid()) {
        destroy_audio_listener(components.audio_listener);
    }
    if (components.audio_zone.valid()) {
        destroy_audio_zone(components.audio_zone);
    }
    if (components.animation_player.valid()) {
        destroy_animation_player(components.animation_player);
    }
    if (components.particle_emitter.valid()) {
        destroy_particle_emitter(components.particle_emitter);
    }
    if (components.ui_control != nullptr) {
        detach_ui_control(handle);
    }
    impl_->leave_all_groups(handle);
    Entity& value = impl_->entities.at(handle);
    if (value.parent_.valid()) {
        std::erase(impl_->entities.at(value.parent_).children_, handle);
    }
    impl_->entity_components.remove(handle);
    impl_->transforms.remove(handle);
    impl_->entities.erase(handle);
    impl_->record_destroyed(handle);
}

void Scene::queue_destroy_entity(EntityHandle handle) {
    static_cast<void>(impl_->entities.at(handle));
    if (std::ranges::find(impl_->destroy_queue, handle) !=
        impl_->destroy_queue.end()) {
        return;
    }
    impl_->destroy_queue.push_back(handle);
    impl_->record(SceneChangeKind::EntityDestroyQueued, handle, {}, {});
}

bool Scene::is_destroy_queued(EntityHandle handle) const noexcept {
    return handle.valid() && std::ranges::find(impl_->destroy_queue, handle) !=
                                 impl_->destroy_queue.end();
}

std::span<const EntityHandle> Scene::queued_destroy_entities() const noexcept {
    return impl_->destroy_queue;
}

void Scene::flush_destroy_queue() {
    VOXEL_PROFILE_ZONE("flush destroy queue");
    impl_->changes.clear();
    std::vector<EntityHandle> pending;
    pending.swap(impl_->destroy_queue);
    std::ranges::sort(pending, {}, &EntityHandle::index);
    for (const EntityHandle handle : pending) {
        if (impl_->entities.contains(handle)) {
            destroy_entity(handle);
        }
    }
}

CameraHandle Scene::create_camera() {
    return create_camera(create_entity(
        EntityConfig{"Camera" + std::to_string(++impl_->generated_name)}));
}

CameraHandle Scene::create_camera(EntityHandle entity) {
    static_cast<void>(impl_->entities.at(entity));
    require_unattached(impl_->entity_components.at(entity).camera.valid(),
                       "Entity already has a camera");
    const CameraHandle handle = impl_->cameras.emplace();
    impl_->camera_owners.set(handle, entity);
    impl_->entity_components.at(entity).camera = handle;
    impl_->cameras.at(handle).set_transform(entity_global_transform(entity));
    impl_->record_attached(entity, SceneComponentKind::Camera, handle);
    return handle;
}

EntityHandle Scene::camera_entity(CameraHandle handle) const {
    static_cast<void>(impl_->cameras.at(handle));
    return impl_->live_owner(impl_->camera_owners.owner(handle));
}

CameraHandle Scene::find_camera(EntityHandle entity) const noexcept {
    const EntityComponents* components = impl_->entity_components.find(entity);
    return components != nullptr ? components->camera : CameraHandle{};
}

Camera& Scene::camera(CameraHandle handle) {
    impl_->resolve_transforms();
    return impl_->cameras.at(handle);
}

const Camera& Scene::camera(CameraHandle handle) const {
    impl_->resolve_transforms();
    return impl_->cameras.at(handle);
}

bool Scene::has_camera(CameraHandle handle) const noexcept {
    return impl_->cameras.contains(handle);
}

void Scene::destroy_camera(CameraHandle handle) {
    const EntityHandle owner = impl_->camera_owners.owner(handle);
    impl_->cameras.erase(handle);
    impl_->camera_owners.clear(handle);
    if (EntityComponents* components = impl_->entity_components.find(owner);
        components != nullptr && components->camera == handle) {
        components->camera = {};
    }
    impl_->record_removed(owner, SceneComponentKind::Camera, handle);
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
    impl_->resolve_transforms();
    if (!is_entity_active_in_hierarchy(
            impl_->camera_owners.owner(impl_->current_camera))) {
        return nullptr;
    }
    return impl_->cameras.find(impl_->current_camera);
}

VoxelGridHandle Scene::create_voxel_grid(GridDims dims, Vec3 origin) {
    return create_voxel_grid(
        create_entity(
            EntityConfig{"VoxelGrid" + std::to_string(++impl_->generated_name),
                         Transform{{}, origin}}),
        dims);
}

VoxelGridHandle Scene::create_voxel_grid(EntityHandle entity, GridDims dims) {
    static_cast<void>(impl_->entities.at(entity));
    require_free_voxel_grid(impl_->entity_components.at(entity));
    const VoxelGridHandle handle = impl_->grids.emplace(dims);
    impl_->grid_owners.set(handle, entity);
    impl_->entity_components.at(entity).voxel_grid = handle;
    impl_->grids.at(handle).set_transform(entity_global_transform(entity));
    impl_->record_attached(entity, SceneComponentKind::VoxelGrid, handle);
    return handle;
}

EntityHandle Scene::voxel_grid_entity(VoxelGridHandle handle) const {
    static_cast<void>(impl_->grids.at(handle));
    return impl_->live_owner(impl_->grid_owners.owner(handle));
}

VoxelGridHandle Scene::find_voxel_grid(EntityHandle entity) const noexcept {
    const EntityComponents* components = impl_->entity_components.find(entity);
    return components != nullptr ? components->voxel_grid : VoxelGridHandle{};
}

VoxelGrid& Scene::voxel_grid(VoxelGridHandle handle) {
    impl_->resolve_transforms();
    return impl_->grids.at(handle);
}

const VoxelGrid& Scene::voxel_grid(VoxelGridHandle handle) const {
    impl_->resolve_transforms();
    return impl_->grids.at(handle);
}

bool Scene::has_voxel_grid(VoxelGridHandle handle) const noexcept {
    return impl_->grids.contains(handle);
}

void Scene::destroy_voxel_grid(VoxelGridHandle handle) {
    const EntityHandle owner = impl_->grid_owners.owner(handle);
    if (const EntityComponents* components =
            impl_->entity_components.find(owner);
        components != nullptr && components->voxel_body.valid() &&
        impl_->voxel_bodies.at(components->voxel_body).grid == handle) {
        destroy_voxel_body(components->voxel_body);
        return;
    }
    impl_->grids.erase(handle);
    impl_->grid_owners.clear(handle);
    if (EntityComponents* components = impl_->entity_components.find(owner);
        components != nullptr && components->voxel_grid == handle) {
        components->voxel_grid = {};
    }
    impl_->record_removed(owner, SceneComponentKind::VoxelGrid, handle);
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
    const EntityHandle owner = create_entity(
        EntityConfig{"VoxelBody" + std::to_string(++impl_->generated_name),
                     config.transform});
    return create_voxel_body(owner, config);
}

VoxelBodyHandle Scene::create_voxel_body(EntityHandle entity,
                                         const VoxelBodyConfig& config) {
    static_cast<void>(impl_->entities.at(entity));
    const EntityComponents& existing = impl_->entity_components.at(entity);
    require_free_voxel_grid(existing);
    require_free_physics_body(existing);
    const Transform transform = entity_global_transform(entity);
    const VoxelGridHandle grid = impl_->grids.emplace(config.dims);
    impl_->grid_owners.set(grid, entity);
    impl_->record_attached(entity, SceneComponentKind::VoxelGrid, grid);
    VoxelGrid& voxel_grid = impl_->grids.at(grid);
    voxel_grid.set_transform(transform);
    VoxelBodyState state{};
    state.grid = grid;
    state.kind = config.kind;
    state.anchor_below = config.anchor_below;
    state.created_step = impl_->physics_step;
    if (is_dynamic(config.kind)) {
        state.rigid = impl_->physics.create_rigid_body();
        RigidBody& rigid = impl_->physics.rigid_body(state.rigid);
        rigid.set_transform(transform);
        rigid.set_voxel_grid(grid);
        impl_->rigid_body_owners.set(state.rigid, entity);
        impl_->record_attached(entity, SceneComponentKind::RigidBody,
                               state.rigid);
    } else {
        state.fixed = impl_->physics.create_static_body();
        StaticBody& fixed = impl_->physics.static_body(state.fixed);
        fixed.set_transform(transform);
        fixed.set_kinematic(config.kind == VoxelBodyKind::Kinematic);
        impl_->static_body_owners.set(state.fixed, entity);
        impl_->record_attached(entity, SceneComponentKind::StaticBody,
                               state.fixed);
    }
    const VoxelBodyHandle handle = impl_->voxel_bodies.emplace(state);
    impl_->voxel_body_owners.set(handle, entity);
    impl_->record_attached(entity, SceneComponentKind::VoxelBody, handle);
    EntityComponents& components = impl_->entity_components.at(entity);
    components.voxel_body = handle;
    components.voxel_grid = grid;
    attach_body_slot(components, state);
    impl_->refresh_component_active(entity);
    return handle;
}

EntityHandle Scene::voxel_body_entity(VoxelBodyHandle handle) const {
    static_cast<void>(impl_->voxel_bodies.at(handle));
    return impl_->live_owner(impl_->voxel_body_owners.owner(handle));
}

VoxelBodyHandle Scene::find_voxel_body(EntityHandle entity) const noexcept {
    const EntityComponents* components = impl_->entity_components.find(entity);
    return components != nullptr ? components->voxel_body : VoxelBodyHandle{};
}

bool Scene::has_voxel_body(VoxelBodyHandle handle) const noexcept {
    return impl_->voxel_bodies.contains(handle);
}

void Scene::destroy_voxel_body(VoxelBodyHandle handle) {
    const VoxelBodyState state = impl_->voxel_bodies.at(handle);
    const EntityHandle owner = impl_->voxel_body_owners.owner(handle);
    if (state.rigid.valid() && impl_->physics.has_rigid_body(state.rigid)) {
        impl_->physics.destroy_rigid_body(state.rigid);
    }
    impl_->rigid_body_owners.clear(state.rigid);
    if (state.fixed.valid() && impl_->physics.has_static_body(state.fixed)) {
        impl_->physics.destroy_static_body(state.fixed);
    }
    impl_->static_body_owners.clear(state.fixed);
    if (impl_->grids.contains(state.grid)) {
        impl_->grids.erase(state.grid);
    }
    impl_->grid_owners.clear(state.grid);
    impl_->voxel_bodies.erase(handle);
    impl_->voxel_body_owners.clear(handle);
    if (EntityComponents* components = impl_->entity_components.find(owner);
        components != nullptr && components->voxel_body == handle) {
        detach_voxel_body(*components);
    }
    impl_->remove_voxel_body_components(owner, state, handle);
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

std::span<const VoxelBodySplit> Scene::voxel_body_splits() const noexcept {
    return impl_->voxel_body_splits;
}

std::span<const VoxelBreak> Scene::voxel_breaks() const noexcept {
    return impl_->voxel_breaks;
}

DirectionalLightHandle Scene::create_directional_light() {
    return create_directional_light(create_entity(EntityConfig{
        "DirectionalLight" + std::to_string(++impl_->generated_name)}));
}

DirectionalLightHandle Scene::create_directional_light(EntityHandle entity) {
    static_cast<void>(impl_->entities.at(entity));
    require_unattached(
        impl_->entity_components.at(entity).directional_light.valid(),
        "Entity already has a directional light");
    const DirectionalLightHandle handle = impl_->directional_lights.emplace();
    impl_->directional_light_owners.set(handle, entity);
    impl_->entity_components.at(entity).directional_light = handle;
    impl_->directional_lights.at(handle).set_transform(
        entity_global_transform(entity));
    impl_->record_attached(entity, SceneComponentKind::DirectionalLight,
                           handle);
    return handle;
}

EntityHandle
Scene::directional_light_entity(DirectionalLightHandle handle) const {
    static_cast<void>(impl_->directional_lights.at(handle));
    return impl_->live_owner(impl_->directional_light_owners.owner(handle));
}

DirectionalLightHandle
Scene::find_directional_light(EntityHandle entity) const noexcept {
    const EntityComponents* components = impl_->entity_components.find(entity);
    return components != nullptr ? components->directional_light
                                 : DirectionalLightHandle{};
}

DirectionalLight& Scene::directional_light(DirectionalLightHandle handle) {
    impl_->resolve_transforms();
    return impl_->directional_lights.at(handle);
}

const DirectionalLight&
Scene::directional_light(DirectionalLightHandle handle) const {
    impl_->resolve_transforms();
    return impl_->directional_lights.at(handle);
}

bool Scene::has_directional_light(
    DirectionalLightHandle handle) const noexcept {
    return impl_->directional_lights.contains(handle);
}

void Scene::destroy_directional_light(DirectionalLightHandle handle) {
    const EntityHandle owner = impl_->directional_light_owners.owner(handle);
    impl_->directional_lights.erase(handle);
    impl_->directional_light_owners.clear(handle);
    if (EntityComponents* components = impl_->entity_components.find(owner);
        components != nullptr && components->directional_light == handle) {
        components->directional_light = {};
    }
    impl_->record_removed(owner, SceneComponentKind::DirectionalLight, handle);
}

std::span<const DirectionalLightHandle>
Scene::directional_lights() const noexcept {
    return impl_->directional_lights.handles();
}

PointLightHandle Scene::create_point_light() {
    return create_point_light(create_entity(
        EntityConfig{"PointLight" + std::to_string(++impl_->generated_name)}));
}

PointLightHandle Scene::create_point_light(EntityHandle entity) {
    static_cast<void>(impl_->entities.at(entity));
    require_unattached(impl_->entity_components.at(entity).point_light.valid(),
                       "Entity already has a point light");
    const PointLightHandle handle = impl_->point_lights.emplace();
    impl_->point_light_owners.set(handle, entity);
    impl_->entity_components.at(entity).point_light = handle;
    impl_->point_lights.at(handle).set_transform(
        entity_global_transform(entity));
    impl_->record_attached(entity, SceneComponentKind::PointLight, handle);
    return handle;
}

EntityHandle Scene::point_light_entity(PointLightHandle handle) const {
    static_cast<void>(impl_->point_lights.at(handle));
    return impl_->live_owner(impl_->point_light_owners.owner(handle));
}

PointLightHandle Scene::find_point_light(EntityHandle entity) const noexcept {
    const EntityComponents* components = impl_->entity_components.find(entity);
    return components != nullptr ? components->point_light : PointLightHandle{};
}

PointLight& Scene::point_light(PointLightHandle handle) {
    impl_->resolve_transforms();
    return impl_->point_lights.at(handle);
}

const PointLight& Scene::point_light(PointLightHandle handle) const {
    impl_->resolve_transforms();
    return impl_->point_lights.at(handle);
}

bool Scene::has_point_light(PointLightHandle handle) const noexcept {
    return impl_->point_lights.contains(handle);
}

void Scene::destroy_point_light(PointLightHandle handle) {
    const EntityHandle owner = impl_->point_light_owners.owner(handle);
    impl_->point_lights.erase(handle);
    impl_->point_light_owners.clear(handle);
    if (EntityComponents* components = impl_->entity_components.find(owner);
        components != nullptr && components->point_light == handle) {
        components->point_light = {};
    }
    impl_->record_removed(owner, SceneComponentKind::PointLight, handle);
}

std::span<const PointLightHandle> Scene::point_lights() const noexcept {
    return impl_->point_lights.handles();
}

SpotLightHandle Scene::create_spot_light() {
    return create_spot_light(create_entity(
        EntityConfig{"SpotLight" + std::to_string(++impl_->generated_name)}));
}

SpotLightHandle Scene::create_spot_light(EntityHandle entity) {
    static_cast<void>(impl_->entities.at(entity));
    require_unattached(impl_->entity_components.at(entity).spot_light.valid(),
                       "Entity already has a spot light");
    const SpotLightHandle handle = impl_->spot_lights.emplace();
    impl_->spot_light_owners.set(handle, entity);
    impl_->entity_components.at(entity).spot_light = handle;
    impl_->spot_lights.at(handle).set_transform(
        entity_global_transform(entity));
    impl_->record_attached(entity, SceneComponentKind::SpotLight, handle);
    return handle;
}

EntityHandle Scene::spot_light_entity(SpotLightHandle handle) const {
    static_cast<void>(impl_->spot_lights.at(handle));
    return impl_->live_owner(impl_->spot_light_owners.owner(handle));
}

SpotLightHandle Scene::find_spot_light(EntityHandle entity) const noexcept {
    const EntityComponents* components = impl_->entity_components.find(entity);
    return components != nullptr ? components->spot_light : SpotLightHandle{};
}

SpotLight& Scene::spot_light(SpotLightHandle handle) {
    impl_->resolve_transforms();
    return impl_->spot_lights.at(handle);
}

const SpotLight& Scene::spot_light(SpotLightHandle handle) const {
    impl_->resolve_transforms();
    return impl_->spot_lights.at(handle);
}

bool Scene::has_spot_light(SpotLightHandle handle) const noexcept {
    return impl_->spot_lights.contains(handle);
}

void Scene::destroy_spot_light(SpotLightHandle handle) {
    const EntityHandle owner = impl_->spot_light_owners.owner(handle);
    impl_->spot_lights.erase(handle);
    impl_->spot_light_owners.clear(handle);
    if (EntityComponents* components = impl_->entity_components.find(owner);
        components != nullptr && components->spot_light == handle) {
        components->spot_light = {};
    }
    impl_->record_removed(owner, SceneComponentKind::SpotLight, handle);
}

std::span<const SpotLightHandle> Scene::spot_lights() const noexcept {
    return impl_->spot_lights.handles();
}

RigidBodyHandle Scene::create_rigid_body() {
    return create_rigid_body(create_entity(
        EntityConfig{"RigidBody" + std::to_string(++impl_->generated_name)}));
}

RigidBodyHandle Scene::create_rigid_body(EntityHandle entity) {
    static_cast<void>(impl_->entities.at(entity));
    require_free_physics_body(impl_->entity_components.at(entity));
    const RigidBodyHandle handle = impl_->physics.create_rigid_body();
    impl_->rigid_body_owners.set(handle, entity);
    impl_->entity_components.at(entity).rigid_body = handle;
    impl_->physics.rigid_body(handle).set_transform(
        entity_global_transform(entity));
    impl_->record_attached(entity, SceneComponentKind::RigidBody, handle);
    impl_->refresh_component_active(entity);
    return handle;
}

EntityHandle Scene::rigid_body_entity(RigidBodyHandle handle) const {
    static_cast<void>(impl_->physics.rigid_body(handle));
    return impl_->live_owner(impl_->rigid_body_owners.owner(handle));
}

RigidBodyHandle Scene::find_rigid_body(EntityHandle entity) const noexcept {
    const EntityComponents* components = impl_->entity_components.find(entity);
    return components != nullptr ? components->rigid_body : RigidBodyHandle{};
}

RigidBody& Scene::rigid_body(RigidBodyHandle handle) {
    impl_->resolve_transforms();
    return impl_->physics.rigid_body(handle);
}

const RigidBody& Scene::rigid_body(RigidBodyHandle handle) const {
    impl_->resolve_transforms();
    return impl_->physics.rigid_body(handle);
}

bool Scene::has_rigid_body(RigidBodyHandle handle) const noexcept {
    return impl_->physics.has_rigid_body(handle);
}

void Scene::destroy_rigid_body(RigidBodyHandle handle) {
    impl_->poses.clear(handle);
    const EntityHandle owner = impl_->rigid_body_owners.owner(handle);
    if (const EntityComponents* components =
            impl_->entity_components.find(owner);
        components != nullptr && components->voxel_body.valid() &&
        impl_->voxel_bodies.at(components->voxel_body).rigid == handle) {
        destroy_voxel_body(components->voxel_body);
        return;
    }
    impl_->physics.destroy_rigid_body(handle);
    impl_->rigid_body_owners.clear(handle);
    if (EntityComponents* components = impl_->entity_components.find(owner);
        components != nullptr && components->rigid_body == handle) {
        components->rigid_body = {};
    }
    impl_->record_removed(owner, SceneComponentKind::RigidBody, handle);
}

std::span<const RigidBodyHandle> Scene::rigid_bodies() const noexcept {
    return impl_->physics.rigid_bodies();
}

StaticBodyHandle Scene::create_static_body() {
    return create_static_body(create_entity(
        EntityConfig{"StaticBody" + std::to_string(++impl_->generated_name)}));
}

StaticBodyHandle Scene::create_static_body(EntityHandle entity) {
    static_cast<void>(impl_->entities.at(entity));
    require_free_physics_body(impl_->entity_components.at(entity));
    const StaticBodyHandle handle = impl_->physics.create_static_body();
    impl_->static_body_owners.set(handle, entity);
    impl_->entity_components.at(entity).static_body = handle;
    impl_->physics.static_body(handle).set_transform(
        entity_global_transform(entity));
    impl_->record_attached(entity, SceneComponentKind::StaticBody, handle);
    impl_->refresh_component_active(entity);
    return handle;
}

EntityHandle Scene::static_body_entity(StaticBodyHandle handle) const {
    static_cast<void>(impl_->physics.static_body(handle));
    return impl_->live_owner(impl_->static_body_owners.owner(handle));
}

StaticBodyHandle Scene::find_static_body(EntityHandle entity) const noexcept {
    const EntityComponents* components = impl_->entity_components.find(entity);
    return components != nullptr ? components->static_body : StaticBodyHandle{};
}

StaticBody& Scene::static_body(StaticBodyHandle handle) {
    impl_->resolve_transforms();
    return impl_->physics.static_body(handle);
}

const StaticBody& Scene::static_body(StaticBodyHandle handle) const {
    impl_->resolve_transforms();
    return impl_->physics.static_body(handle);
}

bool Scene::has_static_body(StaticBodyHandle handle) const noexcept {
    return impl_->physics.has_static_body(handle);
}

void Scene::destroy_static_body(StaticBodyHandle handle) {
    const EntityHandle owner = impl_->static_body_owners.owner(handle);
    if (const EntityComponents* components =
            impl_->entity_components.find(owner);
        components != nullptr && components->voxel_body.valid() &&
        impl_->voxel_bodies.at(components->voxel_body).fixed == handle) {
        destroy_voxel_body(components->voxel_body);
        return;
    }
    impl_->physics.destroy_static_body(handle);
    impl_->static_body_owners.clear(handle);
    if (EntityComponents* components = impl_->entity_components.find(owner);
        components != nullptr && components->static_body == handle) {
        components->static_body = {};
    }
    impl_->record_removed(owner, SceneComponentKind::StaticBody, handle);
}

std::span<const StaticBodyHandle> Scene::static_bodies() const noexcept {
    return impl_->physics.static_bodies();
}

AudioSourceHandle Scene::create_audio_source(EntityHandle entity) {
    static_cast<void>(impl_->entities.at(entity));
    require_unattached(impl_->entity_components.at(entity).audio_source.valid(),
                       "Entity already has an audio source");
    const AudioSourceHandle handle = impl_->audio.create_source();
    impl_->audio_source_owners.set(handle, entity);
    impl_->entity_components.at(entity).audio_source = handle;
    impl_->audio.source(handle).teleport(entity_global_transform(entity));
    impl_->record_attached(entity, SceneComponentKind::AudioSource, handle);
    return handle;
}

EntityHandle Scene::audio_source_entity(AudioSourceHandle handle) const {
    static_cast<void>(impl_->audio.source(handle));
    return impl_->live_owner(impl_->audio_source_owners.owner(handle));
}

AudioSourceHandle Scene::find_audio_source(EntityHandle entity) const noexcept {
    const EntityComponents* components = impl_->entity_components.find(entity);
    return components != nullptr ? components->audio_source
                                 : AudioSourceHandle{};
}

void Scene::destroy_audio_source(AudioSourceHandle handle) {
    const EntityHandle owner = impl_->audio_source_owners.owner(handle);
    impl_->audio.destroy_source(handle);
    impl_->audio_source_owners.clear(handle);
    if (EntityComponents* components = impl_->entity_components.find(owner);
        components != nullptr && components->audio_source == handle) {
        components->audio_source = {};
    }
    impl_->record_removed(owner, SceneComponentKind::AudioSource, handle);
}

std::span<const AudioSourceHandle> Scene::audio_sources() const noexcept {
    return impl_->audio.sources();
}

AudioListenerHandle Scene::create_audio_listener(EntityHandle entity) {
    static_cast<void>(impl_->entities.at(entity));
    require_unattached(
        impl_->entity_components.at(entity).audio_listener.valid(),
        "Entity already has an audio listener");
    const AudioListenerHandle handle = impl_->audio.create_listener();
    impl_->audio_listener_owners.set(handle, entity);
    impl_->entity_components.at(entity).audio_listener = handle;
    impl_->audio.listener(handle).teleport(entity_global_transform(entity));
    impl_->record_attached(entity, SceneComponentKind::AudioListener, handle);
    return handle;
}

EntityHandle Scene::audio_listener_entity(AudioListenerHandle handle) const {
    static_cast<void>(impl_->audio.listener(handle));
    return impl_->live_owner(impl_->audio_listener_owners.owner(handle));
}

AudioListenerHandle
Scene::find_audio_listener(EntityHandle entity) const noexcept {
    const EntityComponents* components = impl_->entity_components.find(entity);
    return components != nullptr ? components->audio_listener
                                 : AudioListenerHandle{};
}

void Scene::destroy_audio_listener(AudioListenerHandle handle) {
    const EntityHandle owner = impl_->audio_listener_owners.owner(handle);
    impl_->audio.destroy_listener(handle);
    impl_->audio_listener_owners.clear(handle);
    if (EntityComponents* components = impl_->entity_components.find(owner);
        components != nullptr && components->audio_listener == handle) {
        components->audio_listener = {};
    }
    impl_->record_removed(owner, SceneComponentKind::AudioListener, handle);
}

std::span<const AudioListenerHandle> Scene::audio_listeners() const noexcept {
    return impl_->audio.listeners();
}

AudioZoneHandle Scene::create_audio_zone(EntityHandle entity) {
    static_cast<void>(impl_->entities.at(entity));
    require_unattached(impl_->entity_components.at(entity).audio_zone.valid(),
                       "Entity already has an audio zone");
    const AudioZoneHandle handle = impl_->audio.create_zone();
    impl_->audio_zone_owners.set(handle, entity);
    impl_->entity_components.at(entity).audio_zone = handle;
    impl_->audio.zone(handle).set_transform(entity_global_transform(entity));
    impl_->record_attached(entity, SceneComponentKind::AudioZone, handle);
    return handle;
}

EntityHandle Scene::audio_zone_entity(AudioZoneHandle handle) const {
    static_cast<void>(impl_->audio.zone(handle));
    return impl_->live_owner(impl_->audio_zone_owners.owner(handle));
}

AudioZoneHandle Scene::find_audio_zone(EntityHandle entity) const noexcept {
    const EntityComponents* components = impl_->entity_components.find(entity);
    return components != nullptr ? components->audio_zone : AudioZoneHandle{};
}

void Scene::destroy_audio_zone(AudioZoneHandle handle) {
    const EntityHandle owner = impl_->audio_zone_owners.owner(handle);
    impl_->audio.destroy_zone(handle);
    impl_->audio_zone_owners.clear(handle);
    if (EntityComponents* components = impl_->entity_components.find(owner);
        components != nullptr && components->audio_zone == handle) {
        components->audio_zone = {};
    }
    impl_->record_removed(owner, SceneComponentKind::AudioZone, handle);
}

std::span<const AudioZoneHandle> Scene::audio_zones() const noexcept {
    return impl_->audio.zones();
}

AnimationPlayerHandle Scene::create_animation_player(EntityHandle entity) {
    static_cast<void>(impl_->entities.at(entity));
    require_unattached(
        impl_->entity_components.at(entity).animation_player.valid(),
        "Entity already has an animation player");
    const AnimationPlayerHandle handle = impl_->animations.create_player();
    impl_->animation_player_owners.set(handle, entity);
    impl_->entity_components.at(entity).animation_player = handle;
    impl_->record_attached(entity, SceneComponentKind::AnimationPlayer, handle);
    return handle;
}

EntityHandle
Scene::animation_player_entity(AnimationPlayerHandle handle) const {
    static_cast<void>(impl_->animations.player(handle));
    return impl_->live_owner(impl_->animation_player_owners.owner(handle));
}

AnimationPlayerHandle
Scene::find_animation_player(EntityHandle entity) const noexcept {
    const EntityComponents* components = impl_->entity_components.find(entity);
    return components != nullptr ? components->animation_player
                                 : AnimationPlayerHandle{};
}

void Scene::destroy_animation_player(AnimationPlayerHandle handle) {
    const EntityHandle owner = impl_->animation_player_owners.owner(handle);
    impl_->animations.destroy_player(handle);
    impl_->animation_player_owners.clear(handle);
    if (EntityComponents* components = impl_->entity_components.find(owner);
        components != nullptr && components->animation_player == handle) {
        components->animation_player = {};
    }
    impl_->record_removed(owner, SceneComponentKind::AnimationPlayer, handle);
}

std::span<const AnimationPlayerHandle>
Scene::animation_players() const noexcept {
    return impl_->animations.players();
}

AnimationWorld& Scene::animations() noexcept {
    return impl_->animations;
}

const AnimationWorld& Scene::animations() const noexcept {
    return impl_->animations;
}

void Scene::advance_animations(float delta_seconds) {
    VOXEL_PROFILE_ZONE("animations");
    impl_->animation_events.clear();
    impl_->animation_status_events.clear();
    for (const AnimationPlayerHandle handle : impl_->animations.players()) {
        capture_animation_pose(handle);
    }
    impl_->animations.advance(delta_seconds);
    for (const AnimationPlayerHandle handle : impl_->animations.players()) {
        const EntityHandle owner =
            impl_->live_owner(impl_->animation_player_owners.owner(handle));
        if (!owner.valid()) {
            continue;
        }
        impl_->posed.clear();
        for (const AnimationSample& sample :
             impl_->animations.samples(handle)) {
            const EntityHandle target = sample.target.empty()
                                            ? owner
                                            : find_entity(owner, sample.target);
            if (!has_entity(target)) {
                continue;
            }
            if (sample.kind == AnimationTrackKind::Active) {
                set_entity_active(target, sample.flag);
                continue;
            }
            Impl::PosedEntity* found = nullptr;
            for (Impl::PosedEntity& candidate : impl_->posed) {
                if (candidate.entity == target) {
                    found = &candidate;
                    break;
                }
            }
            if (found == nullptr) {
                const Transform pose = entity(target).transform();
                impl_->posed.push_back(Impl::PosedEntity{
                    target, pose.origin, basis_rotation(pose.basis),
                    basis_scale(pose.basis)});
                found = &impl_->posed.back();
            }
            switch (sample.kind) {
            case AnimationTrackKind::Position:
                found->position = sample.vector;
                break;
            case AnimationTrackKind::Rotation:
                found->rotation = sample.rotation;
                break;
            case AnimationTrackKind::Scale:
                found->scale = sample.vector;
                break;
            case AnimationTrackKind::Active:
            case AnimationTrackKind::Event:
                break;
            }
        }
        for (const Impl::PosedEntity& posed : impl_->posed) {
            set_entity_transform(posed.entity,
                                 Transform{basis_from_rotation_scale(
                                               posed.rotation, posed.scale),
                                           posed.position});
        }
        for (const AnimationTrigger& trigger :
             impl_->animations.triggers(handle)) {
            const EntityHandle target =
                trigger.target.empty() ? owner
                                       : find_entity(owner, trigger.target);
            impl_->animation_events.push_back(AnimationEvent{
                owner, has_entity(target) ? target : EntityHandle{},
                trigger.clip, trigger.event, trigger.time});
        }
        for (const AnimationStatusChange& change :
             impl_->animations.status_changes(handle)) {
            impl_->animation_status_events.push_back(
                AnimationStatusEvent{owner, change.clip,
                                     change.status == AnimationStatus::Started
                                         ? AnimationStatusKind::Started
                                         : AnimationStatusKind::Finished});
        }
    }
}

void Scene::capture_animation_pose(AnimationPlayerHandle handle) {
    const AnimationPlayer& player = impl_->animations.player(handle);
    if (!player.capture_pending()) {
        return;
    }
    const EntityHandle owner =
        impl_->live_owner(impl_->animation_player_owners.owner(handle));
    if (!owner.valid() ||
        !impl_->animations.has_clip(player.current_clip_handle())) {
        return;
    }
    const AnimationClipAsset& clip =
        impl_->animations.clip(player.current_clip_handle());
    std::vector<AnimationSample> pose;
    for (const AnimationTrack& track : clip.tracks) {
        if (track.kind == AnimationTrackKind::Event) {
            continue;
        }
        const EntityHandle target =
            track.target.empty() ? owner : find_entity(owner, track.target);
        if (!has_entity(target)) {
            continue;
        }
        const Transform current = entity(target).transform();
        AnimationSample sample;
        sample.target = track.target;
        sample.kind = track.kind;
        switch (track.kind) {
        case AnimationTrackKind::Position:
            sample.vector = current.origin;
            break;
        case AnimationTrackKind::Scale:
            sample.vector = basis_scale(current.basis);
            break;
        case AnimationTrackKind::Rotation:
            sample.rotation = basis_rotation(current.basis);
            break;
        case AnimationTrackKind::Active:
            sample.flag = entity(target).active();
            break;
        case AnimationTrackKind::Event:
            break;
        }
        pose.push_back(std::move(sample));
    }
    impl_->animations.apply_capture(handle, pose);
}

std::span<const AnimationStatusEvent>
Scene::animation_status_events() const noexcept {
    return impl_->animation_status_events;
}

std::span<const AnimationEvent> Scene::animation_events() const noexcept {
    return impl_->animation_events;
}

ParticleEmitterHandle Scene::create_particle_emitter(EntityHandle entity) {
    static_cast<void>(impl_->entities.at(entity));
    require_unattached(
        impl_->entity_components.at(entity).particle_emitter.valid(),
        "Entity already has a particle emitter");
    const ParticleEmitterHandle handle = impl_->particles.create_emitter();
    impl_->particle_emitter_owners.set(handle, entity);
    impl_->entity_components.at(entity).particle_emitter = handle;
    ParticleEmitter& emitter = impl_->particles.emitter(handle);
    emitter.teleport(entity_global_transform(entity));
    emitter.set_suspended(!impl_->entities.at(entity).active_in_hierarchy_);
    impl_->record_attached(entity, SceneComponentKind::ParticleEmitter, handle);
    return handle;
}

EntityHandle
Scene::particle_emitter_entity(ParticleEmitterHandle handle) const {
    static_cast<void>(impl_->particles.emitter(handle));
    return impl_->live_owner(impl_->particle_emitter_owners.owner(handle));
}

ParticleEmitterHandle
Scene::find_particle_emitter(EntityHandle entity) const noexcept {
    const EntityComponents* components = impl_->entity_components.find(entity);
    return components != nullptr ? components->particle_emitter
                                 : ParticleEmitterHandle{};
}

void Scene::destroy_particle_emitter(ParticleEmitterHandle handle) {
    const EntityHandle owner = impl_->particle_emitter_owners.owner(handle);
    impl_->particles.destroy_emitter(handle);
    impl_->particle_emitter_owners.clear(handle);
    if (EntityComponents* components = impl_->entity_components.find(owner);
        components != nullptr && components->particle_emitter == handle) {
        components->particle_emitter = {};
    }
    impl_->record_removed(owner, SceneComponentKind::ParticleEmitter, handle);
}

std::span<const ParticleEmitterHandle>
Scene::particle_emitters() const noexcept {
    return impl_->particles.emitters();
}

ParticleWorld& Scene::particles() noexcept {
    return impl_->particles;
}

const ParticleWorld& Scene::particles() const noexcept {
    return impl_->particles;
}

void Scene::advance_particles(float delta_seconds) {
    VOXEL_PROFILE_ZONE("particles");
    impl_->resolve_transforms();
    GridParticleCollider& collider = impl_->particle_collider;
    collider.clear();
    for (const VoxelGridHandle handle : impl_->grids.handles()) {
        const EntityHandle owner = impl_->grid_owners.owner(handle);
        if (owner.valid() && impl_->entities.contains(owner) &&
            !impl_->entities.at(owner).active_in_hierarchy_) {
            continue;
        }
        collider.add(impl_->grids.at(handle));
    }
    std::vector<ParticleMover>& movers = impl_->particle_movers;
    movers.clear();
    for (const VoxelBodyHandle handle : impl_->voxel_bodies.handles()) {
        const VoxelBodyState& state = impl_->voxel_bodies.at(handle);
        Vec3 linear{};
        Vec3 angular{};
        if (impl_->physics.has_rigid_body(state.rigid)) {
            const RigidBody& body = impl_->physics.rigid_body(state.rigid);
            if (!body.simulated()) {
                continue;
            }
            linear = body.linear_velocity();
            angular = body.angular_velocity();
        } else if (state.kind == VoxelBodyKind::Kinematic &&
                   impl_->physics.has_static_body(state.fixed)) {
            const StaticBody& body = impl_->physics.static_body(state.fixed);
            linear = body.linear_velocity();
            angular = body.angular_velocity();
        }
        if (dot(linear, linear) < particle_mover_rest_speed_squared &&
            dot(angular, angular) < particle_mover_rest_speed_squared) {
            continue;
        }
        const VoxelGrid& grid = impl_->grids.at(state.grid);
        const GridDims dims = grid.dims();
        const float size = VoxelGrid::voxel_size_meters;
        const Vec3 extent{static_cast<float>(dims.x) * size * 0.5F,
                          static_cast<float>(dims.y) * size * 0.5F,
                          static_cast<float>(dims.z) * size * 0.5F};
        const Transform& transform = grid.transform();
        const Vec3 scale = basis_scale(transform.basis);
        movers.push_back(ParticleMover{
            Transform{transform.basis, transform_point(transform, extent)},
            Vec3{extent.x * scale.x, extent.y * scale.y, extent.z * scale.z},
            linear, angular});
    }
    impl_->particles.set_wind(impl_->weather.wind());
    impl_->particles.advance(delta_seconds, &collider, movers);
}

ui::Ui& Scene::ui() noexcept {
    return impl_->interface;
}

const ui::Ui& Scene::ui() const noexcept {
    return impl_->interface;
}

void Scene::attach_ui_control(EntityHandle entity,
                              std::unique_ptr<ui::Control> control) {
    static_cast<void>(impl_->entities.at(entity));
    EntityComponents& components = impl_->entity_components.at(entity);
    require_unattached(components.ui_control != nullptr,
                       "Entity already has a user interface control");
    components.ui_control =
        &impl_->interface.root().add_child(std::move(control));
    impl_->ui_entities.push_back(entity);
}

ui::Control* Scene::find_ui_control(EntityHandle entity) const noexcept {
    const EntityComponents* components = impl_->entity_components.find(entity);
    return components != nullptr ? components->ui_control : nullptr;
}

void Scene::detach_ui_control(EntityHandle entity) {
    EntityComponents* components = impl_->entity_components.find(entity);
    if (components == nullptr || components->ui_control == nullptr) {
        return;
    }
    ui::Control* control = components->ui_control;
    components->ui_control = nullptr;
    std::erase(impl_->ui_entities, entity);
    if (ui::Control* parent = control->parent(); parent != nullptr) {
        static_cast<void>(parent->take_child(*control));
    }
}

void Scene::resolve_ui_hierarchy() {
    for (const EntityHandle entity : impl_->ui_entities) {
        ui::Control* control = find_ui_control(entity);
        if (control == nullptr) {
            continue;
        }
        ui::Control* target = &impl_->interface.root();
        EntityHandle ancestor = impl_->entities.at(entity).parent_;
        while (ancestor.valid()) {
            if (ui::Control* owner = find_ui_control(ancestor);
                owner != nullptr) {
                target = owner;
                break;
            }
            ancestor = impl_->entities.at(ancestor).parent_;
        }
        if (control->parent() == target) {
            continue;
        }
        if (ui::Control* parent = control->parent(); parent != nullptr) {
            target->add_child(parent->take_child(*control));
        }
    }
}

AudioWorld& Scene::audio() noexcept {
    return impl_->audio;
}

const AudioWorld& Scene::audio() const noexcept {
    return impl_->audio;
}

void Scene::configure_audio(const AudioWorldConfig& config) {
    if (!impl_->audio.sources().empty() || !impl_->audio.listeners().empty() ||
        !impl_->audio.zones().empty()) {
        throw std::runtime_error{
            "the audio world cannot be reconfigured once it owns objects"};
    }
    impl_->audio = AudioWorld{config};
}

PhysicsWorld& Scene::physics() noexcept {
    impl_->resolve_transforms();
    return impl_->physics;
}

const PhysicsWorld& Scene::physics() const noexcept {
    impl_->resolve_transforms();
    return impl_->physics;
}

void Scene::step_physics() {
    impl_->resolve_transforms();
    impl_->synchronize_voxel_owners();
    impl_->synchronize_voxel_colliders();
    impl_->physics.step();
    impl_->process_destruction();
    impl_->synchronize_voxel_colliders();
    impl_->apply_body_transforms();
}

std::optional<SceneRayCastHit>
Scene::ray_cast(const RayCastQuery& query) const {
    impl_->resolve_transforms();
    const std::optional<RayCastHit> hit = impl_->physics.ray_cast(query);
    if (!hit.has_value()) {
        return std::nullopt;
    }
    const EntityHandle owner = impl_->live_owner(
        hit->is_static() ? impl_->static_body_owners.owner(hit->static_body)
                         : impl_->rigid_body_owners.owner(hit->rigid_body));
    return SceneRayCastHit{owner, *hit};
}

std::span<const SceneChange> Scene::changes() const noexcept {
    return impl_->changes;
}

std::uint64_t Scene::change_sequence() const noexcept {
    return impl_->change_sequence;
}

Environment& Scene::environment() noexcept {
    return impl_->environment;
}

const Environment& Scene::environment() const noexcept {
    return impl_->environment;
}

Weather& Scene::weather() noexcept {
    return impl_->weather;
}

const Weather& Scene::weather() const noexcept {
    return impl_->weather;
}

WorldVolume& Scene::world_volume() noexcept {
    return impl_->world_volume;
}

const WorldVolume& Scene::world_volume() const noexcept {
    return impl_->world_volume;
}

} // namespace voxel
