#include "core/profiling.hpp"
#include "core/slot_map.hpp"
#include "physics/physics_bridge.hpp"
#include "scene/bodies_bridge.hpp"
#include "scene/entity_world.hpp"
#include "scene/particle_collider.hpp"
#include "scene/scene_components.hpp"
#include "scene/scene_internal.hpp"
#include "voxel/grid_bridge.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstdint>
#include <exception>
#include <limits>
#include <optional>
#include <stdexcept>
#include <string>
#include <string_view>
#include <vector>
#include <voxel/scene.hpp>

namespace voxel {

namespace {

/** Squared speed below which a body no longer moves particles. */
inline constexpr float particle_mover_rest_speed_squared = 0.05F * 0.05F;

/**
 * @brief Returns whether a voxel body kind is simulated as a rigid body.
 * @param kind Body kind.
 */
[[nodiscard]] constexpr bool is_dynamic(VoxelBodyKind kind) noexcept {
    return kind == VoxelBodyKind::Dynamic;
}

} // namespace

/** State of a scene: entities, components, the physics, audio, animation and
 * particle worlds, transform caches and the change log. */
struct Scene::Impl {
    EntityWorld entities;
    ui::Ui interface;
    std::vector<EntityHandle> ui_entities;
    SlotMap<Camera, CameraTag> cameras;
    SlotMap<VoxelGrid, VoxelGridTag> grids;
    SlotMap<DirectionalLight, DirectionalLightTag> directional_lights;
    SlotMap<PointLight, PointLightTag> point_lights;
    SlotMap<SpotLight, SpotLightTag> spot_lights;
    VoxelBodyTable voxel_bodies;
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
    DestructionSettings destruction_settings{};
    DestructionStats destruction_stats{};
    std::vector<VoxelBodySplit> voxel_body_splits;
    std::vector<VoxelBreak> voxel_breaks;
    std::vector<GridDamage> damages;
    std::optional<GridFracture> fracture;
    std::vector<GridFailedCell> failed_cells;
    std::exception_ptr failure;
    SceneComponents component_table;
    std::vector<RigidBodyHandle> ordered_rigid;
    TransformStats transform_stats{};
    bool interpolation_enabled{true};
    bool interpolation_applied{};
    ComponentOwners<CameraTag> camera_owners{component_table,
                                             ComponentSlot::Camera};
    ComponentOwners<VoxelGridTag> grid_owners{component_table,
                                              ComponentSlot::VoxelGrid};
    ComponentOwners<VoxelBodyTag> voxel_body_owners{component_table,
                                                    ComponentSlot::VoxelBody};
    ComponentOwners<DirectionalLightTag> directional_light_owners{
        component_table, ComponentSlot::DirectionalLight};
    ComponentOwners<PointLightTag> point_light_owners{
        component_table, ComponentSlot::PointLight};
    ComponentOwners<SpotLightTag> spot_light_owners{component_table,
                                                    ComponentSlot::SpotLight};
    ComponentOwners<RigidBodyTag> rigid_body_owners{component_table,
                                                    ComponentSlot::RigidBody};
    ComponentOwners<StaticBodyTag> static_body_owners{
        component_table, ComponentSlot::StaticBody};
    ComponentOwners<AudioSourceTag> audio_source_owners{
        component_table, ComponentSlot::AudioSource};
    ComponentOwners<AnimationPlayerTag> animation_player_owners{
        component_table, ComponentSlot::AnimationPlayer};
    ComponentOwners<ParticleEmitterTag> particle_emitter_owners{
        component_table, ComponentSlot::ParticleEmitter};
    ComponentOwners<AudioListenerTag> audio_listener_owners{
        component_table, ComponentSlot::AudioListener};
    ComponentOwners<AudioZoneTag> audio_zone_owners{component_table,
                                                    ComponentSlot::AudioZone};
    CameraHandle current_camera{};
    Environment environment{};
    Weather weather{};
    WorldVolume world_volume{};

    /**
     * @brief Takes a physics step. The Rust voxel body table synchronises the
     * bodies, steps the world, processes destruction and applies the poses,
     * asking this state to perform each step that touches its objects.
     * @throws The exception a step of the scene threw.
     */
    void step_bodies();
    /**
     * @brief Performs one op the Rust physics step asks for.
     * @param op Op to perform.
     * @param io What Rust and the host pass each other.
     */
    void perform_body_op(VoxelBodyOp op, VoxelBodyIo& io);
    /**
     * @brief Returns the fracture the last analysis kept.
     * @throws std::logic_error When none is kept.
     */
    [[nodiscard]] GridFracture& kept_fracture() {
        if (!fracture.has_value()) {
            throw std::logic_error{"no fracture is kept"};
        }
        return *fracture;
    }
    /**
     * @brief Performs an op for the Rust physics step, keeping any exception it
     * throws.
     * @param user The scene state, as the host's user pointer.
     * @param op Op to perform.
     * @param io What Rust and the host pass each other.
     * @return Zero, or one when the op threw.
     */
    static int body_thunk(void* user, std::uint32_t op,
                          VoxelBodyIo* io) noexcept;
    /** @brief Copies the counters and breaks of the latest destruction pass
     * out of the Rust table. */
    void refresh_destruction_outcome();
    /**
     * @brief Copies simulated rigid body poses into their owning entities and
     * records them for interpolation. Bodies without an entity write to their
     * grid directly.
     */
    void apply_body_transforms();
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
     * @brief Applies and records the changes of activity in the hierarchy that
     * the entity world made since they were last applied.
     */
    void apply_activity_changes();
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

    /**
     * @brief Appends a numbered entry to the change log.
     * @param kind What changed.
     * @param entity Entity concerned.
     * @param related Second entity concerned, if any.
     * @param component Component concerned, if any.
     */
    void record(SceneChangeKind kind, EntityHandle entity, EntityHandle related,
                SceneComponentRef component) const {
        component_table.record(kind, entity, related, component);
    }

    /**
     * @brief Logs the creation of an entity.
     * @param entity Entity created.
     */
    void record_created(EntityHandle entity) const {
        record(SceneChangeKind::EntityCreated, entity, {}, {});
    }

    /**
     * @brief Logs the destruction of an entity.
     * @param entity Entity destroyed.
     */
    void record_destroyed(EntityHandle entity) const {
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
void require_free_physics_body(const ComponentSet& components) {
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
void require_free_voxel_grid(const ComponentSet& components) {
    require_unattached(components.voxel_body.valid(),
                       "Entity already has a voxel body");
    require_unattached(components.voxel_grid.valid(),
                       "Entity already has a voxel grid");
}

/**
 * @brief Creates an entity and registers it in the component table and change
 * log.
 * @param impl Scene state.
 * @param config Configuration of the entity.
 * @return Handle of the new entity.
 */
[[nodiscard]] EntityHandle emplace_entity(auto& impl, EntityConfig config) {
    const EntityHandle handle = impl.entities.create(std::move(config));
    impl.component_table.add(handle);
    impl.record_created(handle);
    return handle;
}

/**
 * @brief Clears the voxel body, grid, rigid body and static body handles of a
 * component set.
 * @param components Component set to clear.
 */
void detach_voxel_body(const ComponentSet& components) noexcept {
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
void attach_body_slot(const ComponentSet& components, const auto& state) {
    if (state.rigid.valid()) {
        components.rigid_body = state.rigid;
        components.static_body = {};
    } else {
        components.static_body = state.fixed;
        components.rigid_body = {};
    }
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
    if (auto components = impl.component_table.find(owner);
        components != nullptr) {
        attach_body_slot(*components, state);
    }
    impl.refresh_component_active(owner);
    state.collider_version = 0;
}

/** What a piece of a fracture is made into a body from. */
struct PieceRequest {
    EntityHandle source{};
    FractureGroup group{};
    std::uint32_t index{};
    VoxelBodyKind kind{};
    std::int32_t anchor_below{};
    Transform transform{};
    MotionState motion{};
    VoxelBodyHandle handle{};
    std::uint64_t created_step{};
};

/**
 * @brief Creates the grid, physics body and entity of a connected group of
 * cells split off a source body, and registers them under a body handle the
 * table already issued. The piece inherits the source entity's groups and
 * activity.
 * @param impl Scene state.
 * @param fracture Fracture that found the group.
 * @param request The group, its kind, pose and velocities, and its handle.
 * @return The state of the new voxel body and the entity that owns it.
 */
[[nodiscard]] std::pair<VoxelBodyState, EntityHandle>
create_piece(auto& impl, GridFracture& fracture, const PieceRequest& request) {
    const Transform& transform = request.transform;
    const VoxelGridHandle grid = impl.grids.emplace(
        fracture.take_piece(request.group, request.index, transform));
    VoxelBodyState state{};
    state.grid = grid;
    state.kind = request.kind;
    state.anchor_below = request.anchor_below;
    state.created_step = request.created_step;
    if (is_dynamic(request.kind)) {
        state.rigid = impl.physics.create_rigid_body();
        RigidBody& body = impl.physics.rigid_body(state.rigid);
        body.set_transform(transform);
        body.set_linear_velocity(request.motion.linear);
        body.set_angular_velocity(request.motion.angular);
        body.set_voxel_grid(grid);
    } else {
        state.fixed = impl.physics.create_static_body();
        StaticBody& fixed = impl.physics.static_body(state.fixed);
        fixed.set_transform(transform);
        fixed.set_kinematic(request.kind == VoxelBodyKind::Kinematic);
    }
    const EntityHandle entity = emplace_entity(
        impl, EntityConfig{"VoxelPiece" +
                               std::to_string(impl.component_table.next_name()),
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
    impl.voxel_body_owners.set(request.handle, entity);
    impl.record_attached(entity, SceneComponentKind::VoxelBody, request.handle);
    const auto components = impl.component_table.at(entity);
    components.voxel_body = request.handle;
    components.voxel_grid = grid;
    attach_body_slot(components, state);
    impl.inherit_entity_state(request.source, entity);
    return {state, entity};
}

} // namespace

void Scene::Impl::apply_active(EntityHandle entity, bool active_in_hierarchy) {
    const auto components = component_table.find(entity);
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

void Scene::Impl::apply_activity_changes() {
    for (const ActivityChange& change : entities.take_activity_changes()) {
        apply_active(change.entity, change.active);
        record(SceneChangeKind::EntityActiveChanged, change.entity, {}, {});
    }
}

void Scene::Impl::refresh_component_active(EntityHandle entity) {
    if (entities.contains(entity)) {
        apply_active(entity, entities.at(entity).active_in_hierarchy_);
    }
}

void Scene::Impl::inherit_entity_state(EntityHandle source,
                                       EntityHandle target) {
    entities.inherit_state(source, target);
    apply_activity_changes();
}

std::span<const RigidBodyHandle> Scene::Impl::ordered_rigid_bodies() {
    const std::span<const RigidBodyHandle> handles = physics.rigid_bodies();
    ordered_rigid.assign(handles.begin(), handles.end());
    std::ranges::sort(ordered_rigid, {}, &RigidBodyHandle::index);
    return ordered_rigid;
}

void Scene::Impl::synchronize_consumers(EntityHandle entity,
                                        const Transform& global,
                                        bool physics_bodies) noexcept {
    const auto components = component_table.find(entity);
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

void Scene::Impl::resolve_transforms() noexcept {
    const std::span<const ResolvedTransform> resolved =
        entities.resolve_transforms();
    if (resolved.empty()) {
        return;
    }
    VOXEL_PROFILE_ZONE("resolve transforms");
    for (const ResolvedTransform& item : resolved) {
        synchronize_consumers(item.entity, item.global, true);
    }
}

void Scene::Impl::publish_transform_stats() noexcept {
    const TransformWork work = entities.take_transform_work();
    transform_stats.dirty = static_cast<std::size_t>(work.dirty);
    transform_stats.invalidated = work.invalidated;
    transform_stats.resolved = work.resolved;
    transform_stats.synchronized = work.synchronized;
}

void Scene::Impl::write_render_subtree(EntityHandle entity,
                                       const Transform& global) noexcept {
    for (const ResolvedTransform& item :
         entities.render_subtree(entity, global)) {
        synchronize_consumers(item.entity, item.global, false);
    }
}

void Scene::Impl::restore_render_transforms() {
    for (const RigidBodyHandle handle : ordered_rigid_bodies()) {
        const EntityHandle owner = rigid_body_owners.owner(handle);
        if (entities.contains(owner)) {
            write_render_subtree(owner, entities.resolve_global(owner));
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
        const std::optional<Transform> pose =
            component_table.interpolated_pose(handle, fraction);
        if (!pose.has_value()) {
            continue;
        }
        const Transform global = *pose;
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
        component_table.record_pose(handle,
                                    Pose{body.position(), body.rotation()});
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
        for (const ResolvedTransform& item :
             entities.apply_body_pose(owner, global)) {
            synchronize_consumers(item.entity, item.global, false);
        }
    }
}

namespace {

/**
 * @brief Reads a handle from the pair of integers the Rust side writes.
 * @param raw Index and generation.
 */
template <class Handle>
[[nodiscard]] Handle handle_from(const std::uint32_t (&raw)[2]) noexcept {
    return Handle{raw[0], raw[1]};
}

/**
 * @brief Writes a handle as the pair of integers the Rust side reads.
 * @param raw Receives the index and generation.
 * @param handle Handle to write.
 */
template <class Handle>
void handle_to(std::uint32_t (&raw)[2], Handle handle) noexcept {
    raw[0] = handle.index;
    raw[1] = handle.generation;
}

/**
 * @brief Replaces the shapes of a physics body with boxes.
 * @param body Rigid or static body that receives the boxes.
 * @param boxes Boxes to add.
 */
template <class Body>
void replace_boxes(Body& body, std::span<const VoxelBodyCollider> boxes) {
    body.clear_shapes();
    for (const VoxelBodyCollider& box : boxes) {
        body.add_box(
            BoxShape{box.half_extents, Transform{{}, box.center},
                     PhysicsMaterial{box.density, box.friction, box.restitution,
                                     box.rolling_resistance}});
    }
}

} // namespace

void Scene::Impl::perform_body_op(VoxelBodyOp op, VoxelBodyIo& io) {
    const auto body_handle = [&io] {
        return handle_from<VoxelBodyHandle>(io.handle);
    };
    const auto grid_handle = [&io] {
        return handle_from<VoxelGridHandle>(io.handle);
    };
    const auto entity_handle = [&io] {
        return handle_from<EntityHandle>(io.entity);
    };
    switch (op) {
    case VoxelBodyOp::resolve_transforms:
        resolve_transforms();
        break;
    case VoxelBodyOp::step_physics:
        physics.step();
        break;
    case VoxelBodyOp::apply_body_transforms:
        apply_body_transforms();
        break;
    case VoxelBodyOp::sync_owner: {
        const VoxelBodyHandle handle = body_handle();
        const VoxelBodyState state = to_state(io.body);
        const EntityHandle owner = voxel_body_owners.owner(handle);
        if (state.rigid.valid()) {
            rigid_body_owners.set(state.rigid, owner);
        }
        if (state.fixed.valid()) {
            static_body_owners.set(state.fixed, owner);
        }
        if (auto components = component_table.find(owner);
            components != nullptr) {
            components->voxel_body = handle;
            components->voxel_grid = state.grid;
            attach_body_slot(*components, state);
        }
        break;
    }
    case VoxelBodyOp::grid_view: {
        const VoxelGrid* grid = grids.find(grid_handle());
        io.flag = grid != nullptr ? 1U : 0U;
        if (grid != nullptr) {
            const std::span<const MaterialId> cells = grid->materials();
            const std::span<const Material> palette = grid->palette();
            io.grid =
                VoxelBodyGrid{grid->dims(), grid->version(), cells.data(),
                              cells.size(), palette.data(),  palette.size()};
        }
        break;
    }
    case VoxelBodyOp::set_colliders: {
        const VoxelBodyState state = to_state(io.body);
        const std::span<const VoxelBodyCollider> boxes{
            static_cast<const VoxelBodyCollider*>(io.items), io.item_count};
        if (is_dynamic(state.kind)) {
            replace_boxes(physics.rigid_body(state.rigid), boxes);
        } else {
            replace_boxes(physics.static_body(state.fixed), boxes);
        }
        break;
    }
    case VoxelBodyOp::settings:
        io.flag = destruction_settings.enabled ? 1U : 0U;
        io.settings[0] = destruction_settings.minimum_impact_speed;
        io.settings[1] = destruction_settings.stress_falloff_radius;
        io.settings[2] = destruction_settings.maximum_damage_radius;
        break;
    case VoxelBodyOp::impacts: {
        const std::span<const ImpactSample> impacts =
            PhysicsWorldInternal::impacts(physics);
        io.items = impacts.data();
        io.item_count = impacts.size();
        break;
    }
    case VoxelBodyOp::fixed_step:
        io.seconds = physics.settings().fixed_step_seconds;
        break;
    case VoxelBodyOp::pose: {
        const VoxelBodyState state = to_state(io.body);
        io.transform = state_transform(*this, state);
        io.motion[0] = Vec3{};
        io.motion[1] = Vec3{};
        if (is_dynamic(state.kind)) {
            const RigidBody& body = physics.rigid_body(state.rigid);
            io.motion[0] = body.linear_velocity();
            io.motion[1] = body.angular_velocity();
        } else if (state.kind == VoxelBodyKind::Kinematic) {
            const StaticBody& body = physics.static_body(state.fixed);
            io.motion[0] = body.linear_velocity();
            io.motion[1] = body.angular_velocity();
        }
        break;
    }
    case VoxelBodyOp::begin_pass:
        voxel_body_splits.clear();
        damages.clear();
        fracture.reset();
        break;
    case VoxelBodyOp::end_pass:
        damages.clear();
        fracture.reset();
        break;
    case VoxelBodyOp::add_damage: {
        const VoxelGrid& source = grids.at(grid_handle());
        if (io.slot == damages.size()) {
            damages.emplace_back(source);
        }
        damages[io.slot].add_impact(
            source, io.transform, io.point, io.impulse,
            GridImpactParams{io.params[0], io.params[1], io.params[2]});
        break;
    }
    case VoxelBodyOp::analyze: {
        fracture =
            GridFracture::analyze(grids.at(grid_handle()), damages[io.slot],
                                  io.anchor_below, io.flag != 0U);
        io.flag = fracture.has_value() ? 1U : 0U;
        if (fracture.has_value()) {
            io.summary = fracture->summary();
        }
        break;
    }
    case VoxelBodyOp::failed_cells:
        failed_cells = kept_fracture().failed_cells();
        io.items = failed_cells.data();
        io.item_count = failed_cells.size();
        break;
    case VoxelBodyOp::component:
        io.component = kept_fracture().component(
            static_cast<FractureGroup>(io.group), io.index);
        break;
    case VoxelBodyOp::end_fracture:
        fracture.reset();
        break;
    case VoxelBodyOp::owner:
        handle_to(io.entity, voxel_body_owners.owner(body_handle()));
        break;
    case VoxelBodyOp::retain:
        kept_fracture().retain_in(grids.at(grid_handle()));
        break;
    case VoxelBodyOp::change_kind: {
        VoxelBodyState state = to_state(io.body);
        set_state_kind(*this, state, entity_handle(),
                       static_cast<VoxelBodyKind>(io.kind), io.transform,
                       MotionState{io.motion[0], io.motion[1]});
        handle_to(io.parts[0], state.rigid);
        handle_to(io.parts[1], state.fixed);
        break;
    }
    case VoxelBodyOp::destroy_body: {
        const VoxelBodyState removed = to_state(io.body);
        const VoxelBodyHandle handle = body_handle();
        const EntityHandle owner = entity_handle();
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
        voxel_body_owners.clear(handle);
        if (auto components = component_table.find(owner);
            components != nullptr) {
            detach_voxel_body(*components);
        }
        remove_voxel_body_components(owner, removed, handle);
        break;
    }
    case VoxelBodyOp::create_piece: {
        const auto [state, entity] = create_piece(
            *this, kept_fracture(),
            PieceRequest{entity_handle(), static_cast<FractureGroup>(io.group),
                         io.index, static_cast<VoxelBodyKind>(io.kind),
                         io.anchor_below, io.transform,
                         MotionState{io.motion[0], io.motion[1]}, body_handle(),
                         io.created_step});
        handle_to(io.parts[0], state.rigid);
        handle_to(io.parts[1], state.fixed);
        handle_to(io.parts[2], state.grid);
        handle_to(io.parts[3], entity);
        break;
    }
    case VoxelBodyOp::split:
        push_split(VoxelBodySplit{handle_from<EntityHandle>(io.split[0]),
                                  handle_from<EntityHandle>(io.split[1]),
                                  handle_from<VoxelBodyHandle>(io.split[2]),
                                  io.retained != 0U});
        break;
    }
}

int Scene::Impl::body_thunk(void* user, std::uint32_t op,
                            VoxelBodyIo* io) noexcept {
    auto& self = *static_cast<Impl*>(user);
    try {
        self.perform_body_op(static_cast<VoxelBodyOp>(op), *io);
        return 0;
    } catch (...) {
        self.failure = std::current_exception();
    }
    return 1;
}

void Scene::Impl::refresh_destruction_outcome() {
    VoxelBodyStats stats{};
    voxel_bodies_stats(voxel_bodies.token(), &stats);
    destruction_stats = DestructionStats{stats.impacts, stats.failed_voxels,
                                         stats.bodies_created};
    voxel_breaks.resize(voxel_bodies_breaks(voxel_bodies.token(), nullptr, 0));
    voxel_bodies_breaks(voxel_bodies.token(), voxel_breaks.data(),
                        voxel_breaks.size());
}

void Scene::Impl::step_bodies() {
    const VoxelBodyHost host{this, &Impl::body_thunk};
    const int status = voxel_bodies_step(voxel_bodies.token(), &host);
    refresh_destruction_outcome();
    if (status == 0) {
        return;
    }
    if (failure != nullptr) {
        std::rethrow_exception(std::exchange(failure, nullptr));
    }
    throw std::runtime_error{"the physics step failed"};
}

std::uint64_t entity_world_token(const Scene& scene) noexcept {
    return scene.impl_->entities.token();
}

Scene::Scene() : impl_{std::make_unique<Impl>()} {}

Scene::~Scene() = default;

Scene::Scene(Scene&&) noexcept = default;

Scene& Scene::operator=(Scene&&) noexcept = default;

EntityHandle Scene::create_entity(EntityConfig config) {
    const EntityHandle handle = emplace_entity(*impl_, std::move(config));
    impl_->apply_activity_changes();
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
    return impl_->entities.global_transform(handle);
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

void Scene::set_entity_name(EntityHandle handle, const std::string& name) {
    impl_->entities.set_name(handle, name);
}

void Scene::set_entity_transform(EntityHandle handle,
                                 const Transform& transform) {
    impl_->entities.set_transform(handle, transform);
}

void Scene::set_entity_global_transform(EntityHandle handle,
                                        const Transform& transform) {
    impl_->entities.set_global_transform(handle, transform);
}

void Scene::reparent_entity(EntityHandle handle, EntityHandle parent,
                            bool keep_global) {
    impl_->entities.reparent(handle, parent, keep_global);
    impl_->apply_activity_changes();
}

void Scene::set_entity_active(EntityHandle handle, bool active) {
    impl_->entities.set_active(handle, active);
    impl_->apply_activity_changes();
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
    impl_->entities.join_group(handle, group);
}

void Scene::remove_entity_from_group(EntityHandle handle,
                                     std::string_view group) {
    impl_->entities.leave_group(handle, group);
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
    return impl_->entities.group_entities(group);
}

std::span<const std::string> Scene::group_names() const noexcept {
    return impl_->entities.group_names();
}

EntityHandle Scene::find_entity(EntityHandle root,
                                std::string_view path) const {
    return impl_->entities.find_path(root, path);
}

void Scene::destroy_entity(EntityHandle handle) {
    const auto children = impl_->entities.at(handle).children_;
    for (const EntityHandle child : children) {
        destroy_entity(child);
    }
    const auto components = impl_->component_table.at(handle);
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
    if (components.ui_node()) {
        detach_ui_node(handle);
    }
    impl_->component_table.remove(handle);
    impl_->entities.remove(handle);
    impl_->record_destroyed(handle);
}

void Scene::queue_destroy_entity(EntityHandle handle) {
    if (impl_->entities.queue_destroy(handle)) {
        impl_->record(SceneChangeKind::EntityDestroyQueued, handle, {}, {});
    }
}

bool Scene::is_destroy_queued(EntityHandle handle) const noexcept {
    return impl_->entities.is_destroy_queued(handle);
}

std::span<const EntityHandle> Scene::queued_destroy_entities() const noexcept {
    return impl_->entities.destroy_queue();
}

void Scene::flush_destroy_queue() {
    VOXEL_PROFILE_ZONE("flush destroy queue");
    impl_->component_table.clear_changes();
    for (const EntityHandle handle : impl_->entities.take_destroy_queue()) {
        if (impl_->entities.contains(handle)) {
            destroy_entity(handle);
        }
    }
}

CameraHandle Scene::create_camera() {
    return create_camera(create_entity(EntityConfig{
        "Camera" + std::to_string(impl_->component_table.next_name())}));
}

CameraHandle Scene::create_camera(EntityHandle entity) {
    static_cast<void>(impl_->entities.at(entity));
    require_unattached(impl_->component_table.at(entity).camera.valid(),
                       "Entity already has a camera");
    const CameraHandle handle = impl_->cameras.emplace();
    impl_->camera_owners.set(handle, entity);
    impl_->component_table.at(entity).camera = handle;
    impl_->cameras.at(handle).set_transform(entity_global_transform(entity));
    impl_->record_attached(entity, SceneComponentKind::Camera, handle);
    return handle;
}

EntityHandle Scene::camera_entity(CameraHandle handle) const {
    static_cast<void>(impl_->cameras.at(handle));
    return impl_->live_owner(impl_->camera_owners.owner(handle));
}

CameraHandle Scene::find_camera(EntityHandle entity) const noexcept {
    const auto components = impl_->component_table.find(entity);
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
    if (auto components = impl_->component_table.find(owner);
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
        create_entity(EntityConfig{
            "VoxelGrid" + std::to_string(impl_->component_table.next_name()),
            Transform{{}, origin}}),
        dims);
}

VoxelGridHandle Scene::create_voxel_grid(EntityHandle entity, GridDims dims) {
    static_cast<void>(impl_->entities.at(entity));
    require_free_voxel_grid(impl_->component_table.at(entity));
    const VoxelGridHandle handle = impl_->grids.emplace(dims);
    impl_->grid_owners.set(handle, entity);
    impl_->component_table.at(entity).voxel_grid = handle;
    impl_->grids.at(handle).set_transform(entity_global_transform(entity));
    impl_->record_attached(entity, SceneComponentKind::VoxelGrid, handle);
    return handle;
}

EntityHandle Scene::voxel_grid_entity(VoxelGridHandle handle) const {
    static_cast<void>(impl_->grids.at(handle));
    return impl_->live_owner(impl_->grid_owners.owner(handle));
}

VoxelGridHandle Scene::find_voxel_grid(EntityHandle entity) const noexcept {
    const auto components = impl_->component_table.find(entity);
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
    if (const auto components = impl_->component_table.find(owner);
        components != nullptr && components->voxel_body.valid() &&
        impl_->voxel_bodies.at(components->voxel_body).grid == handle) {
        destroy_voxel_body(components->voxel_body);
        return;
    }
    impl_->grids.erase(handle);
    impl_->grid_owners.clear(handle);
    if (auto components = impl_->component_table.find(owner);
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
    const EntityHandle owner = create_entity(EntityConfig{
        "VoxelBody" + std::to_string(impl_->component_table.next_name()),
        config.transform});
    return create_voxel_body(owner, config);
}

VoxelBodyHandle Scene::create_voxel_body(EntityHandle entity,
                                         const VoxelBodyConfig& config) {
    static_cast<void>(impl_->entities.at(entity));
    const auto existing = impl_->component_table.at(entity);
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
    state.created_step = impl_->voxel_bodies.physics_step();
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
    const VoxelBodyHandle handle = impl_->voxel_bodies.insert(state);
    impl_->voxel_body_owners.set(handle, entity);
    impl_->record_attached(entity, SceneComponentKind::VoxelBody, handle);
    const auto components = impl_->component_table.at(entity);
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
    const auto components = impl_->component_table.find(entity);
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
    if (auto components = impl_->component_table.find(owner);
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
    return create_directional_light(create_entity(
        EntityConfig{"DirectionalLight" +
                     std::to_string(impl_->component_table.next_name())}));
}

DirectionalLightHandle Scene::create_directional_light(EntityHandle entity) {
    static_cast<void>(impl_->entities.at(entity));
    require_unattached(
        impl_->component_table.at(entity).directional_light.valid(),
        "Entity already has a directional light");
    const DirectionalLightHandle handle = impl_->directional_lights.emplace();
    impl_->directional_light_owners.set(handle, entity);
    impl_->component_table.at(entity).directional_light = handle;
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
    const auto components = impl_->component_table.find(entity);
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
    if (auto components = impl_->component_table.find(owner);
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
    return create_point_light(create_entity(EntityConfig{
        "PointLight" + std::to_string(impl_->component_table.next_name())}));
}

PointLightHandle Scene::create_point_light(EntityHandle entity) {
    static_cast<void>(impl_->entities.at(entity));
    require_unattached(impl_->component_table.at(entity).point_light.valid(),
                       "Entity already has a point light");
    const PointLightHandle handle = impl_->point_lights.emplace();
    impl_->point_light_owners.set(handle, entity);
    impl_->component_table.at(entity).point_light = handle;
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
    const auto components = impl_->component_table.find(entity);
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
    if (auto components = impl_->component_table.find(owner);
        components != nullptr && components->point_light == handle) {
        components->point_light = {};
    }
    impl_->record_removed(owner, SceneComponentKind::PointLight, handle);
}

std::span<const PointLightHandle> Scene::point_lights() const noexcept {
    return impl_->point_lights.handles();
}

SpotLightHandle Scene::create_spot_light() {
    return create_spot_light(create_entity(EntityConfig{
        "SpotLight" + std::to_string(impl_->component_table.next_name())}));
}

SpotLightHandle Scene::create_spot_light(EntityHandle entity) {
    static_cast<void>(impl_->entities.at(entity));
    require_unattached(impl_->component_table.at(entity).spot_light.valid(),
                       "Entity already has a spot light");
    const SpotLightHandle handle = impl_->spot_lights.emplace();
    impl_->spot_light_owners.set(handle, entity);
    impl_->component_table.at(entity).spot_light = handle;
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
    const auto components = impl_->component_table.find(entity);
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
    if (auto components = impl_->component_table.find(owner);
        components != nullptr && components->spot_light == handle) {
        components->spot_light = {};
    }
    impl_->record_removed(owner, SceneComponentKind::SpotLight, handle);
}

std::span<const SpotLightHandle> Scene::spot_lights() const noexcept {
    return impl_->spot_lights.handles();
}

RigidBodyHandle Scene::create_rigid_body() {
    return create_rigid_body(create_entity(EntityConfig{
        "RigidBody" + std::to_string(impl_->component_table.next_name())}));
}

RigidBodyHandle Scene::create_rigid_body(EntityHandle entity) {
    static_cast<void>(impl_->entities.at(entity));
    require_free_physics_body(impl_->component_table.at(entity));
    const RigidBodyHandle handle = impl_->physics.create_rigid_body();
    impl_->rigid_body_owners.set(handle, entity);
    impl_->component_table.at(entity).rigid_body = handle;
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
    const auto components = impl_->component_table.find(entity);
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
    impl_->component_table.clear_pose(handle);
    const EntityHandle owner = impl_->rigid_body_owners.owner(handle);
    if (const auto components = impl_->component_table.find(owner);
        components != nullptr && components->voxel_body.valid() &&
        impl_->voxel_bodies.at(components->voxel_body).rigid == handle) {
        destroy_voxel_body(components->voxel_body);
        return;
    }
    impl_->physics.destroy_rigid_body(handle);
    impl_->rigid_body_owners.clear(handle);
    if (auto components = impl_->component_table.find(owner);
        components != nullptr && components->rigid_body == handle) {
        components->rigid_body = {};
    }
    impl_->record_removed(owner, SceneComponentKind::RigidBody, handle);
}

std::span<const RigidBodyHandle> Scene::rigid_bodies() const noexcept {
    return impl_->physics.rigid_bodies();
}

StaticBodyHandle Scene::create_static_body() {
    return create_static_body(create_entity(EntityConfig{
        "StaticBody" + std::to_string(impl_->component_table.next_name())}));
}

StaticBodyHandle Scene::create_static_body(EntityHandle entity) {
    static_cast<void>(impl_->entities.at(entity));
    require_free_physics_body(impl_->component_table.at(entity));
    const StaticBodyHandle handle = impl_->physics.create_static_body();
    impl_->static_body_owners.set(handle, entity);
    impl_->component_table.at(entity).static_body = handle;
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
    const auto components = impl_->component_table.find(entity);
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
    if (const auto components = impl_->component_table.find(owner);
        components != nullptr && components->voxel_body.valid() &&
        impl_->voxel_bodies.at(components->voxel_body).fixed == handle) {
        destroy_voxel_body(components->voxel_body);
        return;
    }
    impl_->physics.destroy_static_body(handle);
    impl_->static_body_owners.clear(handle);
    if (auto components = impl_->component_table.find(owner);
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
    require_unattached(impl_->component_table.at(entity).audio_source.valid(),
                       "Entity already has an audio source");
    const AudioSourceHandle handle = impl_->audio.create_source();
    impl_->audio_source_owners.set(handle, entity);
    impl_->component_table.at(entity).audio_source = handle;
    impl_->audio.source(handle).teleport(entity_global_transform(entity));
    impl_->record_attached(entity, SceneComponentKind::AudioSource, handle);
    return handle;
}

EntityHandle Scene::audio_source_entity(AudioSourceHandle handle) const {
    static_cast<void>(impl_->audio.source(handle));
    return impl_->live_owner(impl_->audio_source_owners.owner(handle));
}

AudioSourceHandle Scene::find_audio_source(EntityHandle entity) const noexcept {
    const auto components = impl_->component_table.find(entity);
    return components != nullptr ? components->audio_source
                                 : AudioSourceHandle{};
}

void Scene::destroy_audio_source(AudioSourceHandle handle) {
    const EntityHandle owner = impl_->audio_source_owners.owner(handle);
    impl_->audio.destroy_source(handle);
    impl_->audio_source_owners.clear(handle);
    if (auto components = impl_->component_table.find(owner);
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
    require_unattached(impl_->component_table.at(entity).audio_listener.valid(),
                       "Entity already has an audio listener");
    const AudioListenerHandle handle = impl_->audio.create_listener();
    impl_->audio_listener_owners.set(handle, entity);
    impl_->component_table.at(entity).audio_listener = handle;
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
    const auto components = impl_->component_table.find(entity);
    return components != nullptr ? components->audio_listener
                                 : AudioListenerHandle{};
}

void Scene::destroy_audio_listener(AudioListenerHandle handle) {
    const EntityHandle owner = impl_->audio_listener_owners.owner(handle);
    impl_->audio.destroy_listener(handle);
    impl_->audio_listener_owners.clear(handle);
    if (auto components = impl_->component_table.find(owner);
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
    require_unattached(impl_->component_table.at(entity).audio_zone.valid(),
                       "Entity already has an audio zone");
    const AudioZoneHandle handle = impl_->audio.create_zone();
    impl_->audio_zone_owners.set(handle, entity);
    impl_->component_table.at(entity).audio_zone = handle;
    impl_->audio.zone(handle).set_transform(entity_global_transform(entity));
    impl_->record_attached(entity, SceneComponentKind::AudioZone, handle);
    return handle;
}

EntityHandle Scene::audio_zone_entity(AudioZoneHandle handle) const {
    static_cast<void>(impl_->audio.zone(handle));
    return impl_->live_owner(impl_->audio_zone_owners.owner(handle));
}

AudioZoneHandle Scene::find_audio_zone(EntityHandle entity) const noexcept {
    const auto components = impl_->component_table.find(entity);
    return components != nullptr ? components->audio_zone : AudioZoneHandle{};
}

void Scene::destroy_audio_zone(AudioZoneHandle handle) {
    const EntityHandle owner = impl_->audio_zone_owners.owner(handle);
    impl_->audio.destroy_zone(handle);
    impl_->audio_zone_owners.clear(handle);
    if (auto components = impl_->component_table.find(owner);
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
        impl_->component_table.at(entity).animation_player.valid(),
        "Entity already has an animation player");
    const AnimationPlayerHandle handle = impl_->animations.create_player();
    impl_->animation_player_owners.set(handle, entity);
    impl_->component_table.at(entity).animation_player = handle;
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
    const auto components = impl_->component_table.find(entity);
    return components != nullptr ? components->animation_player
                                 : AnimationPlayerHandle{};
}

void Scene::destroy_animation_player(AnimationPlayerHandle handle) {
    const EntityHandle owner = impl_->animation_player_owners.owner(handle);
    impl_->animations.destroy_player(handle);
    impl_->animation_player_owners.clear(handle);
    if (auto components = impl_->component_table.find(owner);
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
        impl_->component_table.at(entity).particle_emitter.valid(),
        "Entity already has a particle emitter");
    const ParticleEmitterHandle handle = impl_->particles.create_emitter();
    impl_->particle_emitter_owners.set(handle, entity);
    impl_->component_table.at(entity).particle_emitter = handle;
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
    const auto components = impl_->component_table.find(entity);
    return components != nullptr ? components->particle_emitter
                                 : ParticleEmitterHandle{};
}

void Scene::destroy_particle_emitter(ParticleEmitterHandle handle) {
    const EntityHandle owner = impl_->particle_emitter_owners.owner(handle);
    impl_->particles.destroy_emitter(handle);
    impl_->particle_emitter_owners.clear(handle);
    if (auto components = impl_->component_table.find(owner);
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

ui::Node Scene::attach_ui_node(EntityHandle entity,
                               std::string_view component) {
    static_cast<void>(impl_->entities.at(entity));
    const auto components = impl_->component_table.at(entity);
    require_unattached(static_cast<bool>(components.ui_node()),
                       "Entity already has a user interface control");
    const ui::Node made = impl_->interface.create_component(component);
    if (!made) {
        throw std::runtime_error{"Component type is not a user interface "
                                 "control"};
    }
    components.set_ui_node(made);
    impl_->ui_entities.push_back(entity);
    return made;
}

ui::Node Scene::find_ui_node(EntityHandle entity) const noexcept {
    const auto components = impl_->component_table.find(entity);
    return components != nullptr ? components->ui_node() : ui::Node{};
}

void Scene::detach_ui_node(EntityHandle entity) {
    auto components = impl_->component_table.find(entity);
    if (components == nullptr || !components->ui_node()) {
        return;
    }
    const ui::Node node = components->ui_node();
    components->set_ui_node(ui::Node{});
    std::erase(impl_->ui_entities, entity);
    node.destroy();
}

void Scene::resolve_ui_hierarchy() {
    for (const EntityHandle entity : impl_->ui_entities) {
        const ui::Node node = find_ui_node(entity);
        if (!node) {
            continue;
        }
        ui::Node target = impl_->interface.root();
        EntityHandle ancestor = impl_->entities.at(entity).parent_;
        while (ancestor.valid()) {
            if (const ui::Node owner = find_ui_node(ancestor); owner) {
                target = owner;
                break;
            }
            ancestor = impl_->entities.at(ancestor).parent_;
        }
        if (node.parent() != target) {
            node.set_parent(target);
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
    impl_->step_bodies();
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
    return impl_->component_table.changes();
}

std::uint64_t Scene::change_sequence() const noexcept {
    return impl_->component_table.sequence();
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
