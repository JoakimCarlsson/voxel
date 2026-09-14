#pragma once

#include "document/document.hpp"

#include <string>
#include <utility>
#include <voxel/component_type.hpp>
#include <voxel/entity_document.hpp>

namespace voxel::editor::test {

[[nodiscard]] inline ComponentRegistry& registry() {
    static ComponentRegistry value = [] {
        ComponentRegistry created;
        register_builtin_component_types(created);
        return created;
    }();
    return value;
}

struct TwoEntities {
    EntityDocument content;
    Guid parent{};
    Guid child{};
};

[[nodiscard]] inline TwoEntities two_entities() {
    TwoEntities made;
    EntityRecord parent = make_entity("Parent");
    EntityRecord child = make_entity("Child");
    child.parent = parent.id;
    made.parent = parent.id;
    made.child = child.id;
    made.content.entities.push_back(std::move(parent));
    made.content.entities.push_back(std::move(child));
    return made;
}

[[nodiscard]] inline Document scene_document() {
    SceneAsset asset;
    asset.content = two_entities().content;
    return Document::scene("scenes/level.scene", std::move(asset));
}

} // namespace voxel::editor::test
