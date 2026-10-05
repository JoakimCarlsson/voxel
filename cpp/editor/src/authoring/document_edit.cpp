#include "authoring/document_edit.hpp"

#include "authoring/bridge.hpp"
#include "authoring/document.hpp"

#include <utility>

namespace voxel::authoring {
namespace {

/**
 * @brief Appends the address of a component.
 * @param out Request being built.
 * @param target Component to address.
 */
void put_target(ByteWriter& out, const ComponentTarget& target) {
    out.guid(target.entity);
    out.guid(target.component);
}

/**
 * @brief Reads the outcome of a component add or remove.
 * @param in Answer being read.
 * @return The edit, with its error set when the edit was refused.
 */
[[nodiscard]] ComponentEdit read_component_edit(ByteReader& in) {
    ComponentEdit edit;
    if (!read_outcome(in, edit.error)) {
        return edit;
    }
    edit.entity = get_entity_record(in);
    const std::size_t count = in.count();
    for (std::size_t index = 0; index < count; ++index) {
        edit.changed.push_back(in.string());
    }
    return edit;
}

/**
 * @brief Reads the outcome of an edit that answers with one identifier.
 * @param answer Answer bytes.
 * @param error Receives the failure description.
 * @return The identifier, or an invalid Guid on failure.
 */
[[nodiscard]] Guid read_guid_outcome(std::span<const std::uint8_t> answer,
                                     std::string& error) {
    ByteReader reader{answer};
    if (!read_outcome(reader, error)) {
        return Guid{};
    }
    return reader.guid();
}

} // namespace

ComponentEdit added_component(const EntityRecord& entity,
                              const ComponentTypeDescriptor& type,
                              const ComponentRegistry& registry) {
    ByteWriter request;
    put_entity_record(request, entity);
    request.string(type.key);
    put_registry(request, registry);
    const std::vector<std::uint8_t> answer =
        authoring_call(AuthoringOp::ComponentAdded, 0, 0, request);
    ByteReader reader{answer};
    return read_component_edit(reader);
}

ComponentEdit removed_component(const EntityRecord& entity, Guid component,
                                const ComponentRegistry& registry,
                                bool with_dependents) {
    ByteWriter request;
    put_entity_record(request, entity);
    request.guid(component);
    put_registry(request, registry);
    request.boolean(with_dependents);
    const std::vector<std::uint8_t> answer =
        authoring_call(AuthoringOp::ComponentRemoved, 0, 0, request);
    ByteReader reader{answer};
    return read_component_edit(reader);
}

std::vector<OverrideDiagnostic>
orphaned_overrides(const PrefabInstanceRecord& instance,
                   const EntityDocument& source,
                   const ComponentRegistry& registry) {
    ByteWriter request;
    put_instance_record(request, instance);
    put_document(request, source);
    put_registry(request, registry);
    const std::vector<std::uint8_t> answer =
        authoring_call(AuthoringOp::OrphanedOverrides, 0, 0, request);
    ByteReader reader{answer};
    const std::size_t count = reader.count();
    std::vector<OverrideDiagnostic> found;
    found.reserve(count);
    for (std::size_t index = 0; index < count; ++index) {
        OverrideDiagnostic diagnostic;
        diagnostic.value.entity = reader.guid();
        diagnostic.value.component = reader.guid();
        diagnostic.value.property = reader.string();
        diagnostic.value.value = get_property_value(reader);
        diagnostic.message = reader.string();
        found.push_back(std::move(diagnostic));
    }
    return found;
}

void set_instance_override(Document& document, Guid node,
                           const ComponentTarget& target,
                           const std::string& property,
                           const PropertyValue& value) {
    ByteWriter request;
    request.guid(node);
    put_target(request, target);
    request.string(property);
    put_property_value(request, value);
    document.edit(AuthoringOp::SetInstanceOverride, request);
}

void clear_instance_override(Document& document, Guid node,
                             const ComponentTarget& target,
                             const std::string& property) {
    ByteWriter request;
    request.guid(node);
    put_target(request, target);
    request.string(property);
    document.edit(AuthoringOp::ClearInstanceOverride, request);
}

void clear_instance_overrides(Document& document, Guid node) {
    ByteWriter request;
    request.guid(node);
    document.edit(AuthoringOp::ClearInstanceOverrides, request);
}

bool merge_overrides(const PrefabInstanceRecord& instance,
                     EntityDocument& source) {
    ByteWriter request;
    put_instance_record(request, instance);
    put_document(request, source);
    const std::vector<std::uint8_t> answer =
        authoring_call(AuthoringOp::MergeOverrides, 0, 0, request);
    ByteReader reader{answer};
    const bool changed = reader.boolean();
    source = get_document(reader);
    return changed;
}

std::vector<Guid> unpack_instance(Document& document, Guid node,
                                  const EntityDocument& source,
                                  std::string& error) {
    ByteWriter request;
    request.guid(node);
    put_document(request, source);
    const std::vector<std::uint8_t> answer =
        document.edit(AuthoringOp::UnpackInstance, request);
    ByteReader reader{answer};
    if (!read_outcome(reader, error)) {
        return {};
    }
    return get_guids(reader);
}

PrefabExtract extracted_prefab(const EntityDocument& document,
                               std::span<const Guid> nodes) {
    ByteWriter request;
    put_document(request, document);
    put_guids(request, nodes);
    const std::vector<std::uint8_t> answer =
        authoring_call(AuthoringOp::ExtractedPrefab, 0, 0, request);
    ByteReader reader{answer};
    PrefabExtract extract;
    if (read_outcome(reader, extract.error)) {
        extract.asset.content = get_document(reader);
    }
    return extract;
}

bool changed_on_disk(const std::filesystem::path& path,
                     std::filesystem::file_time_type opened_at) {
    ByteWriter request;
    request.string(path_text(path));
    request.i64(wire_time(opened_at));
    const std::vector<std::uint8_t> answer =
        authoring_call(AuthoringOp::ChangedOnDisk, 0, 0, request);
    ByteReader reader{answer};
    return reader.boolean();
}

ReloadOutcome reload_document(Document& document, std::string& message) {
    const std::vector<std::uint8_t> answer =
        document.edit(AuthoringOp::DocumentReload, ByteWriter{});
    ByteReader reader{answer};
    const std::uint8_t outcome = reader.u8();
    message = reader.string();
    switch (outcome) {
    case 1:
        return ReloadOutcome::Reloaded;
    case 2:
        return ReloadOutcome::Conflict;
    case 3:
        return ReloadOutcome::Failed;
    default:
        return ReloadOutcome::Unchanged;
    }
}

void preview_node_transform(Document& document, Guid node,
                            const Transform& transform) {
    document.preview_transform(node, transform);
}

void commit_node_transform(Document& document, Guid node,
                           const Transform& before, const Transform& after,
                           const char* name) {
    ByteWriter request;
    request.guid(node);
    request.transform(before);
    request.transform(after);
    request.string(name);
    document.edit(AuthoringOp::CommitNodeTransform, request);
}

EntityRecord vox_entity(const ComponentRegistry& registry,
                        const std::string& name, const AssetReference& model) {
    ByteWriter request;
    put_registry(request, registry);
    request.string(name);
    put_asset_reference(request, model);
    const std::vector<std::uint8_t> answer =
        authoring_call(AuthoringOp::VoxEntity, 0, 0, request);
    ByteReader reader{answer};
    return get_entity_record(reader);
}

PrefabInstanceRecord prefab_instance(const std::string& name,
                                     const AssetReference& prefab) {
    ByteWriter request;
    request.string(name);
    put_asset_reference(request, prefab);
    const std::vector<std::uint8_t> answer =
        authoring_call(AuthoringOp::PrefabInstance, 0, 0, request);
    ByteReader reader{answer};
    return get_instance_record(reader);
}

std::vector<CreateEntry> create_entries(const ComponentRegistry& registry) {
    ByteWriter request;
    put_registry(request, registry);
    const std::vector<std::uint8_t> answer =
        authoring_call(AuthoringOp::CreateEntries, 0, 0, request);
    ByteReader reader{answer};
    const std::size_t count = reader.count();
    std::vector<CreateEntry> entries;
    entries.reserve(count);
    for (std::size_t index = 0; index < count; ++index) {
        CreateEntry entry;
        entry.category = reader.string();
        entry.label = reader.string();
        entry.type = reader.string();
        entries.push_back(std::move(entry));
    }
    return entries;
}

Guid interface_parent(const EntityDocument& document,
                      const ComponentRegistry& registry, Guid selected) {
    ByteWriter request;
    put_document(request, document);
    put_registry(request, registry);
    request.guid(selected);
    const std::vector<std::uint8_t> answer =
        authoring_call(AuthoringOp::InterfaceParent, 0, 0, request);
    ByteReader reader{answer};
    return reader.guid();
}

Guid creation_parent(const EntityDocument& document,
                     const ComponentRegistry& registry, Guid selected,
                     std::string_view type, bool as_child) {
    ByteWriter request;
    put_document(request, document);
    put_registry(request, registry);
    request.guid(selected);
    request.string(type);
    request.boolean(as_child);
    const std::vector<std::uint8_t> answer =
        authoring_call(AuthoringOp::CreationParent, 0, 0, request);
    ByteReader reader{answer};
    return reader.guid();
}

Guid create_entity(Document& document, const ComponentRegistry& registry,
                   const EntityRequest& request, std::string& error) {
    ByteWriter bytes;
    put_registry(bytes, registry);
    bytes.guid(request.parent);
    bytes.string(request.type);
    bytes.string(request.name);
    return read_guid_outcome(document.edit(AuthoringOp::CreateEntity, bytes),
                             error);
}

void rename_node(Document& document, Guid node, const std::string& wanted) {
    ByteWriter request;
    request.guid(node);
    request.string(wanted);
    document.edit(AuthoringOp::RenameNode, request);
}

void remove_nodes(Document& document, std::span<const Guid> nodes,
                  const std::string& name) {
    ByteWriter request;
    put_guids(request, nodes);
    request.string(name);
    document.edit(AuthoringOp::RemoveNodes, request);
}

Guid create_empty_parent(Document& document, std::span<const Guid> nodes) {
    ByteWriter request;
    put_guids(request, nodes);
    const std::vector<std::uint8_t> answer =
        document.edit(AuthoringOp::CreateEmptyParent, request);
    ByteReader reader{answer};
    return reader.guid();
}

void move_nodes(Document& document, std::span<const Guid> nodes, Guid parent,
                std::size_t index) {
    ByteWriter request;
    put_guids(request, nodes);
    request.guid(parent);
    request.u64(index);
    document.edit(AuthoringOp::MoveNodes, request);
}

void set_nodes_active(Document& document, std::span<const Guid> nodes,
                      bool active) {
    ByteWriter request;
    put_guids(request, nodes);
    request.boolean(active);
    document.edit(AuthoringOp::SetNodesActive, request);
}

std::vector<Guid> insert_nodes(Document& document, const EntityDocument& source,
                               Guid parent, const char* name) {
    ByteWriter request;
    put_document(request, source);
    request.guid(parent);
    request.string(name);
    const std::vector<std::uint8_t> answer =
        document.edit(AuthoringOp::InsertNodes, request);
    ByteReader reader{answer};
    return get_guids(reader);
}

void set_component_enabled(Document& document, const ComponentTarget& target,
                           bool enabled) {
    ByteWriter request;
    put_target(request, target);
    request.boolean(enabled);
    document.edit(AuthoringOp::SetComponentEnabled, request);
}

void reset_component(Document& document, const ComponentRegistry& registry,
                     const ComponentTarget& target) {
    ByteWriter request;
    put_target(request, target);
    put_registry(request, registry);
    document.edit(AuthoringOp::ResetComponent, request);
}

void move_component(Document& document, const ComponentTarget& target,
                    std::ptrdiff_t delta) {
    ByteWriter request;
    put_target(request, target);
    request.i64(delta);
    document.edit(AuthoringOp::MoveComponent, request);
}

bool paste_component_values(Document& document, const ComponentTarget& target,
                            const ComponentRecord& source, std::string& error) {
    ByteWriter request;
    put_target(request, target);
    put_component_record(request, source);
    const std::vector<std::uint8_t> answer =
        document.edit(AuthoringOp::PasteComponentValues, request);
    ByteReader reader{answer};
    const bool done = reader.boolean();
    error = reader.string();
    return done;
}

Guid instantiate_asset(Document& document, const ComponentRegistry& registry,
                       const AssetLibrary& assets, const std::string& relative,
                       Guid parent, std::string& error) {
    ByteWriter request;
    put_registry(request, registry);
    request.string(relative);
    request.guid(assets.index().id_for(relative));
    request.guid(parent);
    return read_guid_outcome(
        document.edit(AuthoringOp::InstantiateAsset, request), error);
}

} // namespace voxel::authoring
