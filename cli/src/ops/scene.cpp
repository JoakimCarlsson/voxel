#include "command/workspace.hpp"
#include "ops/describe.hpp"
#include "ops/ops.hpp"

#include <utility>
#include <vector>
#include <voxel/scene_animation.hpp>
#include <voxel/scene_audio.hpp>
#include <voxel/scene_particles.hpp>

namespace voxel::cli {
namespace {

/**
 * @brief Lists an entity's component type keys separated by spaces.
 * @param document The document.
 * @param node The entity identity.
 */
[[nodiscard]] std::string component_summary(const EntityDocument& document,
                                            Guid node) {
    const EntityRecord* entity = find_entity(document, node);
    if (entity == nullptr) {
        return {};
    }
    std::string text;
    for (const ComponentRecord& record : entity->components) {
        if (!text.empty()) {
            text += " ";
        }
        text += record.type;
    }
    return text;
}

/**
 * @brief Builds the tree nodes of a node's children, recursively.
 * @param document The document.
 * @param relative The document path used in addresses.
 * @param parent The parent node, or an invalid identity for the roots.
 */
[[nodiscard]] Value tree_nodes(const EntityDocument& document,
                               std::string_view relative, Guid parent) {
    Value out = Value::array();
    for (const NodeRef& child : child_nodes(document, parent)) {
        Value node = Value::object();
        node.set("label", std::string{node_name(document, child.id)});
        node.set("address", format_address(relative, child.id));
        node.set("kind",
                 child.kind == NodeKind::Instance ? "instance" : "entity");
        node.set("active", node_active(document, child.id));
        node.set("detail", component_summary(document, child.id));
        node.set("children", tree_nodes(document, relative, child.id));
        out.push(std::move(node));
    }
    return out;
}

/**
 * @brief Collects the structural, audio, animation and particle diagnostics of
 * a document as rows.
 * @param document The document.
 * @param relative The document path used in addresses.
 * @param registry The component types.
 */
[[nodiscard]] Value diagnostic_rows(const EntityDocument& document,
                                    std::string_view relative,
                                    const ComponentRegistry& registry) {
    Value out = Value::array();
    std::vector<DocumentDiagnostic> problems =
        validate_document(document, registry);
    for (DocumentDiagnostic& entry :
         validate_audio_document(document, registry)) {
        problems.push_back(std::move(entry));
    }
    for (DocumentDiagnostic& entry :
         validate_animation_document(document, registry)) {
        problems.push_back(std::move(entry));
    }
    for (DocumentDiagnostic& entry :
         validate_particles_document(document, registry)) {
        problems.push_back(std::move(entry));
    }
    for (const DocumentDiagnostic& entry : problems) {
        Value row = Value::object();
        row.set("severity", entry.severity == DiagnosticSeverity::Error
                                ? "error"
                                : "warning");
        row.set("message", entry.message);
        row.set("address", entry.entity.valid()
                               ? format_address(relative, entry.entity)
                               : std::string{relative});
        row.set("component", entry.component.valid()
                                 ? to_string(entry.component)
                                 : std::string{});
        out.push(std::move(row));
    }
    return out;
}

} // namespace

OpResult scene_tree(Context& context, const Invocation& call) {
    Failure failure;
    Address address;
    if (!parse_address(call.argument(0), address)) {
        return failed(ExitCode::Usage, "bad_address",
                      "Could not read the address " +
                          std::string{call.argument(0)});
    }
    const OpenDocument* open =
        open_document(context, address.document, failure);
    if (open == nullptr) {
        return failed(failure.code, std::move(failure.error),
                      std::move(failure.message), std::move(failure.address),
                      std::move(failure.property));
    }
    const Guid root = node_or_default(*open, address);
    return tree(
        tree_nodes(open->document.content(), open->located.relative, root));
}

OpResult scene_show(Context& context, const Invocation& call) {
    Failure failure;
    Address address;
    if (!parse_address(call.argument(0), address)) {
        return failed(ExitCode::Usage, "bad_address",
                      "Could not read the address " +
                          std::string{call.argument(0)});
    }
    const OpenDocument* open =
        open_document(context, address.document, failure);
    if (open == nullptr) {
        return failed(failure.code, std::move(failure.error),
                      std::move(failure.message), std::move(failure.address),
                      std::move(failure.property));
    }
    if (!address.entity.valid()) {
        Value out = Value::object();
        out.set("document", open->located.relative);
        out.set("asset", to_string(open->located.asset));
        out.set("kind", open->document.kind() == authoring::DocumentKind::Scene
                            ? "scene"
                            : "prefab");
        out.set("entities", static_cast<std::int64_t>(
                                open->document.content().entities.size()));
        out.set("instances", static_cast<std::int64_t>(
                                 open->document.content().instances.size()));
        return fields(std::move(out));
    }
    Guid node{};
    if (const std::optional<Failure> problem =
            resolve_node(*open, address, node);
        problem.has_value()) {
        return failed(problem->code, problem->error, problem->message,
                      problem->address, problem->property);
    }
    return fields(describe_node(open->document.content(), node,
                                open->located.relative, context.registry(),
                                true));
}

OpResult scene_validate(Context& context, const Invocation& call) {
    Failure failure;
    Address address;
    if (!parse_address(call.argument(0), address)) {
        return failed(ExitCode::Usage, "bad_address",
                      "Could not read the address " +
                          std::string{call.argument(0)});
    }
    const OpenDocument* open =
        open_document(context, address.document, failure);
    if (open == nullptr) {
        return failed(failure.code, std::move(failure.error),
                      std::move(failure.message), std::move(failure.address),
                      std::move(failure.property));
    }
    Value out = diagnostic_rows(open->document.content(),
                                open->located.relative, context.registry());
    OpResult result = rows(std::move(out));
    for (const Value& row : result.value.items()) {
        const Value* severity = row.find("severity");
        if (severity != nullptr && severity->as_text() == "error") {
            result.failure = Failure{ExitCode::Validation,
                                     "document_invalid",
                                     open->located.relative + " has errors",
                                     open->located.relative,
                                     {}};
            break;
        }
    }
    return result;
}

} // namespace voxel::cli
