#include <utility>
#include <voxel/behavior.hpp>
#include <voxel/scene_runtime.hpp>

namespace voxel {

void Behavior::apply_property(std::string_view, const PropertyValue&) {}

void Behavior::apply_entity(std::string_view, EntityHandle) {}

void Behavior::apply_component(std::string_view, EntityHandle, Guid) {}

bool Behavior::validate(std::string&) const {
    return true;
}

void Behavior::initialize() {}

void Behavior::enable() {}

void Behavior::disable() {}

void Behavior::fixed_update(const FixedFrameInfo&) {}

void Behavior::update(const FrameInfo&) {}

void Behavior::contact(const ContactEvent&) {}

void Behavior::voxel_destruction(const VoxelDestructionEvent&) {}

void Behavior::animation_event(const AnimationEvent&) {}

void Behavior::animation_status(const AnimationStatusEvent&) {}

void Behavior::destroy() {}

Scene& Behavior::scene() const noexcept {
    return *scene_;
}

SceneRuntime& Behavior::runtime() const noexcept {
    return *runtime_;
}

EntityHandle Behavior::entity() const noexcept {
    return entity_;
}

Guid Behavior::component_id() const noexcept {
    return component_;
}

bool Behavior::enabled() const noexcept {
    return enabled_;
}

void Behavior::set_enabled(bool enabled) noexcept {
    enabled_ = enabled;
    if (runtime_ != nullptr) {
        runtime_->set_slot_enabled(slot_, enabled);
    }
}

BehaviorRegistrar::BehaviorRegistrar(ComponentTypeDescriptor type,
                                     BehaviorFactory factory) {
    component_registry().add_behavior(std::move(type), std::move(factory));
}

} // namespace voxel
