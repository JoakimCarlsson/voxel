#pragma once

#include <string>
#include <string_view>
#include <voxel/component_type.hpp>
#include <voxel/engine_events.hpp>
#include <voxel/guid.hpp>
#include <voxel/handle.hpp>
#include <voxel/property.hpp>

namespace voxel {

class Scene;
class SceneRuntime;
struct FrameInfo;
struct FixedFrameInfo;

class Behavior {
  public:
    Behavior() = default;
    virtual ~Behavior() = default;

    Behavior(const Behavior&) = delete;
    Behavior& operator=(const Behavior&) = delete;

    virtual void apply_property(std::string_view key,
                                const PropertyValue& value);
    virtual void apply_entity(std::string_view key, EntityHandle target);
    virtual void apply_component(std::string_view key, EntityHandle owner,
                                 Guid component);
    [[nodiscard]] virtual bool validate(std::string& error) const;
    virtual void initialize();
    virtual void enable();
    virtual void disable();
    virtual void fixed_update(const FixedFrameInfo& frame);
    virtual void update(const FrameInfo& frame);
    virtual void contact(const ContactEvent& event);
    virtual void voxel_destruction(const VoxelDestructionEvent& event);
    virtual void animation_event(const AnimationEvent& event);
    virtual void animation_status(const AnimationStatusEvent& event);
    virtual void destroy();

    [[nodiscard]] Scene& scene() const noexcept;
    [[nodiscard]] SceneRuntime& runtime() const noexcept;
    [[nodiscard]] EntityHandle entity() const noexcept;
    [[nodiscard]] Guid component_id() const noexcept;
    [[nodiscard]] bool enabled() const noexcept;
    void set_enabled(bool enabled) noexcept;

  private:
    friend class SceneRuntime;

    Scene* scene_{};
    SceneRuntime* runtime_{};
    EntityHandle entity_{};
    Guid component_{};
    bool enabled_{true};
    bool initialized_{false};
    bool active_{false};
};

class BehaviorRegistrar final {
  public:
    BehaviorRegistrar(ComponentTypeDescriptor type, BehaviorFactory factory);
    ~BehaviorRegistrar() = default;

    BehaviorRegistrar(const BehaviorRegistrar&) = delete;
    BehaviorRegistrar& operator=(const BehaviorRegistrar&) = delete;
    BehaviorRegistrar(BehaviorRegistrar&&) = delete;
    BehaviorRegistrar& operator=(BehaviorRegistrar&&) = delete;
};

} // namespace voxel
