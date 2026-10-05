#pragma once

#include <cstdint>
#include <memory>
#include <span>
#include <string>
#include <string_view>
#include <vector>
#include <voxel/behavior.hpp>
#include <voxel/component_type.hpp>
#include <voxel/engine_events.hpp>
#include <voxel/entity_document.hpp>
#include <voxel/scene_asset.hpp>

namespace voxel {

class AssetLibrary;
class Scene;
struct FrameInfo;
struct FixedFrameInfo;

/** A request to spawn a prefab at runtime. */
struct SpawnRequest {
    AssetReference prefab{};
    std::string name{"Prefab"};
    Transform transform{};
    EntityHandle parent{};
    std::vector<PropertyOverride> overrides;
};

/** Identifies a queued spawn request. */
struct SpawnToken {
    std::uint64_t id{};

    /** @return True when the token was issued by a spawn call. */
    [[nodiscard]] bool valid() const noexcept {
        return id != 0;
    }
};

/** The progress of a spawn request. */
enum class SpawnState : std::uint8_t { Pending, Succeeded, Failed };

/** The state of a spawn request with the spawned root or a failure message. */
struct SpawnResult {
    SpawnState state{SpawnState::Pending};
    EntityHandle root{};
    std::string message;
};

/** Loads a scene and runs its behaviours, events, spawns and structural
 * changes. */
class SceneRuntime final {
  public:
    /** @brief Binds the runtime to a scene, asset library and component
     * registry, which must outlive it. */
    SceneRuntime(Scene& scene, AssetLibrary& assets,
                 const ComponentRegistry& registry);
    /** @brief Tears down every behaviour. */
    ~SceneRuntime();

    /** @brief Copying is disabled. */
    SceneRuntime(const SceneRuntime&) = delete;
    /** @brief Copy assignment is disabled. */
    SceneRuntime& operator=(const SceneRuntime&) = delete;

    /** @return The scene being run. */
    [[nodiscard]] Scene& scene() const noexcept;
    /** @return The asset library. */
    [[nodiscard]] AssetLibrary& assets() const noexcept;
    /** @return The component registry. */
    [[nodiscard]] const ComponentRegistry& registry() const noexcept;

    /** @brief Replaces the loaded scene with the asset, recording diagnostics
     * and an error on failure. */
    void load(const SceneAsset& asset);
    /** @brief Validates the asset and loads it at the next structural boundary.
     */
    void queue_scene(SceneAsset asset);
    /** @brief Tears down behaviours, destroys the realized and spawned entities
     * and clears events. */
    void unload();
    /** @return True when a scene is loaded. */
    [[nodiscard]] bool loaded() const noexcept;
    /** @return The last load failure, empty when none occurred. */
    [[nodiscard]] const std::string& error() const noexcept;
    /** @return Validation and realization messages from loading. */
    [[nodiscard]] std::span<const std::string> diagnostics() const noexcept;

    /**
     * @brief Queues a prefab spawn that happens at the next structural
     * boundary.
     * @return A token for spawn_result().
     */
    [[nodiscard]] SpawnToken spawn(SpawnRequest request);
    /** @return The state of the spawn, or a failure for an unknown token. */
    [[nodiscard]] SpawnResult spawn_result(SpawnToken token) const;
    /** @brief Queues the entity's destruction for the next structural boundary.
     */
    void queue_destroy(EntityHandle entity);

    /** @brief Runs the active behaviours' fixed update. */
    void fixed_update(const FixedFrameInfo& frame);
    /** @brief Collects physics and destruction events and delivers them to
     * subscribed behaviours. */
    void after_physics_step();
    /** @brief Refreshes activation, advances animations when enabled, delivers
     * animation events and runs behaviour updates. */
    void update(const FrameInfo& frame);
    /** @brief Applies queued destruction, spawns and scene replacement. */
    void structural_boundary();

    /** @return The behaviour of the component with that Guid, or null. */
    [[nodiscard]] Behavior* find_behavior(Guid component) const noexcept;
    /**
     * @return The entity's only behaviour of the type, or null.
     * @throws std::runtime_error When the entity has several of that type.
     */
    [[nodiscard]] Behavior* find_behavior(EntityHandle entity,
                                          std::string_view type) const;
    /** @return Every behaviour of the type on the entity. */
    [[nodiscard]] std::vector<Behavior*>
    find_behaviors(EntityHandle entity, std::string_view type) const;

    /** @brief Delivers contact events to the behaviour; repeated calls have no
     * further effect. */
    void subscribe_contacts(Behavior& behavior);
    /** @brief Delivers voxel destruction events to the behaviour; repeated
     * calls have no further effect. */
    void subscribe_voxel_destruction(Behavior& behavior);
    /** @brief Delivers animation events to the behaviour; repeated calls have
     * no further effect. */
    void subscribe_animation_events(Behavior& behavior);

    /** @return The contact events of the latest physics step. */
    [[nodiscard]] std::span<const ContactEvent> contacts() const noexcept;
    /** @return The voxel destruction events of the latest physics step. */
    [[nodiscard]] std::span<const VoxelDestructionEvent>
    destructions() const noexcept;
    /** @return The animation events fired in the latest update. */
    [[nodiscard]] std::span<const AnimationEvent>
    animation_events() const noexcept;
    /** @return The animation status changes of the latest update. */
    [[nodiscard]] std::span<const AnimationStatusEvent>
    animation_status_events() const noexcept;

    /** @brief Enables or disables advancing animations in update(). */
    void set_animating(bool animating) noexcept;
    /** @return True when animations advance. */
    [[nodiscard]] bool animating() const noexcept;
    /** @brief Enables or disables particle playback. */
    void set_playing_particles(bool playing) noexcept;
    /** @return True when particles play. */
    [[nodiscard]] bool playing_particles() const noexcept;

  private:
    friend class Behavior;

    /** @brief Tells the runtime that a behaviour was enabled or disabled. */
    void set_slot_enabled(std::uint64_t slot, bool enabled) noexcept;

    struct Impl;
    std::unique_ptr<Impl> impl_;
};

} // namespace voxel
