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

struct SceneRayCastHit {
    EntityHandle entity{};
    RayCastHit physics{};
};

class Scene final {
  public:
    Scene();
    ~Scene();

    Scene(Scene&&) noexcept;
    Scene& operator=(Scene&&) noexcept;
    Scene(const Scene&) = delete;
    Scene& operator=(const Scene&) = delete;

    [[nodiscard]] EntityHandle create_entity(EntityConfig config);
    [[nodiscard]] bool has_entity(EntityHandle handle) const noexcept;
    [[nodiscard]] Entity& entity(EntityHandle handle);
    [[nodiscard]] const Entity& entity(EntityHandle handle) const;
    [[nodiscard]] std::span<const EntityHandle> entities() const noexcept;
    void destroy_entity(EntityHandle handle);
    void queue_destroy_entity(EntityHandle handle);
    [[nodiscard]] bool is_destroy_queued(EntityHandle handle) const noexcept;
    [[nodiscard]] std::span<const EntityHandle>
    queued_destroy_entities() const noexcept;
    void flush_destroy_queue();
    void set_entity_name(EntityHandle handle, std::string name);
    void set_entity_transform(EntityHandle handle, const Transform& transform);
    void set_entity_global_transform(EntityHandle handle,
                                     const Transform& transform);
    [[nodiscard]] Transform entity_global_transform(EntityHandle handle) const;
    void resolve_transforms();
    void apply_transform_interpolation(float alpha);
    void set_transform_interpolation(bool enabled) noexcept;
    [[nodiscard]] bool transform_interpolation() const noexcept;
    [[nodiscard]] const TransformStats& transform_stats() const noexcept;
    void reparent_entity(EntityHandle handle, EntityHandle parent,
                         bool keep_global = true);
    [[nodiscard]] EntityHandle find_entity(EntityHandle root,
                                           std::string_view path) const;

    void set_entity_active(EntityHandle handle, bool active);
    [[nodiscard]] bool is_entity_active(EntityHandle handle) const noexcept;
    [[nodiscard]] bool
    is_entity_active_in_hierarchy(EntityHandle handle) const noexcept;

    void add_entity_to_group(EntityHandle handle, std::string_view group);
    void remove_entity_from_group(EntityHandle handle, std::string_view group);
    [[nodiscard]] bool entity_in_group(EntityHandle handle,
                                       std::string_view group) const noexcept;
    [[nodiscard]] std::span<const EntityHandle>
    group_entities(std::string_view group) const noexcept;
    [[nodiscard]] std::span<const std::string> group_names() const noexcept;

    [[nodiscard]] CameraHandle create_camera();
    [[nodiscard]] CameraHandle create_camera(EntityHandle entity);
    [[nodiscard]] EntityHandle camera_entity(CameraHandle handle) const;
    [[nodiscard]] CameraHandle find_camera(EntityHandle entity) const noexcept;
    [[nodiscard]] Camera& camera(CameraHandle handle);
    [[nodiscard]] const Camera& camera(CameraHandle handle) const;
    [[nodiscard]] bool has_camera(CameraHandle handle) const noexcept;
    void destroy_camera(CameraHandle handle);
    void set_current_camera(CameraHandle handle);
    [[nodiscard]] CameraHandle current_camera() const noexcept;
    [[nodiscard]] const Camera* find_current_camera() const noexcept;

    [[nodiscard]] VoxelGridHandle create_voxel_grid(GridDims dims,
                                                    Vec3 origin = {});
    [[nodiscard]] VoxelGridHandle create_voxel_grid(EntityHandle entity,
                                                    GridDims dims);
    [[nodiscard]] EntityHandle voxel_grid_entity(VoxelGridHandle handle) const;
    [[nodiscard]] VoxelGridHandle
    find_voxel_grid(EntityHandle entity) const noexcept;
    [[nodiscard]] VoxelGrid& voxel_grid(VoxelGridHandle handle);
    [[nodiscard]] const VoxelGrid& voxel_grid(VoxelGridHandle handle) const;
    [[nodiscard]] bool has_voxel_grid(VoxelGridHandle handle) const noexcept;
    void destroy_voxel_grid(VoxelGridHandle handle);
    [[nodiscard]] std::span<const VoxelGridHandle> voxel_grids() const noexcept;

    [[nodiscard]] VoxelBodyHandle
    create_voxel_body(const VoxelBodyConfig& config);
    [[nodiscard]] VoxelBodyHandle
    create_voxel_body(EntityHandle entity, const VoxelBodyConfig& config);
    [[nodiscard]] EntityHandle voxel_body_entity(VoxelBodyHandle handle) const;
    [[nodiscard]] VoxelBodyHandle
    find_voxel_body(EntityHandle entity) const noexcept;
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
    [[nodiscard]] std::span<const VoxelBodySplit>
    voxel_body_splits() const noexcept;
    [[nodiscard]] std::span<const VoxelBreak> voxel_breaks() const noexcept;

    [[nodiscard]] DirectionalLightHandle create_directional_light();
    [[nodiscard]] DirectionalLightHandle
    create_directional_light(EntityHandle entity);
    [[nodiscard]] EntityHandle
    directional_light_entity(DirectionalLightHandle handle) const;
    [[nodiscard]] DirectionalLightHandle
    find_directional_light(EntityHandle entity) const noexcept;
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
    [[nodiscard]] PointLightHandle create_point_light(EntityHandle entity);
    [[nodiscard]] EntityHandle
    point_light_entity(PointLightHandle handle) const;
    [[nodiscard]] PointLightHandle
    find_point_light(EntityHandle entity) const noexcept;
    [[nodiscard]] PointLight& point_light(PointLightHandle handle);
    [[nodiscard]] const PointLight& point_light(PointLightHandle handle) const;
    [[nodiscard]] bool has_point_light(PointLightHandle handle) const noexcept;
    void destroy_point_light(PointLightHandle handle);
    [[nodiscard]] std::span<const PointLightHandle>
    point_lights() const noexcept;

    [[nodiscard]] SpotLightHandle create_spot_light();
    [[nodiscard]] SpotLightHandle create_spot_light(EntityHandle entity);
    [[nodiscard]] EntityHandle spot_light_entity(SpotLightHandle handle) const;
    [[nodiscard]] SpotLightHandle
    find_spot_light(EntityHandle entity) const noexcept;
    [[nodiscard]] SpotLight& spot_light(SpotLightHandle handle);
    [[nodiscard]] const SpotLight& spot_light(SpotLightHandle handle) const;
    [[nodiscard]] bool has_spot_light(SpotLightHandle handle) const noexcept;
    void destroy_spot_light(SpotLightHandle handle);
    [[nodiscard]] std::span<const SpotLightHandle> spot_lights() const noexcept;

    [[nodiscard]] RigidBodyHandle create_rigid_body();
    [[nodiscard]] RigidBodyHandle create_rigid_body(EntityHandle entity);
    [[nodiscard]] EntityHandle rigid_body_entity(RigidBodyHandle handle) const;
    [[nodiscard]] RigidBodyHandle
    find_rigid_body(EntityHandle entity) const noexcept;
    [[nodiscard]] RigidBody& rigid_body(RigidBodyHandle handle);
    [[nodiscard]] const RigidBody& rigid_body(RigidBodyHandle handle) const;
    [[nodiscard]] bool has_rigid_body(RigidBodyHandle handle) const noexcept;
    void destroy_rigid_body(RigidBodyHandle handle);
    [[nodiscard]] std::span<const RigidBodyHandle>
    rigid_bodies() const noexcept;

    [[nodiscard]] StaticBodyHandle create_static_body();
    [[nodiscard]] StaticBodyHandle create_static_body(EntityHandle entity);
    [[nodiscard]] EntityHandle
    static_body_entity(StaticBodyHandle handle) const;
    [[nodiscard]] StaticBodyHandle
    find_static_body(EntityHandle entity) const noexcept;
    [[nodiscard]] StaticBody& static_body(StaticBodyHandle handle);
    [[nodiscard]] const StaticBody& static_body(StaticBodyHandle handle) const;
    [[nodiscard]] bool has_static_body(StaticBodyHandle handle) const noexcept;
    void destroy_static_body(StaticBodyHandle handle);
    [[nodiscard]] std::span<const StaticBodyHandle>
    static_bodies() const noexcept;

    [[nodiscard]] AudioSourceHandle create_audio_source(EntityHandle entity);
    [[nodiscard]] EntityHandle
    audio_source_entity(AudioSourceHandle handle) const;
    [[nodiscard]] AudioSourceHandle
    find_audio_source(EntityHandle entity) const noexcept;
    void destroy_audio_source(AudioSourceHandle handle);
    [[nodiscard]] std::span<const AudioSourceHandle>
    audio_sources() const noexcept;

    [[nodiscard]] AudioListenerHandle
    create_audio_listener(EntityHandle entity);
    [[nodiscard]] EntityHandle
    audio_listener_entity(AudioListenerHandle handle) const;
    [[nodiscard]] AudioListenerHandle
    find_audio_listener(EntityHandle entity) const noexcept;
    void destroy_audio_listener(AudioListenerHandle handle);
    [[nodiscard]] std::span<const AudioListenerHandle>
    audio_listeners() const noexcept;

    [[nodiscard]] AudioZoneHandle create_audio_zone(EntityHandle entity);
    [[nodiscard]] EntityHandle audio_zone_entity(AudioZoneHandle handle) const;
    [[nodiscard]] AudioZoneHandle
    find_audio_zone(EntityHandle entity) const noexcept;
    void destroy_audio_zone(AudioZoneHandle handle);
    [[nodiscard]] std::span<const AudioZoneHandle> audio_zones() const noexcept;

    [[nodiscard]] AnimationPlayerHandle
    create_animation_player(EntityHandle entity);
    [[nodiscard]] EntityHandle
    animation_player_entity(AnimationPlayerHandle handle) const;
    [[nodiscard]] AnimationPlayerHandle
    find_animation_player(EntityHandle entity) const noexcept;
    void destroy_animation_player(AnimationPlayerHandle handle);
    [[nodiscard]] std::span<const AnimationPlayerHandle>
    animation_players() const noexcept;
    [[nodiscard]] AnimationWorld& animations() noexcept;
    [[nodiscard]] const AnimationWorld& animations() const noexcept;
    void advance_animations(float delta_seconds);
    void capture_animation_pose(AnimationPlayerHandle handle);
    [[nodiscard]] std::span<const AnimationEvent>
    animation_events() const noexcept;
    [[nodiscard]] std::span<const AnimationStatusEvent>
    animation_status_events() const noexcept;

    [[nodiscard]] ParticleEmitterHandle
    create_particle_emitter(EntityHandle entity);
    [[nodiscard]] EntityHandle
    particle_emitter_entity(ParticleEmitterHandle handle) const;
    [[nodiscard]] ParticleEmitterHandle
    find_particle_emitter(EntityHandle entity) const noexcept;
    void destroy_particle_emitter(ParticleEmitterHandle handle);
    [[nodiscard]] std::span<const ParticleEmitterHandle>
    particle_emitters() const noexcept;
    [[nodiscard]] ParticleWorld& particles() noexcept;
    [[nodiscard]] const ParticleWorld& particles() const noexcept;
    void advance_particles(float delta_seconds);

    [[nodiscard]] ui::Ui& ui() noexcept;
    [[nodiscard]] const ui::Ui& ui() const noexcept;
    void attach_ui_control(EntityHandle entity,
                           std::unique_ptr<ui::Control> control);
    [[nodiscard]] ui::Control*
    find_ui_control(EntityHandle entity) const noexcept;
    void detach_ui_control(EntityHandle entity);
    void resolve_ui_hierarchy();

    [[nodiscard]] AudioWorld& audio() noexcept;
    [[nodiscard]] const AudioWorld& audio() const noexcept;
    void configure_audio(const AudioWorldConfig& config);

    [[nodiscard]] PhysicsWorld& physics() noexcept;
    [[nodiscard]] const PhysicsWorld& physics() const noexcept;
    void step_physics();
    [[nodiscard]] std::optional<SceneRayCastHit>
    ray_cast(const RayCastQuery& query) const;

    [[nodiscard]] std::span<const SceneChange> changes() const noexcept;
    [[nodiscard]] std::uint64_t change_sequence() const noexcept;

    [[nodiscard]] Environment& environment() noexcept;
    [[nodiscard]] const Environment& environment() const noexcept;
    [[nodiscard]] Weather& weather() noexcept;
    [[nodiscard]] const Weather& weather() const noexcept;

    [[nodiscard]] WorldVolume& world_volume() noexcept;
    [[nodiscard]] const WorldVolume& world_volume() const noexcept;

  private:
    struct Impl;
    std::unique_ptr<Impl> impl_;
};

} // namespace voxel
