#pragma once

#include <cstddef>
#include <cstdint>
#include <optional>
#include <span>
#include <stdexcept>
#include <unordered_map>
#include <vector>
#include <voxel/handle.hpp>
#include <voxel/math.hpp>
#include <voxel/scene_change.hpp>
#include <voxel/ui_node.hpp>

/*
 * The boundary to the Rust component bookkeeping of a scene: which components
 * each entity has, which entity owns each component, the change log and the
 * counter that names generated entities. The table is named by a nonzero token
 * and lives in Rust; the components themselves stay in their pools. The
 * functions mirror those in
 * `engine/rust/voxel_native/src/ffi/components.rs`.
 */

extern "C" {

/** A generational handle; mirrors Handle<Tag>. */
struct VoxelComponentHandle {
    std::uint32_t index;
    std::uint32_t generation;
};

/** @brief Creates a table; returns its token, zero on failure. */
std::uint64_t voxel_components_create();
/** @brief Destroys a table. */
void voxel_components_destroy(std::uint64_t table);
/** @brief Starts tracking an entity. */
void voxel_components_add_entity(std::uint64_t table,
                                 VoxelComponentHandle entity);
/** @brief Stops tracking an entity. */
void voxel_components_remove_entity(std::uint64_t table,
                                    VoxelComponentHandle entity);
/** @brief Writes one handle per kind; nonzero when the entity is tracked. */
std::uint32_t voxel_components_all(std::uint64_t table,
                                   VoxelComponentHandle entity,
                                   VoxelComponentHandle* handles);
/** @brief Reads the component of a kind; nonzero when the entity is tracked. */
std::uint32_t voxel_components_get(std::uint64_t table,
                                   VoxelComponentHandle entity,
                                   std::uint32_t kind,
                                   VoxelComponentHandle* handle);
/** @brief Sets the component of a kind; nonzero when the entity is tracked. */
std::uint32_t voxel_components_set(std::uint64_t table,
                                   VoxelComponentHandle entity,
                                   std::uint32_t kind,
                                   VoxelComponentHandle handle);
/** @brief Clears the component of a kind when it is the given one. */
void voxel_components_clear_if(std::uint64_t table, VoxelComponentHandle entity,
                               std::uint32_t kind, VoxelComponentHandle handle);
/** @brief Records the owner of a component. */
void voxel_components_set_owner(std::uint64_t table, std::uint32_t kind,
                                VoxelComponentHandle component,
                                VoxelComponentHandle owner);
/** @brief Forgets the owner of a component. */
void voxel_components_clear_owner(std::uint64_t table, std::uint32_t kind,
                                  VoxelComponentHandle component);
/** @brief Reads the owner of a component. */
VoxelComponentHandle voxel_components_owner(std::uint64_t table,
                                            std::uint32_t kind,
                                            VoxelComponentHandle component);
/** @brief Appends a numbered entry to the change log. */
void voxel_components_record(std::uint64_t table, std::uint8_t kind,
                             VoxelComponentHandle entity,
                             VoxelComponentHandle related,
                             std::uint8_t component_kind,
                             VoxelComponentHandle component);
/** @brief Writes the change log; returns how many entries there are. */
std::size_t voxel_components_changes(std::uint64_t table,
                                     voxel::SceneChange* changes,
                                     std::size_t capacity);
/** @brief Empties the change log. */
void voxel_components_clear_changes(std::uint64_t table);
/** @brief The revision of the change log. */
std::uint64_t voxel_components_revision(std::uint64_t table);
/** @brief The number of the latest change. */
std::uint64_t voxel_components_sequence(std::uint64_t table);
/** @brief The next number for naming a generated entity. */
std::uint64_t voxel_components_next_name(std::uint64_t table);
/** @brief Records the latest pose of a rigid body. */
void voxel_components_record_pose(std::uint64_t table,
                                  VoxelComponentHandle body,
                                  voxel::Vec3 position, voxel::Quat rotation);
/** @brief Forgets the poses of a rigid body. */
void voxel_components_clear_pose(std::uint64_t table,
                                 VoxelComponentHandle body);
/** @brief Writes the transform between the two latest poses of a rigid body;
 * nonzero when poses are recorded. */
std::uint32_t voxel_components_interpolated_pose(std::uint64_t table,
                                                 VoxelComponentHandle body,
                                                 float fraction,
                                                 voxel::Transform* transform);

} // extern "C"

namespace voxel {

static_assert(sizeof(SceneChange) == 40);
static_assert(sizeof(VoxelComponentHandle) == sizeof(EntityHandle));

/** The kinds of component an entity holds one of. */
enum class ComponentSlot : std::uint8_t {
    Camera,
    VoxelGrid,
    VoxelBody,
    DirectionalLight,
    PointLight,
    SpotLight,
    RigidBody,
    StaticBody,
    AudioSource,
    AudioListener,
    AudioZone,
    AnimationPlayer,
    ParticleEmitter,
};

class SceneComponents;

/**
 * @brief Converts a handle to its C layout.
 * @param handle Handle to convert.
 */
template <class Tag>
[[nodiscard]] inline VoxelComponentHandle to_c(Handle<Tag> handle) noexcept {
    return VoxelComponentHandle{handle.index, handle.generation};
}

/** The component of one kind that an entity has, read and written in Rust. */
template <class Tag> class ComponentField final {
  public:
    /**
     * @brief Names the field of an entity.
     * @param table Table that holds it.
     * @param entity Entity the component belongs to.
     * @param slot Kind of the component.
     */
    ComponentField(const SceneComponents& table, EntityHandle entity,
                   ComponentSlot slot) noexcept
        : table_{&table}, entity_{entity}, slot_{slot} {}

    ComponentField(const ComponentField&) = default;
    ComponentField& operator=(const ComponentField&) = delete;

    /** @brief Sets the component. */
    const ComponentField& operator=(Handle<Tag> handle) const;
    /** @return The component, an invalid handle when there is none. */
    [[nodiscard]] operator Handle<Tag>() const;
    /** @return True when the entity has the component. */
    [[nodiscard]] bool valid() const {
        return static_cast<Handle<Tag>>(*this).valid();
    }

  private:
    const SceneComponents* table_;
    EntityHandle entity_;
    ComponentSlot slot_;
};

/** The built-in components of one entity, read and written through the table.
 */
class ComponentSet final {
  public:
    /**
     * @brief Names the components of an entity.
     * @param table Table that holds them.
     * @param entity Entity the components belong to.
     */
    ComponentSet(const SceneComponents& table, EntityHandle entity) noexcept
        : camera{table, entity, ComponentSlot::Camera},
          voxel_grid{table, entity, ComponentSlot::VoxelGrid},
          voxel_body{table, entity, ComponentSlot::VoxelBody},
          directional_light{table, entity, ComponentSlot::DirectionalLight},
          point_light{table, entity, ComponentSlot::PointLight},
          spot_light{table, entity, ComponentSlot::SpotLight},
          rigid_body{table, entity, ComponentSlot::RigidBody},
          static_body{table, entity, ComponentSlot::StaticBody},
          audio_source{table, entity, ComponentSlot::AudioSource},
          audio_listener{table, entity, ComponentSlot::AudioListener},
          audio_zone{table, entity, ComponentSlot::AudioZone},
          animation_player{table, entity, ComponentSlot::AnimationPlayer},
          particle_emitter{table, entity, ComponentSlot::ParticleEmitter},
          table_{&table}, entity_{entity} {}

    ComponentField<CameraTag> camera;
    ComponentField<VoxelGridTag> voxel_grid;
    ComponentField<VoxelBodyTag> voxel_body;
    ComponentField<DirectionalLightTag> directional_light;
    ComponentField<PointLightTag> point_light;
    ComponentField<SpotLightTag> spot_light;
    ComponentField<RigidBodyTag> rigid_body;
    ComponentField<StaticBodyTag> static_body;
    ComponentField<AudioSourceTag> audio_source;
    ComponentField<AudioListenerTag> audio_listener;
    ComponentField<AudioZoneTag> audio_zone;
    ComponentField<AnimationPlayerTag> animation_player;
    ComponentField<ParticleEmitterTag> particle_emitter;

    /** @return The control the entity has, or an empty handle. */
    [[nodiscard]] ui::Node ui_node() const;
    /** @brief Sets the control of the entity. */
    void set_ui_node(ui::Node node) const;

  private:
    const SceneComponents* table_;
    EntityHandle entity_;
};

/** Pointer-like access to the components of an entity that may not be live. */
class ComponentSetPtr final {
  public:
    /**
     * @brief Names the components of an entity.
     * @param set Components of the entity.
     * @param tracked Whether the entity is tracked.
     */
    ComponentSetPtr(ComponentSet set, bool tracked) noexcept
        : set_{set}, tracked_{tracked} {}

    /** @return The components, which read as empty when the entity is not
     * tracked. */
    [[nodiscard]] const ComponentSet* operator->() const noexcept {
        return &set_;
    }
    /** @return The components. */
    [[nodiscard]] const ComponentSet& operator*() const noexcept {
        return set_;
    }
    /** @return True when the entity is not tracked. */
    [[nodiscard]] friend bool operator==(const ComponentSetPtr& pointer,
                                         std::nullptr_t) noexcept {
        return !pointer.tracked_;
    }

  private:
    ComponentSet set_;
    bool tracked_;
};

/** The bookkeeping of a scene's components, kept in Rust. */
class SceneComponents final {
  public:
    /** @brief Creates an empty table.
     * @throws std::runtime_error If the Rust table cannot be created. */
    SceneComponents();
    ~SceneComponents();
    SceneComponents(const SceneComponents&) = delete;
    SceneComponents& operator=(const SceneComponents&) = delete;
    SceneComponents(SceneComponents&&) = delete;
    SceneComponents& operator=(SceneComponents&&) = delete;

    /** @brief Starts tracking an entity. */
    void add(EntityHandle entity) const;
    /** @brief Stops tracking an entity and drops its control. */
    void remove(EntityHandle entity);
    /** @return The components of the entity, or nothing when it is not live. */
    [[nodiscard]] ComponentSetPtr find(EntityHandle entity) const;
    /**
     * @return The components of the entity.
     * @throws std::out_of_range When the entity is not live.
     */
    [[nodiscard]] ComponentSet at(EntityHandle entity) const;
    /** @return The component of a kind, an invalid handle when there is none.
     */
    template <class Tag>
    [[nodiscard]] Handle<Tag> get(EntityHandle entity,
                                  ComponentSlot slot) const {
        VoxelComponentHandle found{};
        voxel_components_get(token_, to_c(entity),
                             static_cast<std::uint32_t>(slot), &found);
        return Handle<Tag>{found.index, found.generation};
    }
    /** @brief Sets the component of a kind of a tracked entity. */
    template <class Tag>
    void set(EntityHandle entity, ComponentSlot slot,
             Handle<Tag> handle) const {
        voxel_components_set(token_, to_c(entity),
                             static_cast<std::uint32_t>(slot), to_c(handle));
    }
    /** @brief Clears the component of a kind when it is the given one. */
    template <class Tag>
    void clear_if(EntityHandle entity, ComponentSlot slot,
                  Handle<Tag> handle) const {
        voxel_components_clear_if(token_, to_c(entity),
                                  static_cast<std::uint32_t>(slot),
                                  to_c(handle));
    }
    /** @brief Records the owner of a component. */
    template <class Tag>
    void set_owner(ComponentSlot slot, Handle<Tag> component,
                   EntityHandle owner) const {
        voxel_components_set_owner(token_, static_cast<std::uint32_t>(slot),
                                   to_c(component), to_c(owner));
    }
    /** @brief Forgets the owner of a component. */
    template <class Tag>
    void clear_owner(ComponentSlot slot, Handle<Tag> component) const {
        voxel_components_clear_owner(token_, static_cast<std::uint32_t>(slot),
                                     to_c(component));
    }
    /** @return The owner of a component, an invalid handle when unknown. */
    template <class Tag>
    [[nodiscard]] EntityHandle owner(ComponentSlot slot,
                                     Handle<Tag> component) const {
        const VoxelComponentHandle found = voxel_components_owner(
            token_, static_cast<std::uint32_t>(slot), to_c(component));
        return EntityHandle{found.index, found.generation};
    }
    /** @brief Appends a numbered entry to the change log. */
    void record(SceneChangeKind kind, EntityHandle entity, EntityHandle related,
                SceneComponentRef component) const;
    /** @return The changes since the log was last cleared. */
    [[nodiscard]] std::span<const SceneChange> changes() const;
    /** @brief Empties the change log. */
    void clear_changes() const;
    /** @return The number of the latest change. */
    [[nodiscard]] std::uint64_t sequence() const;
    /** @return The next number for naming a generated entity. */
    [[nodiscard]] std::uint64_t next_name() const;
    /** @brief Records the latest pose of a rigid body; the first record sets
     * the previous pose equal to it. */
    void record_pose(RigidBodyHandle body, const Pose& pose) const;
    /** @brief Forgets the poses of a rigid body. */
    void clear_pose(RigidBodyHandle body) const;
    /**
     * @brief Interpolates between the two latest poses of a rigid body.
     * @param body Body to look up.
     * @param fraction Fraction of the way from the previous pose.
     * @return The transform, or nothing when no pose is recorded.
     */
    [[nodiscard]] std::optional<Transform>
    interpolated_pose(RigidBodyHandle body, float fraction) const;
    /** @return The control of an entity, or an empty handle. */
    [[nodiscard]] ui::Node ui_node(EntityHandle entity) const;
    /** @brief Sets the control of an entity; an empty handle forgets it. */
    void set_ui_node(EntityHandle entity, ui::Node node) const;

  private:
    std::uint64_t token_{};
    mutable std::vector<SceneChange> changes_;
    mutable std::uint64_t changes_revision_{~std::uint64_t{}};
    mutable std::unordered_map<std::uint64_t, ui::Node> controls_;
};

/**
 * @brief Names the owners of the components of one kind.
 * @tparam Tag Tag of the component handles.
 */
template <class Tag> class ComponentOwners final {
  public:
    /**
     * @brief Names the owners of a kind in a table.
     * @param table Table that holds them.
     * @param slot Kind of the components.
     */
    ComponentOwners(const SceneComponents& table, ComponentSlot slot) noexcept
        : table_{&table}, slot_{slot} {}

    /** @brief Records the owner of a component. */
    void set(Handle<Tag> handle, EntityHandle owner) const {
        table_->set_owner(slot_, handle, owner);
    }
    /** @brief Forgets the owner of a component; stale handles are ignored. */
    void clear(Handle<Tag> handle) const {
        table_->clear_owner(slot_, handle);
    }
    /** @return The owning entity, or an invalid handle if unknown. */
    [[nodiscard]] EntityHandle owner(Handle<Tag> handle) const {
        return table_->owner(slot_, handle);
    }

  private:
    const SceneComponents* table_;
    ComponentSlot slot_;
};

template <class Tag>
const ComponentField<Tag>&
ComponentField<Tag>::operator=(Handle<Tag> handle) const {
    table_->set(entity_, slot_, handle);
    return *this;
}

template <class Tag> ComponentField<Tag>::operator Handle<Tag>() const {
    return table_->get<Tag>(entity_, slot_);
}

} // namespace voxel
