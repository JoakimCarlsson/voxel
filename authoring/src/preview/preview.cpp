#include "preview/preview.hpp"

#include "document/document_edit.hpp"

#include <exception>
#include <voxel/component_adapter.hpp>

namespace voxel::authoring {

EnvironmentSettings editor_environment() {
    EnvironmentSettings settings{};
    settings.background_mode = BackgroundMode::Color;
    settings.background = Color{0.078F, 0.078F, 0.086F};
    settings.ambient_source = AmbientSource::Color;
    settings.ambient = Color{0.30F, 0.31F, 0.36F};
    settings.ambient_energy = 0.8F;
    return settings;
}

void apply_preview_environment(Scene& scene, const Document* document,
                               bool scene_lighting) {
    const bool authored = scene_lighting && document != nullptr &&
                          document->kind() == DocumentKind::Scene;
    apply_environment(authored ? document->settings().environment
                               : editor_environment(),
                      scene.environment());
}

Preview::Preview(AssetLibrary& assets, const ComponentRegistry& registry)
    : assets_{&assets}, registry_{&registry} {}

void Preview::rebuild(Scene& scene, const Document& document) {
    clear(scene);
    error_.clear();
    if (document.content().empty()) {
        built_ = true;
        return;
    }
    try {
        RealizeConfig config;
        config.name = document.title();
        const RealizeInput input{scene, *assets_, *registry_};
        realization_ = realize_document(input, document.content(), config);
        built_ = true;
    } catch (const std::exception& failure) {
        error_ = failure.what();
        clear(scene);
    }
}

void Preview::clear(Scene& scene) {
    if (realization_.root.valid()) {
        destroy_realization(scene, realization_);
    }
    realization_ = Realization{};
    built_ = false;
}

void Preview::sync_node(Scene& scene, const Document& document,
                        Guid node) const {
    const EntityHandle entity = entity_for(node);
    if (!entity.valid() || !scene.has_entity(entity)) {
        return;
    }
    if (const PrefabInstanceRecord* instance =
            find_instance(document.content(), node)) {
        scene.set_entity_transform(entity, instance->transform);
        scene.set_entity_name(entity, instance->name);
        scene.set_entity_active(entity, instance->active);
        return;
    }
    const EntityRecord* record = find_entity(document.content(), node);
    if (record == nullptr) {
        return;
    }
    scene.set_entity_transform(entity, record->transform);
    scene.set_entity_name(entity,
                          record->name.empty() ? "Entity" : record->name);
    scene.set_entity_active(entity, record->active);
    for (const ComponentRecord& component : record->components) {
        const ComponentAdapter* adapter = registry_->adapter(component.type);
        if (adapter == nullptr) {
            continue;
        }
        adapter->apply(
            ComponentContext{scene, *assets_, entity, *record, component});
    }
}

EntityHandle Preview::root() const noexcept {
    return realization_.root;
}

EntityHandle Preview::entity_for(Guid node) const noexcept {
    return realized_entity(realization_, {}, node);
}

Guid Preview::node_for(EntityHandle entity) const noexcept {
    for (const RealizedEntity& record : realization_.entities) {
        if (record.handle != entity) {
            continue;
        }
        return record.instances.empty() ? record.entity
                                        : record.instances.front();
    }
    return {};
}

const std::string& Preview::error() const noexcept {
    return error_;
}

bool Preview::built() const noexcept {
    return built_;
}

std::optional<Aabb> Preview::node_bounds(const Document& document,
                                         Guid node) const {
    if (!has_node(document.content(), node)) {
        return std::nullopt;
    }
    return transformed_bounds(
        node_global_transform(document.content(), node),
        node_local_bounds(*registry_, *assets_, document.content(), node));
}

std::optional<Aabb> Preview::document_bounds(const Document& document) const {
    std::optional<Aabb> result;
    for (const NodeRef& node : node_order(document.content())) {
        const std::optional<Aabb> bounds = node_bounds(document, node.id);
        if (!bounds.has_value()) {
            continue;
        }
        result = result.has_value() ? merge(*result, *bounds) : *bounds;
    }
    return result;
}

} // namespace voxel::authoring
