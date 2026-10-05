#pragma once

#include <cstdint>
#include <memory>
#include <optional>
#include <span>
#include <string>
#include <string_view>
#include <voxel/animation.hpp>
#include <voxel/audio_world.hpp>
#include <voxel/camera.hpp>
#include <voxel/engine_events.hpp>
#include <voxel/entity.hpp>
#include <voxel/environment.hpp>
#include <voxel/handle.hpp>
#include <voxel/light.hpp>
#include <voxel/particles.hpp>
#include <voxel/physics_world.hpp>
#include <voxel/ray_cast.hpp>
#include <voxel/scene_change.hpp>
#include <voxel/ui.hpp>
#include <voxel/voxel_body.hpp>
#include <voxel/voxel_grid.hpp>
#include <voxel/weather.hpp>
#include <voxel/world_volume.hpp>

namespace voxel {

/** A ray cast hit with the entity that owns the hit body. */
struct SceneRayCastHit {
    EntityHandle entity{};
    RayCastHit physics{};
};

/** Owns entities and their components and runs the physics, animation, particle
 * and audio worlds. */
class Scene final {
  public:
    /** @brief Creates an empty scene. */
    Scene();
    /** @brief Destroys the scene and everything in it. */
    ~Scene();

    /** @brief Takes over another scene's contents. */
    Scene(Scene&&) noexcept;
    /** @brief Takes over another scene's contents. */
    Scene& operator=(Scene&&) noexcept;
    /** @brief Copying is disabled. */
    Scene(const Scene&) = delete;
    /** @brief Copy assignment is disabled. */
    Scene& operator=(const Scene&) = delete;

    /**
     * @brief Creates an entity and links it under its configured parent.
     * @throws std::out_of_range When the parent is not live.
     */
    [[nodiscard]] EntityHandle create_entity(EntityConfig config);
    /** @return True when the handle refers to a live entity. */
    [[nodiscard]] bool has_entity(EntityHandle handle) const noexcept;
    /**
     * @return The entity.
     * @throws std::out_of_range When the handle is not live.
     */
    [[nodiscard]] Entity& entity(EntityHandle handle);
    /**
     * @return The entity.
     * @throws std::out_of_range When the handle is not live.
     */
    [[nodiscard]] const Entity& entity(EntityHandle handle) const;
    /** @return Every live entity handle. */
    [[nodiscard]] std::span<const EntityHandle> entities() const noexcept;
    /** @brief Destroys the entity, its children and every component on them
     * immediately; for setup and teardown only. */
    void destroy_entity(EntityHandle handle);
    /**
     * @brief Queues the entity's destruction for the next flush; queuing it
     * twice has no further effect.
     * @throws std::out_of_range When the handle is not live.
     */
    void queue_destroy_entity(EntityHandle handle);
    /** @return True when the entity is queued for destruction. */
    [[nodiscard]] bool is_destroy_queued(EntityHandle handle) const noexcept;
    /** @return The entities queued for destruction. */
    [[nodiscard]] std::span<const EntityHandle>
    queued_destroy_entities() const noexcept;
    /** @brief Clears the change log and destroys every queued entity, in handle
     * index order. */
    void flush_destroy_queue();
    /**
     * @brief Renames an entity.
     * @throws std::invalid_argument When the name is empty.
     */
    void set_entity_name(EntityHandle handle, const std::string& name);
    /** @brief Sets the local transform and marks the subtree dirty. */
    void set_entity_transform(EntityHandle handle, const Transform& transform);
    /** @brief Sets the local transform that gives the entity the requested
     * global transform under its parent. */
    void set_entity_global_transform(EntityHandle handle,
                                     const Transform& transform);
    /** @return The entity's resolved global transform. */
    [[nodiscard]] Transform entity_global_transform(EntityHandle handle) const;
    /** @brief Resolves dirty transforms and pushes them to the components that
     * consume them. */
    void resolve_transforms();
    /**
     * @brief Writes interpolated poses to render consumers only.
     * @param alpha Blend factor between the previous and current physics poses.
     */
    void apply_transform_interpolation(float alpha);
    /** @brief Enables or disables transform interpolation. */
    void set_transform_interpolation(bool enabled) noexcept;
    /** @return True when transform interpolation is enabled. */
    [[nodiscard]] bool transform_interpolation() const noexcept;
    /** @return Statistics from the latest transform resolve. */
    [[nodiscard]] const TransformStats& transform_stats() const noexcept;
    /**
     * @brief Moves an entity under a new parent, or to the root with an invalid
     * parent.
     * @param keep_global Preserve the global transform instead of the local
     * one.
     * @throws std::invalid_argument When the parent is the entity itself, not
     * live, or a descendant.
     */
    void reparent_entity(EntityHandle handle, EntityHandle parent,
                         bool keep_global = true);
    /**
     * @brief Finds a descendant by a slash-separated name path.
     * @param root Entity to search below, or an invalid handle to search from
     * the roots.
     * @return The entity, or an invalid handle when any name does not match.
     */
    [[nodiscard]] EntityHandle find_entity(EntityHandle root,
                                           std::string_view path) const;

    /** @brief Sets the entity's own active flag and refreshes it across the
     * subtree. */
    void set_entity_active(EntityHandle handle, bool active);
    /** @return True when the entity is live and its own flag is set. */
    [[nodiscard]] bool is_entity_active(EntityHandle handle) const noexcept;
    /** @return True when the entity and all its ancestors are active. */
    [[nodiscard]] bool
    is_entity_active_in_hierarchy(EntityHandle handle) const noexcept;

    /** @brief Adds the entity to a named group. */
    void add_entity_to_group(EntityHandle handle, std::string_view group);
    /** @brief Removes the entity from a group; does nothing when it is not a
     * member. */
    void remove_entity_from_group(EntityHandle handle, std::string_view group);
    /** @return True when the entity is a member of the group. */
    [[nodiscard]] bool entity_in_group(EntityHandle handle,
                                       std::string_view group) const noexcept;
    /** @return The members of the group. */
    [[nodiscard]] std::span<const EntityHandle>
    group_entities(std::string_view group) const noexcept;
    /** @return The names of all non-empty groups. */
    [[nodiscard]] std::span<const std::string> group_names() const noexcept;

    /**
     * @brief Creates a camera on a new entity.
     * @return The new camera.
     */
    [[nodiscard]] CameraHandle create_camera();
    /**
     * @brief Attaches a new camera to an entity.
     * @throws std::runtime_error When the entity already has one, or
     * std::out_of_range when the entity is not live.
     */
    [[nodiscard]] CameraHandle create_camera(EntityHandle entity);
    /** @return The entity that owns the camera. */
    [[nodiscard]] EntityHandle camera_entity(CameraHandle handle) const;
    /** @return The entity's camera, or an invalid handle when it has none. */
    [[nodiscard]] CameraHandle find_camera(EntityHandle entity) const noexcept;
    /**
     * @return The camera, after resolving pending transforms where they matter.
     * @throws std::out_of_range When the handle is not live.
     */
    [[nodiscard]] Camera& camera(CameraHandle handle);
    /**
     * @return The camera, after resolving pending transforms where they matter.
     * @throws std::out_of_range When the handle is not live.
     */
    [[nodiscard]] const Camera& camera(CameraHandle handle) const;
    /** @return True when the handle refers to a live camera. */
    [[nodiscard]] bool has_camera(CameraHandle handle) const noexcept;
    /** @brief Destroys the camera and detaches it from its entity. */
    void destroy_camera(CameraHandle handle);
    /**
     * @brief Selects the rendering camera.
     * @throws std::out_of_range When the handle is not a live camera.
     */
    void set_current_camera(CameraHandle handle);
    /** @return The camera used for rendering. */
    [[nodiscard]] CameraHandle current_camera() const noexcept;
    /** @return The current camera, or null when it is missing or its entity is
     * inactive. */
    [[nodiscard]] const Camera* find_current_camera() const noexcept;

    /**
     * @brief Creates a voxel grid on a new entity at an origin.
     * @return The new grid.
     */
    [[nodiscard]] VoxelGridHandle create_voxel_grid(GridDims dims,
                                                    Vec3 origin = {});
    /**
     * @brief Attaches a new voxel grid to an entity.
     * @throws std::runtime_error When the entity already has a grid or voxel
     * body.
     */
    [[nodiscard]] VoxelGridHandle create_voxel_grid(EntityHandle entity,
                                                    GridDims dims);
    /** @return The entity that owns the voxel grid. */
    [[nodiscard]] EntityHandle voxel_grid_entity(VoxelGridHandle handle) const;
    /** @return The entity's voxel grid, or an invalid handle when it has none.
     */
    [[nodiscard]] VoxelGridHandle
    find_voxel_grid(EntityHandle entity) const noexcept;
    /**
     * @return The voxel grid, after resolving pending transforms where they
     * matter.
     * @throws std::out_of_range When the handle is not live.
     */
    [[nodiscard]] VoxelGrid& voxel_grid(VoxelGridHandle handle);
    /**
     * @return The voxel grid, after resolving pending transforms where they
     * matter.
     * @throws std::out_of_range When the handle is not live.
     */
    [[nodiscard]] const VoxelGrid& voxel_grid(VoxelGridHandle handle) const;
    /** @return True when the handle refers to a live voxel grid. */
    [[nodiscard]] bool has_voxel_grid(VoxelGridHandle handle) const noexcept;
    /** @brief Destroys the voxel grid. */
    void destroy_voxel_grid(VoxelGridHandle handle);
    /** @return Every live voxel grid handle. */
    [[nodiscard]] std::span<const VoxelGridHandle> voxel_grids() const noexcept;

    /**
     * @brief Creates a voxel body, with its grid and physics body, on a new
     * entity.
     * @return The new body.
     */
    [[nodiscard]] VoxelBodyHandle
    create_voxel_body(const VoxelBodyConfig& config);
    /**
     * @brief Attaches a new voxel body to an entity.
     * @throws std::runtime_error When the entity already has a grid or physics
     * body.
     */
    [[nodiscard]] VoxelBodyHandle
    create_voxel_body(EntityHandle entity, const VoxelBodyConfig& config);
    /** @return The entity that owns the voxel body. */
    [[nodiscard]] EntityHandle voxel_body_entity(VoxelBodyHandle handle) const;
    /** @return The entity's voxel body, or an invalid handle when it has none.
     */
    [[nodiscard]] VoxelBodyHandle
    find_voxel_body(EntityHandle entity) const noexcept;
    /** @return True when the handle refers to a live voxel body. */
    [[nodiscard]] bool has_voxel_body(VoxelBodyHandle handle) const noexcept;
    /** @brief Destroys the voxel body with its grid and physics body. */
    void destroy_voxel_body(VoxelBodyHandle handle);
    /** @return Every live voxel body handle. */
    [[nodiscard]] std::span<const VoxelBodyHandle>
    voxel_bodies() const noexcept;
    /** @return The body's voxel grid. */
    [[nodiscard]] VoxelGridHandle voxel_body_grid(VoxelBodyHandle handle) const;
    /** @return Whether the body is dynamic or static. */
    [[nodiscard]] VoxelBodyKind voxel_body_kind(VoxelBodyHandle handle) const;
    /** @return The body's rigid body, invalid for static bodies. */
    [[nodiscard]] RigidBodyHandle
    voxel_body_rigid_body(VoxelBodyHandle handle) const;
    /** @return The body's static body, invalid for dynamic bodies. */
    [[nodiscard]] StaticBodyHandle
    voxel_body_static_body(VoxelBodyHandle handle) const;
    /** @return The mutable destruction settings. */
    [[nodiscard]] DestructionSettings& destruction_settings() noexcept;
    /** @return The destruction settings. */
    [[nodiscard]] const DestructionSettings&
    destruction_settings() const noexcept;
    /** @return Statistics from the latest destruction pass. */
    [[nodiscard]] const DestructionStats& destruction_stats() const noexcept;
    /** @return The body splits produced by the latest physics step. */
    [[nodiscard]] std::span<const VoxelBodySplit>
    voxel_body_splits() const noexcept;
    /** @return The voxel breaks produced by the latest physics step. */
    [[nodiscard]] std::span<const VoxelBreak> voxel_breaks() const noexcept;

    /**
     * @brief Creates a directional light on a new entity.
     * @return The new directional light.
     */
    [[nodiscard]] DirectionalLightHandle create_directional_light();
    /**
     * @brief Attaches a new directional light to an entity.
     * @throws std::runtime_error When the entity already has one, or
     * std::out_of_range when the entity is not live.
     */
    [[nodiscard]] DirectionalLightHandle
    create_directional_light(EntityHandle entity);
    /** @return The entity that owns the directional light. */
    [[nodiscard]] EntityHandle
    directional_light_entity(DirectionalLightHandle handle) const;
    /** @return The entity's directional light, or an invalid handle when it has
     * none. */
    [[nodiscard]] DirectionalLightHandle
    find_directional_light(EntityHandle entity) const noexcept;
    /**
     * @return The directional light, after resolving pending transforms where
     * they matter.
     * @throws std::out_of_range When the handle is not live.
     */
    [[nodiscard]] DirectionalLight&
    directional_light(DirectionalLightHandle handle);
    /**
     * @return The directional light, after resolving pending transforms where
     * they matter.
     * @throws std::out_of_range When the handle is not live.
     */
    [[nodiscard]] const DirectionalLight&
    directional_light(DirectionalLightHandle handle) const;
    /** @return True when the handle refers to a live directional light. */
    [[nodiscard]] bool
    has_directional_light(DirectionalLightHandle handle) const noexcept;
    /** @brief Destroys the directional light and detaches it from its entity.
     */
    void destroy_directional_light(DirectionalLightHandle handle);
    /** @return Every live directional light handle. */
    [[nodiscard]] std::span<const DirectionalLightHandle>
    directional_lights() const noexcept;

    /**
     * @brief Creates a point light on a new entity.
     * @return The new point light.
     */
    [[nodiscard]] PointLightHandle create_point_light();
    /**
     * @brief Attaches a new point light to an entity.
     * @throws std::runtime_error When the entity already has one, or
     * std::out_of_range when the entity is not live.
     */
    [[nodiscard]] PointLightHandle create_point_light(EntityHandle entity);
    /** @return The entity that owns the point light. */
    [[nodiscard]] EntityHandle
    point_light_entity(PointLightHandle handle) const;
    /** @return The entity's point light, or an invalid handle when it has none.
     */
    [[nodiscard]] PointLightHandle
    find_point_light(EntityHandle entity) const noexcept;
    /**
     * @return The point light, after resolving pending transforms where they
     * matter.
     * @throws std::out_of_range When the handle is not live.
     */
    [[nodiscard]] PointLight& point_light(PointLightHandle handle);
    /**
     * @return The point light, after resolving pending transforms where they
     * matter.
     * @throws std::out_of_range When the handle is not live.
     */
    [[nodiscard]] const PointLight& point_light(PointLightHandle handle) const;
    /** @return True when the handle refers to a live point light. */
    [[nodiscard]] bool has_point_light(PointLightHandle handle) const noexcept;
    /** @brief Destroys the point light and detaches it from its entity. */
    void destroy_point_light(PointLightHandle handle);
    /** @return Every live point light handle. */
    [[nodiscard]] std::span<const PointLightHandle>
    point_lights() const noexcept;

    /**
     * @brief Creates a spot light on a new entity.
     * @return The new spot light.
     */
    [[nodiscard]] SpotLightHandle create_spot_light();
    /**
     * @brief Attaches a new spot light to an entity.
     * @throws std::runtime_error When the entity already has one, or
     * std::out_of_range when the entity is not live.
     */
    [[nodiscard]] SpotLightHandle create_spot_light(EntityHandle entity);
    /** @return The entity that owns the spot light. */
    [[nodiscard]] EntityHandle spot_light_entity(SpotLightHandle handle) const;
    /** @return The entity's spot light, or an invalid handle when it has none.
     */
    [[nodiscard]] SpotLightHandle
    find_spot_light(EntityHandle entity) const noexcept;
    /**
     * @return The spot light, after resolving pending transforms where they
     * matter.
     * @throws std::out_of_range When the handle is not live.
     */
    [[nodiscard]] SpotLight& spot_light(SpotLightHandle handle);
    /**
     * @return The spot light, after resolving pending transforms where they
     * matter.
     * @throws std::out_of_range When the handle is not live.
     */
    [[nodiscard]] const SpotLight& spot_light(SpotLightHandle handle) const;
    /** @return True when the handle refers to a live spot light. */
    [[nodiscard]] bool has_spot_light(SpotLightHandle handle) const noexcept;
    /** @brief Destroys the spot light and detaches it from its entity. */
    void destroy_spot_light(SpotLightHandle handle);
    /** @return Every live spot light handle. */
    [[nodiscard]] std::span<const SpotLightHandle> spot_lights() const noexcept;

    /**
     * @brief Creates a rigid body on a new entity.
     * @return The new rigid body.
     */
    [[nodiscard]] RigidBodyHandle create_rigid_body();
    /**
     * @brief Attaches a new rigid body to an entity.
     * @throws std::runtime_error When the entity already has one, or
     * std::out_of_range when the entity is not live.
     */
    [[nodiscard]] RigidBodyHandle create_rigid_body(EntityHandle entity);
    /** @return The entity that owns the rigid body. */
    [[nodiscard]] EntityHandle rigid_body_entity(RigidBodyHandle handle) const;
    /** @return The entity's rigid body, or an invalid handle when it has none.
     */
    [[nodiscard]] RigidBodyHandle
    find_rigid_body(EntityHandle entity) const noexcept;
    /**
     * @return The rigid body, after resolving pending transforms where they
     * matter.
     * @throws std::out_of_range When the handle is not live.
     */
    [[nodiscard]] RigidBody& rigid_body(RigidBodyHandle handle);
    /**
     * @return The rigid body, after resolving pending transforms where they
     * matter.
     * @throws std::out_of_range When the handle is not live.
     */
    [[nodiscard]] const RigidBody& rigid_body(RigidBodyHandle handle) const;
    /** @return True when the handle refers to a live rigid body. */
    [[nodiscard]] bool has_rigid_body(RigidBodyHandle handle) const noexcept;
    /** @brief Destroys the rigid body and detaches it from its entity. */
    void destroy_rigid_body(RigidBodyHandle handle);
    /** @return Every live rigid body handle. */
    [[nodiscard]] std::span<const RigidBodyHandle>
    rigid_bodies() const noexcept;

    /**
     * @brief Creates a static body on a new entity.
     * @return The new static body.
     */
    [[nodiscard]] StaticBodyHandle create_static_body();
    /**
     * @brief Attaches a new static body to an entity.
     * @throws std::runtime_error When the entity already has one, or
     * std::out_of_range when the entity is not live.
     */
    [[nodiscard]] StaticBodyHandle create_static_body(EntityHandle entity);
    /** @return The entity that owns the static body. */
    [[nodiscard]] EntityHandle
    static_body_entity(StaticBodyHandle handle) const;
    /** @return The entity's static body, or an invalid handle when it has none.
     */
    [[nodiscard]] StaticBodyHandle
    find_static_body(EntityHandle entity) const noexcept;
    /**
     * @return The static body, after resolving pending transforms where they
     * matter.
     * @throws std::out_of_range When the handle is not live.
     */
    [[nodiscard]] StaticBody& static_body(StaticBodyHandle handle);
    /**
     * @return The static body, after resolving pending transforms where they
     * matter.
     * @throws std::out_of_range When the handle is not live.
     */
    [[nodiscard]] const StaticBody& static_body(StaticBodyHandle handle) const;
    /** @return True when the handle refers to a live static body. */
    [[nodiscard]] bool has_static_body(StaticBodyHandle handle) const noexcept;
    /** @brief Destroys the static body and detaches it from its entity. */
    void destroy_static_body(StaticBodyHandle handle);
    /** @return Every live static body handle. */
    [[nodiscard]] std::span<const StaticBodyHandle>
    static_bodies() const noexcept;

    /**
     * @brief Attaches a new audio source to an entity.
     * @throws std::runtime_error When the entity already has one, or
     * std::out_of_range when the entity is not live.
     */
    [[nodiscard]] AudioSourceHandle create_audio_source(EntityHandle entity);
    /** @return The entity that owns the audio source. */
    [[nodiscard]] EntityHandle
    audio_source_entity(AudioSourceHandle handle) const;
    /** @return The entity's audio source, or an invalid handle when it has
     * none. */
    [[nodiscard]] AudioSourceHandle
    find_audio_source(EntityHandle entity) const noexcept;
    /** @brief Destroys the audio source and detaches it from its entity. */
    void destroy_audio_source(AudioSourceHandle handle);
    /** @return Every live audio source handle. */
    [[nodiscard]] std::span<const AudioSourceHandle>
    audio_sources() const noexcept;

    /**
     * @brief Attaches a new audio listener to an entity.
     * @throws std::runtime_error When the entity already has one, or
     * std::out_of_range when the entity is not live.
     */
    [[nodiscard]] AudioListenerHandle
    create_audio_listener(EntityHandle entity);
    /** @return The entity that owns the audio listener. */
    [[nodiscard]] EntityHandle
    audio_listener_entity(AudioListenerHandle handle) const;
    /** @return The entity's audio listener, or an invalid handle when it has
     * none. */
    [[nodiscard]] AudioListenerHandle
    find_audio_listener(EntityHandle entity) const noexcept;
    /** @brief Destroys the audio listener and detaches it from its entity. */
    void destroy_audio_listener(AudioListenerHandle handle);
    /** @return Every live audio listener handle. */
    [[nodiscard]] std::span<const AudioListenerHandle>
    audio_listeners() const noexcept;

    /**
     * @brief Attaches a new audio zone to an entity.
     * @throws std::runtime_error When the entity already has one, or
     * std::out_of_range when the entity is not live.
     */
    [[nodiscard]] AudioZoneHandle create_audio_zone(EntityHandle entity);
    /** @return The entity that owns the audio zone. */
    [[nodiscard]] EntityHandle audio_zone_entity(AudioZoneHandle handle) const;
    /** @return The entity's audio zone, or an invalid handle when it has none.
     */
    [[nodiscard]] AudioZoneHandle
    find_audio_zone(EntityHandle entity) const noexcept;
    /** @brief Destroys the audio zone and detaches it from its entity. */
    void destroy_audio_zone(AudioZoneHandle handle);
    /** @return Every live audio zone handle. */
    [[nodiscard]] std::span<const AudioZoneHandle> audio_zones() const noexcept;

    /**
     * @brief Attaches a new animation player to an entity.
     * @throws std::runtime_error When the entity already has one, or
     * std::out_of_range when the entity is not live.
     */
    [[nodiscard]] AnimationPlayerHandle
    create_animation_player(EntityHandle entity);
    /** @return The entity that owns the animation player. */
    [[nodiscard]] EntityHandle
    animation_player_entity(AnimationPlayerHandle handle) const;
    /** @return The entity's animation player, or an invalid handle when it has
     * none. */
    [[nodiscard]] AnimationPlayerHandle
    find_animation_player(EntityHandle entity) const noexcept;
    /** @brief Destroys the animation player and detaches it from its entity. */
    void destroy_animation_player(AnimationPlayerHandle handle);
    /** @return Every live animation player handle. */
    [[nodiscard]] std::span<const AnimationPlayerHandle>
    animation_players() const noexcept;
    /** @return The animation world. */
    [[nodiscard]] AnimationWorld& animations() noexcept;
    /** @return The animation world. */
    [[nodiscard]] const AnimationWorld& animations() const noexcept;
    /** @brief Captures pending poses, advances every player, applies samples to
     * target entities and collects events. */
    void advance_animations(float delta_seconds);
    /** @brief Records the current pose of the player's animated targets when a
     * capture is pending. */
    void capture_animation_pose(AnimationPlayerHandle handle);
    /** @return The animation events fired by the latest advance. */
    [[nodiscard]] std::span<const AnimationEvent>
    animation_events() const noexcept;
    /** @return The animation status changes from the latest advance. */
    [[nodiscard]] std::span<const AnimationStatusEvent>
    animation_status_events() const noexcept;

    /**
     * @brief Attaches a new particle emitter to an entity.
     * @throws std::runtime_error When the entity already has one, or
     * std::out_of_range when the entity is not live.
     */
    [[nodiscard]] ParticleEmitterHandle
    create_particle_emitter(EntityHandle entity);
    /** @return The entity that owns the particle emitter. */
    [[nodiscard]] EntityHandle
    particle_emitter_entity(ParticleEmitterHandle handle) const;
    /** @return The entity's particle emitter, or an invalid handle when it has
     * none. */
    [[nodiscard]] ParticleEmitterHandle
    find_particle_emitter(EntityHandle entity) const noexcept;
    /** @brief Destroys the particle emitter and detaches it from its entity. */
    void destroy_particle_emitter(ParticleEmitterHandle handle);
    /** @return Every live particle emitter handle. */
    [[nodiscard]] std::span<const ParticleEmitterHandle>
    particle_emitters() const noexcept;
    /** @return The particle world. */
    [[nodiscard]] ParticleWorld& particles() noexcept;
    /** @return The particle world. */
    [[nodiscard]] const ParticleWorld& particles() const noexcept;
    /** @brief Resolves transforms, updates colliders from voxel grids and
     * bodies, and simulates every emitter. */
    void advance_particles(float delta_seconds);

    /** @return The user interface control tree. */
    [[nodiscard]] ui::Ui& ui() noexcept;
    /** @return The user interface control tree. */
    [[nodiscard]] const ui::Ui& ui() const noexcept;
    /**
     * @brief Makes a control for a component type under the interface root and
     * binds it to an entity.
     * @param entity The entity.
     * @param component The component type key.
     * @return The control.
     * @throws std::runtime_error When the entity already has a control or the
     * type is not a control.
     */
    ui::Node attach_ui_node(EntityHandle entity, std::string_view component);
    /** @return The entity's control, or an empty handle when it has none. */
    [[nodiscard]] ui::Node find_ui_node(EntityHandle entity) const noexcept;
    /** @brief Removes the entity's control; does nothing when it has none. */
    void detach_ui_node(EntityHandle entity);
    /** @brief Reparents controls to follow entity parentage. */
    void resolve_ui_hierarchy();

    /** @return The audio world. */
    [[nodiscard]] AudioWorld& audio() noexcept;
    /** @return The audio world. */
    [[nodiscard]] const AudioWorld& audio() const noexcept;
    /**
     * @brief Replaces the audio world with one built from the config.
     * @throws std::runtime_error When the world already owns sources, listeners
     * or zones.
     */
    void configure_audio(const AudioWorldConfig& config);

    /** @return The physics world, after resolving pending transforms. */
    [[nodiscard]] PhysicsWorld& physics() noexcept;
    /** @return The physics world, after resolving pending transforms. */
    [[nodiscard]] const PhysicsWorld& physics() const noexcept;
    /** @brief Synchronises voxel owners and colliders, steps physics, processes
     * destruction and applies body transforms. */
    void step_physics();
    /**
     * @brief Casts a ray against the physics world.
     * @return The nearest hit with its owning entity, or empty when nothing was
     * hit.
     */
    [[nodiscard]] std::optional<SceneRayCastHit>
    ray_cast(const RayCastQuery& query) const;

    /** @return The structural changes recorded since the last flush. */
    [[nodiscard]] std::span<const SceneChange> changes() const noexcept;
    /** @return The sequence number of the latest recorded change. */
    [[nodiscard]] std::uint64_t change_sequence() const noexcept;

    /** @return The environment. */
    [[nodiscard]] Environment& environment() noexcept;
    /** @return The environment. */
    [[nodiscard]] const Environment& environment() const noexcept;
    /** @return The weather. */
    [[nodiscard]] Weather& weather() noexcept;
    /** @return The weather. */
    [[nodiscard]] const Weather& weather() const noexcept;

    /** @return The world volume. */
    [[nodiscard]] WorldVolume& world_volume() noexcept;
    /** @return The world volume. */
    [[nodiscard]] const WorldVolume& world_volume() const noexcept;

  private:
    friend std::uint64_t entity_world_token(const Scene& scene) noexcept;

    struct Impl;
    std::unique_ptr<Impl> impl_;
};

} // namespace voxel
