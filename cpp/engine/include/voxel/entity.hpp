#pragma once

#include <cstddef>
#include <cstdint>
#include <span>
#include <string>
#include <string_view>
#include <vector>
#include <voxel/handle.hpp>
#include <voxel/math.hpp>

namespace voxel {

/** @brief Counters of transform resolution work. */
struct TransformStats {
    std::size_t dirty{};
    std::uint64_t invalidated{};
    std::uint64_t resolved{};
    std::uint64_t synchronized{};
    std::size_t interpolated{};
};

/** @brief Initial state of an entity. */
struct EntityConfig {
    std::string name;
    Transform transform{};
    EntityHandle parent{};
    bool active{true};
};

/** @brief A node in the scene hierarchy. */
class Entity final {
  public:
    /**
     * @brief Creates an entity.
     * @param config Initial state.
     */
    explicit Entity(EntityConfig config);

    /**
     * @brief Returns the entity name.
     * @return Name.
     */
    [[nodiscard]] std::string_view name() const noexcept;
    /**
     * @brief Returns the local transform.
     * @return Transform relative to the parent.
     */
    [[nodiscard]] const Transform& transform() const noexcept;
    /**
     * @brief Returns the parent.
     * @return Parent handle, invalid for a root.
     */
    [[nodiscard]] EntityHandle parent() const noexcept;
    /**
     * @brief Returns the children.
     * @return View of child handles.
     */
    [[nodiscard]] std::span<const EntityHandle> children() const noexcept;
    /**
     * @brief Tells whether the entity is active itself.
     * @return True when active.
     */
    [[nodiscard]] bool active() const noexcept;
    /**
     * @brief Tells whether the entity and all its ancestors are active.
     * @return True when active in the hierarchy.
     */
    [[nodiscard]] bool active_in_hierarchy() const noexcept;
    /**
     * @brief Returns the groups the entity belongs to.
     * @return View of group names.
     */
    [[nodiscard]] std::span<const std::string> groups() const noexcept;

  private:
    friend class Scene;
    friend class EntityWorld;

    std::string name_;
    Transform transform_{};
    EntityHandle parent_{};
    std::vector<EntityHandle> children_;
    std::vector<std::string> groups_;
    bool active_{true};
    bool active_in_hierarchy_{true};
};

} // namespace voxel
