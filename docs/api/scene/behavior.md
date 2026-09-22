# Behavior

```cpp
#include <voxel/behavior.hpp>
```

A compiled C++ gameplay component, supplied by the game and created by the
[`SceneRuntime`](scene-runtime.md) from a registered factory. Its authored
properties and references are applied before it is initialised, so
initialisation always sees a complete hierarchy.

## Lifecycle

```text
construct -> apply properties -> resolve references -> validate batch
          -> initialize (once) -> enable/disable follow activation
          -> fixed_update / update while initialised and enabled
          -> disable -> destroy
```

Constructors have no scene side effects. Initialisation does not imply that
another behaviour has initialised; cross-object work begins after the batch
barrier, which is why a typed lookup belongs in `initialize` and a call to the
result belongs in an update.

## Overrides

| Method | Notes |
| --- | --- |
| `void apply_property(std::string_view key, const PropertyValue& value)` | Every non-reference property. |
| `void apply_entity(std::string_view key, EntityHandle target)` | An entity reference, already resolved. Invalid when it could not be resolved. |
| `void apply_component(std::string_view key, EntityHandle owner, Guid component)` | A component reference; look the behaviour up in `initialize`. |
| `bool validate(std::string& error) const` | Returning false rolls the whole batch back with that message. |
| `void initialize()` | Called once, in entity handle order then component id order. |
| `void enable()`, `void disable()` | Follow effective entity activation and the behaviour's own enabled flag. |
| `void fixed_update(const FixedFrameInfo& frame)` | Inside the simulation gate, before physics steps. |
| `void update(const FrameInfo& frame)` | Once per rendered frame. |
| `void contact(const ContactEvent& event)` | Delivered only after `SceneRuntime::subscribe_contacts`. |
| `void voxel_destruction(const VoxelDestructionEvent& event)` | Delivered only after `SceneRuntime::subscribe_voxel_destruction`. |
| `void animation_event(const AnimationEvent& event)` | Delivered only after `SceneRuntime::subscribe_animation_events`, before that frame's `update`. |
| `void animation_status(const AnimationStatusEvent& event)` | The same subscription; a clip started or finished. |
| `void destroy()` | The behaviour's own components are still readable; references to other objects must be checked. |

## Accessors

`scene()`, `runtime()`, `entity()`, `component_id()`, `enabled()` and
`set_enabled(bool)`.

## Example

```cpp
class Door final : public voxel::Behavior {
  public:
    void apply_property(std::string_view key,
                        const voxel::PropertyValue& value) override {
        if (key == "open_speed") {
            speed_ = value.number;
        }
    }

    void apply_entity(std::string_view key,
                      voxel::EntityHandle target) override {
        if (key == "panel") {
            panel_ = target;
        }
    }

    [[nodiscard]] bool validate(std::string& error) const override {
        if (!panel_.valid()) {
            error = "the door has no panel";
            return false;
        }
        return true;
    }

    void update(const voxel::FrameInfo& frame) override {
        if (!scene().has_entity(panel_)) {
            return;
        }
        // move the panel by speed_ * frame.delta_seconds
    }

  private:
    float speed_{1.5F};
    voxel::EntityHandle panel_{};
};
```

## `BehaviorRegistrar`

| Member | Notes |
| --- | --- |
| `BehaviorRegistrar(ComponentTypeDescriptor type, BehaviorFactory factory)` | Registers the type with the process registry. Neither copyable nor movable. |

Declaring one at namespace scope registers a behaviour as the program starts,
so a source file added to a project needs no entry in `main.cpp` and no header
of its own. This is what the editor's **New Behaviour** scaffolds, and it is
why adding a component to a project is one file and a build.

It works because a project compiles its sources straight into its executable,
where a static initialiser is never discarded. A behaviour placed in a static
library of its own would need the usual measures to keep it linked.

```cpp
namespace {

class Door final : public voxel::Behavior { ... };

[[nodiscard]] voxel::ComponentTypeDescriptor describe() { ... }

[[maybe_unused]] const voxel::BehaviorRegistrar registrar{
    describe(), [] { return std::make_unique<Door>(); }};

} // namespace
```

See also: [Scene runtime](scene-runtime.md),
[Component types](../authoring/component-type.md),
[Engine events](engine-events.md), [Project](../project.md).
