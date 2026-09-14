#pragma once

#include <optional>
#include <voxel/entity_document.hpp>
#include <voxel/handle.hpp>
#include <voxel/math.hpp>

namespace voxel {

class AssetLibrary;
class Scene;

struct ComponentContext {
    Scene& scene;
    AssetLibrary& assets;
    EntityHandle entity;
    const EntityRecord& owner;
    const ComponentRecord& record;
};

class ComponentAdapter {
  public:
    ComponentAdapter() = default;
    virtual ~ComponentAdapter() = default;

    ComponentAdapter(const ComponentAdapter&) = delete;
    ComponentAdapter& operator=(const ComponentAdapter&) = delete;

    virtual void create(const ComponentContext& context) const = 0;
    virtual void apply(const ComponentContext& context) const = 0;
    virtual void remove(Scene& scene, EntityHandle entity) const = 0;

    [[nodiscard]] virtual std::optional<Aabb>
    local_bounds(AssetLibrary& assets, const ComponentRecord& record) const;
};

} // namespace voxel
