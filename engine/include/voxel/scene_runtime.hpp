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

struct SpawnRequest {
    AssetReference prefab{};
    std::string name{"Prefab"};
    Transform transform{};
    EntityHandle parent{};
    std::vector<PropertyOverride> overrides;
};

struct SpawnToken {
    std::uint64_t id{};

    [[nodiscard]] bool valid() const noexcept {
        return id != 0;
    }
};

enum class SpawnState : std::uint8_t { Pending, Succeeded, Failed };

struct SpawnResult {
    SpawnState state{SpawnState::Pending};
    EntityHandle root{};
    std::string message;
};

class SceneRuntime final {
  public:
    SceneRuntime(Scene& scene, AssetLibrary& assets,
                 const ComponentRegistry& registry);
    ~SceneRuntime();

    SceneRuntime(const SceneRuntime&) = delete;
    SceneRuntime& operator=(const SceneRuntime&) = delete;

    [[nodiscard]] Scene& scene() const noexcept;
    [[nodiscard]] AssetLibrary& assets() const noexcept;
    [[nodiscard]] const ComponentRegistry& registry() const noexcept;

    void load(const SceneAsset& asset);
    void queue_scene(SceneAsset asset);
    void unload();
    [[nodiscard]] bool loaded() const noexcept;
    [[nodiscard]] const std::string& error() const noexcept;
    [[nodiscard]] std::span<const std::string> diagnostics() const noexcept;

    [[nodiscard]] SpawnToken spawn(SpawnRequest request);
    [[nodiscard]] SpawnResult spawn_result(SpawnToken token) const;
    void queue_destroy(EntityHandle entity);

    void fixed_update(const FixedFrameInfo& frame);
    void after_physics_step();
    void update(const FrameInfo& frame);
    void structural_boundary();

    [[nodiscard]] Behavior* find_behavior(Guid component) const noexcept;
    [[nodiscard]] Behavior* find_behavior(EntityHandle entity,
                                          std::string_view type) const;
    [[nodiscard]] std::vector<Behavior*>
    find_behaviors(EntityHandle entity, std::string_view type) const;

    void subscribe_contacts(Behavior& behavior);
    void subscribe_voxel_destruction(Behavior& behavior);
    void subscribe_animation_events(Behavior& behavior);

    [[nodiscard]] std::span<const ContactEvent> contacts() const noexcept;
    [[nodiscard]] std::span<const VoxelDestructionEvent>
    destructions() const noexcept;
    [[nodiscard]] std::span<const AnimationEvent>
    animation_events() const noexcept;
    [[nodiscard]] std::span<const AnimationStatusEvent>
    animation_status_events() const noexcept;

    void set_animating(bool animating) noexcept;
    [[nodiscard]] bool animating() const noexcept;
    void set_playing_particles(bool playing) noexcept;
    [[nodiscard]] bool playing_particles() const noexcept;

  private:
    struct Impl;
    std::unique_ptr<Impl> impl_;
};

} // namespace voxel
