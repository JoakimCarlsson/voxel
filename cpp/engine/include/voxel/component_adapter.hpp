#pragma once

#include <optional>
#include <voxel/entity_document.hpp>
#include <voxel/handle.hpp>
#include <voxel/math.hpp>

namespace voxel {

class AssetLibrary;
class Scene;

/** @brief Everything an adapter needs to realize one component. */
struct ComponentContext {
    Scene& scene;
    AssetLibrary& assets;
    EntityHandle entity;
    const EntityRecord& owner;
    const ComponentRecord& record;
};

/** @brief Realizes a component record as scene state. */
class ComponentAdapter {
  public:
    /** @brief Creates an adapter. */
    ComponentAdapter() = default;
    /** @brief Destroys the adapter. */
    virtual ~ComponentAdapter() = default;

    ComponentAdapter(const ComponentAdapter&) = delete;
    ComponentAdapter& operator=(const ComponentAdapter&) = delete;

    /**
     * @brief Creates the scene objects for a component.
     * @param context Component and its entity.
     */
    virtual void create(const ComponentContext& context) const = 0;
    /**
     * @brief Applies changed record values to existing scene objects.
     * @param context Component and its entity.
     */
    virtual void apply(const ComponentContext& context) const = 0;
    /**
     * @brief Removes the scene objects of a component.
     * @param scene Scene holding the objects.
     * @param entity Entity that owned the component.
     */
    virtual void remove(Scene& scene, EntityHandle entity) const = 0;

    /**
     * @brief Computes the local bounds a component contributes.
     * @param assets Asset library.
     * @param record Component record.
     * @return Bounds, or nothing when the component has none.
     */
    [[nodiscard]] virtual std::optional<Aabb>
    local_bounds(AssetLibrary& assets, const ComponentRecord& record) const;
};

} // namespace voxel
