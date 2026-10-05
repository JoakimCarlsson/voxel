#pragma once

#include <cstdint>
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

/** @brief Base class for game logic attached to an entity as a component. */
class Behavior {
  public:
    /** @brief Creates a behavior. */
    Behavior() = default;
    /** @brief Destroys the behavior. */
    virtual ~Behavior() = default;

    Behavior(const Behavior&) = delete;
    Behavior& operator=(const Behavior&) = delete;

    /**
     * @brief Receives an authored property value.
     * @param key Property key.
     * @param value Property value.
     */
    virtual void apply_property(std::string_view key,
                                const PropertyValue& value);
    /**
     * @brief Receives an authored entity reference.
     * @param key Property key.
     * @param target Referenced entity.
     */
    virtual void apply_entity(std::string_view key, EntityHandle target);
    /**
     * @brief Receives an authored component reference.
     * @param key Property key.
     * @param owner Entity owning the component.
     * @param component Component identifier.
     */
    virtual void apply_component(std::string_view key, EntityHandle owner,
                                 Guid component);
    /**
     * @brief Checks the applied properties before initialization.
     * @param error Receives the failure reason.
     * @return True when valid.
     */
    [[nodiscard]] virtual bool validate(std::string& error) const;
    /** @brief Called once before the first enable. */
    virtual void initialize();
    /** @brief Called when the behavior becomes active. */
    virtual void enable();
    /** @brief Called when the behavior stops being active. */
    virtual void disable();
    /**
     * @brief Called once per fixed physics step.
     * @param frame Fixed step timing.
     */
    virtual void fixed_update(const FixedFrameInfo& frame);
    /**
     * @brief Called once per rendered frame.
     * @param frame Frame timing.
     */
    virtual void update(const FrameInfo& frame);
    /**
     * @brief Called for a contact involving this entity.
     * @param event Contact details.
     */
    virtual void contact(const ContactEvent& event);
    /**
     * @brief Called when voxel destruction affects this entity.
     * @param event Destruction details.
     */
    virtual void voxel_destruction(const VoxelDestructionEvent& event);
    /**
     * @brief Called when an animation event fires on this entity.
     * @param event Event details.
     */
    virtual void animation_event(const AnimationEvent& event);
    /**
     * @brief Called when an animation starts or finishes on this entity.
     * @param event Status details.
     */
    virtual void animation_status(const AnimationStatusEvent& event);
    /** @brief Called once before the behavior is destroyed. */
    virtual void destroy();

    /**
     * @brief Returns the owning scene.
     * @return The scene.
     */
    [[nodiscard]] Scene& scene() const noexcept;
    /**
     * @brief Returns the owning runtime.
     * @return The runtime.
     */
    [[nodiscard]] SceneRuntime& runtime() const noexcept;
    /**
     * @brief Returns the owning entity.
     * @return Entity handle.
     */
    [[nodiscard]] EntityHandle entity() const noexcept;
    /**
     * @brief Returns the identifier of the component this behavior implements.
     * @return Component identifier.
     */
    [[nodiscard]] Guid component_id() const noexcept;
    /**
     * @brief Tells whether the behavior is enabled.
     * @return True when enabled.
     */
    [[nodiscard]] bool enabled() const noexcept;
    /**
     * @brief Enables or disables the behavior.
     * @param enabled True to enable.
     */
    void set_enabled(bool enabled) noexcept;

  private:
    friend class SceneRuntime;

    Scene* scene_{};
    SceneRuntime* runtime_{};
    EntityHandle entity_{};
    Guid component_{};
    std::uint64_t slot_{};
    bool enabled_{true};
    bool initialized_{false};
    bool active_{false};
};

/** @brief Registers a behavior type at static initialization. */
class BehaviorRegistrar final {
  public:
    /**
     * @brief Registers a behavior component type with the global registry.
     * @param type Component type descriptor.
     * @param factory Creates a behavior instance.
     */
    BehaviorRegistrar(ComponentTypeDescriptor type, BehaviorFactory factory);
    /** @brief Destroys the registrar. */
    ~BehaviorRegistrar() = default;

    BehaviorRegistrar(const BehaviorRegistrar&) = delete;
    BehaviorRegistrar& operator=(const BehaviorRegistrar&) = delete;
    BehaviorRegistrar(BehaviorRegistrar&&) = delete;
    BehaviorRegistrar& operator=(BehaviorRegistrar&&) = delete;
};

} // namespace voxel
