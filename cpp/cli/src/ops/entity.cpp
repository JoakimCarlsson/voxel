#include "document/document_edit.hpp"
#include "ops/describe.hpp"
#include "ops/ops.hpp"

#include <array>
#include <utility>

namespace voxel::cli {
namespace {

/**
 * @brief Parses the first argument and the --parent option as addresses.
 * @param call The invocation.
 * @param primary Receives the first argument's address when given.
 * @param parent Receives the --parent address when given.
 * @return A usage failure when either address is malformed, or an empty
 * optional.
 */
[[nodiscard]] std::optional<Failure>
read_addresses(const Invocation& call, Address& primary, Address& parent) {
    if (!call.argument(0).empty() &&
        !parse_address(call.argument(0), primary)) {
        return Failure{ExitCode::Usage,
                       "bad_address",
                       "Could not read the address " +
                           std::string{call.argument(0)},
                       std::string{call.argument(0)},
                       {}};
    }
    const std::string text = call.option_or("parent", {});
    if (!text.empty() && !parse_address(text, parent)) {
        return Failure{ExitCode::Usage,
                       "bad_address",
                       "Could not read the address " + text,
                       text,
                       {}};
    }
    return std::nullopt;
}

} // namespace

OpResult entity_create(Context& context, const Invocation& call) {
    Address primary;
    Address parent;
    if (const std::optional<Failure> problem =
            read_addresses(call, primary, parent);
        problem.has_value()) {
        return failed(problem->code, problem->error, problem->message,
                      problem->address, problem->property);
    }
    const std::string spec =
        primary.has_document() ? primary.document : parent.document;
    if (spec.empty()) {
        return failed(ExitCode::Usage, "no_document",
                      "Name the document to create the entity in");
    }
    Failure failure;
    OpenDocument* open = open_document(context, spec, failure);
    if (open == nullptr) {
        return failed(failure.code, failure.error, failure.message,
                      failure.address, failure.property);
    }
    authoring::EntityRequest request;
    request.parent = parent.entity.valid() ? parent.entity : primary.entity;
    request.type = call.option_or("type", {});
    request.name = call.option_or("name", {});
    if (request.parent.valid() &&
        !has_node(open->document.content(), request.parent)) {
        return failed(ExitCode::Usage, "unknown_entity",
                      open->located.relative + " has no node " +
                          to_string(request.parent),
                      format_address(open->located.relative, request.parent),
                      {});
    }
    if (!request.type.empty() &&
        context.registry().find(request.type) == nullptr) {
        return failed(ExitCode::Validation, "unknown_component_type",
                      "No component type is named " + request.type,
                      format_address(open->located.relative, request.parent),
                      request.type);
    }
    const std::string asset = call.option_or("asset", {});
    Value out = Value::object();
    out.set("document", open->located.relative);
    out.set("parent",
            request.parent.valid()
                ? format_address(open->located.relative, request.parent)
                : std::string{});
    if (!asset.empty() && !context.assets().index().id_for(asset).valid()) {
        return failed(ExitCode::Validation, "unknown_asset",
                      "No asset in this project is " + asset,
                      open->located.relative, asset);
    }
    if (context.options().dry_run) {
        out.set("type", request.type);
        out.set("asset", asset);
        return dry_run(std::move(out), "Create Entity");
    }
    std::string error;
    const Guid added =
        asset.empty()
            ? authoring::create_entity(open->document, context.registry(),
                                       request, error)
            : authoring::instantiate_asset(open->document, context.registry(),
                                           context.assets(), asset,
                                           request.parent, error);
    if (!added.valid()) {
        return failed(ExitCode::Validation, "create_failed",
                      error.empty() ? "Could not create the entity" : error,
                      open->located.relative, {});
    }
    if (!asset.empty() && !request.name.empty()) {
        authoring::rename_node(open->document, added, request.name);
    }
    out.set("address", format_address(open->located.relative, added));
    out.set("name", std::string{node_name(open->document.content(), added)});
    return saved(context, *open, std::move(out), "Create Entity");
}

OpResult entity_delete(Context& context, const Invocation& call) {
    Address address;
    if (!parse_address(call.argument(0), address)) {
        return failed(ExitCode::Usage, "bad_address",
                      "Could not read the address " +
                          std::string{call.argument(0)});
    }
    Failure failure;
    OpenDocument* open = open_document(context, address.document, failure);
    if (open == nullptr) {
        return failed(failure.code, failure.error, failure.message,
                      failure.address, failure.property);
    }
    Guid node{};
    if (const std::optional<Failure> problem =
            resolve_node(*open, address, node);
        problem.has_value()) {
        return failed(problem->code, problem->error, problem->message,
                      problem->address, problem->property);
    }
    Value out = Value::object();
    out.set("document", open->located.relative);
    out.set("address", format_address(open->located.relative, node));
    if (context.options().dry_run) {
        return dry_run(std::move(out), "Delete");
    }
    const std::array<Guid, 1> nodes{node};
    authoring::remove_nodes(open->document, nodes, "Delete");
    return saved(context, *open, std::move(out), "Delete");
}

OpResult entity_rename(Context& context, const Invocation& call) {
    Address address;
    if (!parse_address(call.argument(0), address)) {
        return failed(ExitCode::Usage, "bad_address",
                      "Could not read the address " +
                          std::string{call.argument(0)});
    }
    const std::string wanted{call.argument(1)};
    if (wanted.empty()) {
        return failed(ExitCode::Usage, "missing_argument",
                      "entity rename needs a name");
    }
    Failure failure;
    OpenDocument* open = open_document(context, address.document, failure);
    if (open == nullptr) {
        return failed(failure.code, failure.error, failure.message,
                      failure.address, failure.property);
    }
    Guid node{};
    if (const std::optional<Failure> problem =
            resolve_node(*open, address, node);
        problem.has_value()) {
        return failed(problem->code, problem->error, problem->message,
                      problem->address, problem->property);
    }
    Value out = Value::object();
    out.set("address", format_address(open->located.relative, node));
    out.set("name", wanted);
    if (context.options().dry_run) {
        return dry_run(std::move(out), "Rename");
    }
    authoring::rename_node(open->document, node, wanted);
    return saved(context, *open, std::move(out), "Rename");
}

OpResult entity_reparent(Context& context, const Invocation& call) {
    Address address;
    Address parent;
    if (const std::optional<Failure> problem =
            read_addresses(call, address, parent);
        problem.has_value()) {
        return failed(problem->code, problem->error, problem->message,
                      problem->address, problem->property);
    }
    Failure failure;
    OpenDocument* open = open_document(context, address.document, failure);
    if (open == nullptr) {
        return failed(failure.code, failure.error, failure.message,
                      failure.address, failure.property);
    }
    Guid node{};
    if (const std::optional<Failure> problem =
            resolve_node(*open, address, node);
        problem.has_value()) {
        return failed(problem->code, problem->error, problem->message,
                      problem->address, problem->property);
    }
    if (parent.entity.valid() &&
        !has_node(open->document.content(), parent.entity)) {
        return failed(
            ExitCode::Usage, "unknown_entity",
            open->located.relative + " has no node " + to_string(parent.entity),
            format_address(open->located.relative, parent.entity), {});
    }
    if (parent.entity.valid() &&
        (parent.entity == node ||
         is_ancestor(open->document.content(), node, parent.entity))) {
        return failed(ExitCode::Validation, "cycle",
                      "A node cannot be reparented under itself",
                      format_address(open->located.relative, node), {});
    }
    const std::string index_text = call.option_or("index", {});
    std::size_t index = sibling_count(open->document.content(), parent.entity);
    if (!index_text.empty()) {
        index = static_cast<std::size_t>(
            std::strtoull(index_text.c_str(), nullptr, 10));
    }
    Value out = Value::object();
    out.set("address", format_address(open->located.relative, node));
    out.set("parent",
            parent.entity.valid()
                ? format_address(open->located.relative, parent.entity)
                : std::string{});
    out.set("index", static_cast<std::int64_t>(index));
    if (context.options().dry_run) {
        return dry_run(std::move(out), "Reparent");
    }
    const std::array<Guid, 1> nodes{node};
    authoring::move_nodes(open->document, nodes, parent.entity, index);
    return saved(context, *open, std::move(out), "Reparent");
}

OpResult entity_reorder(Context& context, const Invocation& call) {
    Address address;
    if (!parse_address(call.argument(0), address)) {
        return failed(ExitCode::Usage, "bad_address",
                      "Could not read the address " +
                          std::string{call.argument(0)});
    }
    Failure failure;
    OpenDocument* open = open_document(context, address.document, failure);
    if (open == nullptr) {
        return failed(failure.code, failure.error, failure.message,
                      failure.address, failure.property);
    }
    Guid node{};
    if (const std::optional<Failure> problem =
            resolve_node(*open, address, node);
        problem.has_value()) {
        return failed(problem->code, problem->error, problem->message,
                      problem->address, problem->property);
    }
    const std::string index_text{call.argument(1)};
    const auto index = static_cast<std::size_t>(
        std::strtoull(index_text.c_str(), nullptr, 10));
    const Guid parent = node_parent(open->document.content(), node);
    Value out = Value::object();
    out.set("address", format_address(open->located.relative, node));
    out.set("index", static_cast<std::int64_t>(index));
    if (context.options().dry_run) {
        return dry_run(std::move(out), "Reorder");
    }
    const std::array<Guid, 1> nodes{node};
    authoring::move_nodes(open->document, nodes, parent, index);
    return saved(context, *open, std::move(out), "Reorder");
}

OpResult entity_show(Context& context, const Invocation& call) {
    return scene_show(context, call);
}

OpResult entity_transform(Context& context, const Invocation& call) {
    Address address;
    if (!parse_address(call.argument(0), address)) {
        return failed(ExitCode::Usage, "bad_address",
                      "Could not read the address " +
                          std::string{call.argument(0)});
    }
    Failure failure;
    OpenDocument* open = open_document(context, address.document, failure);
    if (open == nullptr) {
        return failed(failure.code, failure.error, failure.message,
                      failure.address, failure.property);
    }
    Guid node{};
    if (const std::optional<Failure> problem =
            resolve_node(*open, address, node);
        problem.has_value()) {
        return failed(problem->code, problem->error, problem->message,
                      problem->address, problem->property);
    }
    const Transform before = node_transform(open->document.content(), node);
    Transform after = before;
    bool changed = false;
    const std::array<std::string_view, 3> names{"position", "rotation",
                                                "scale"};
    std::array<Vec3, 3> parts{
        before.origin, authoring::euler_degrees_from_basis(before.basis),
        Vec3{length(before.basis.x), length(before.basis.y),
             length(before.basis.z)}};
    for (std::size_t index = 0; index < names.size(); ++index) {
        const std::string text = call.option_or(names[index], {});
        if (text.empty()) {
            continue;
        }
        Vec3 wanted{};
        if (!read_vector(text, wanted)) {
            return failed(ExitCode::Validation, "bad_vector",
                          std::string{names[index]} + " takes x,y,z",
                          format_address(open->located.relative, node),
                          std::string{names[index]});
        }
        parts[index] = wanted;
        changed = true;
    }
    if (changed) {
        after.origin = parts[0];
        after.basis = authoring::basis_from_euler_degrees(parts[1]);
        after.basis.x = after.basis.x * parts[2].x;
        after.basis.y = after.basis.y * parts[2].y;
        after.basis.z = after.basis.z * parts[2].z;
    }
    Value out = Value::object();
    out.set("address", format_address(open->located.relative, node));
    out.set("transform", from_transform(changed ? after : before));
    if (!changed) {
        return fields(std::move(out));
    }
    if (context.options().dry_run) {
        return dry_run(std::move(out), "Transform");
    }
    authoring::commit_node_transform(open->document, node, before, after,
                                     "Transform");
    return saved(context, *open, std::move(out), "Transform");
}

} // namespace voxel::cli
