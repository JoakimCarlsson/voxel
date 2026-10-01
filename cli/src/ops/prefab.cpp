#include "document/document_edit.hpp"
#include "ops/describe.hpp"
#include "ops/ops.hpp"

#include <array>
#include <exception>
#include <system_error>
#include <utility>
#include <voxel/document_file.hpp>
#include <voxel/project_tree.hpp>

namespace voxel::cli {
namespace {

/**
 * @brief Opens the prefab a prefab instance was made from.
 * @param context The command context.
 * @param open The document holding the instance.
 * @param node The instance identity.
 * @param source Receives the prefab document.
 * @return A usage failure when the node is not an instance or its prefab is
 * missing, or an empty optional.
 */
[[nodiscard]] std::optional<Failure> instance_source(Context& context,
                                                     const OpenDocument& open,
                                                     Guid node,
                                                     OpenDocument*& source) {
    const PrefabInstanceRecord* instance =
        find_instance(open.document.content(), node);
    if (instance == nullptr) {
        return Failure{ExitCode::Usage,
                       "not_an_instance",
                       "That node is not a prefab instance",
                       format_address(open.located.relative, node),
                       {}};
    }
    const std::string path =
        instance->prefab.asset.valid()
            ? context.assets().index().path_for(instance->prefab.asset)
            : instance->prefab.last_known_path;
    if (path.empty()) {
        return Failure{ExitCode::Usage,
                       "unknown_asset",
                       "The instance points at a prefab this project does not "
                       "have",
                       format_address(open.located.relative, node),
                       {}};
    }
    Failure failure;
    source = open_document(context, path, failure);
    if (source == nullptr) {
        return failure;
    }
    return std::nullopt;
}

} // namespace

OpResult prefab_new(Context& context, const Invocation& call) {
    const std::filesystem::path relative{call.argument(0)};
    const std::filesystem::path path = context.absolute(relative);
    std::error_code problem;
    if (std::filesystem::exists(path, problem)) {
        return failed(ExitCode::Usage, "already_exists",
                      relative.generic_string() + " already exists",
                      relative.generic_string(), {});
    }
    const std::string from = call.option_or("from", {});
    Value out = Value::object();
    out.set("path", relative.generic_string());
    if (from.empty()) {
        if (context.options().dry_run) {
            return dry_run(std::move(out), "New Prefab");
        }
        const ProjectResult made =
            create_document_asset(path, DocumentAssetKind::Prefab);
        if (!made.ok) {
            return failed(ExitCode::Operation, "create_failed", made.message,
                          relative.generic_string(), {});
        }
        context.assets().index().scan();
        out.set("asset", to_string(context.assets().index().id_for(
                             relative.generic_string())));
        out.set("command", "New Prefab");
        return fields(std::move(out));
    }
    Address address;
    if (!parse_address(from, address)) {
        return failed(ExitCode::Usage, "bad_address",
                      "Could not read the address " + from, from, {});
    }
    Failure failure;
    OpenDocument* open = open_document(context, address.document, failure);
    if (open == nullptr) {
        return failed(failure.code, failure.error, failure.message,
                      failure.address, failure.property);
    }
    Guid node{};
    if (const std::optional<Failure> wrong = resolve_node(*open, address, node);
        wrong.has_value()) {
        return failed(wrong->code, wrong->error, wrong->message, wrong->address,
                      wrong->property);
    }
    const std::array<Guid, 1> nodes{node};
    const authoring::PrefabExtract extract =
        authoring::extracted_prefab(open->document.content(), nodes);
    if (!extract.ok()) {
        return failed(ExitCode::Validation, "extract_refused", extract.error,
                      format_address(open->located.relative, node), {});
    }
    out.set("from", format_address(open->located.relative, node));
    out.set("entities",
            static_cast<std::int64_t>(extract.asset.content.entities.size()));
    if (context.options().dry_run) {
        return dry_run(std::move(out), "New Prefab");
    }
    try {
        std::filesystem::create_directories(path.parent_path(), problem);
        const Guid identity =
            save_prefab(extract.asset, path, context.state_directory());
        out.set("asset", to_string(identity));
    } catch (const std::exception& reason) {
        return failed(ExitCode::Operation, "save_failed", reason.what(),
                      relative.generic_string(), {});
    }
    context.assets().index().scan();
    out.set("command", "New Prefab");
    return fields(std::move(out));
}

OpResult prefab_apply(Context& context, const Invocation& call) {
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
    OpenDocument* source = nullptr;
    if (const std::optional<Failure> problem =
            instance_source(context, *open, node, source);
        problem.has_value()) {
        return failed(problem->code, problem->error, problem->message,
                      problem->address, problem->property);
    }
    const PrefabInstanceRecord* instance =
        find_instance(open->document.content(), node);
    Value out = Value::object();
    out.set("address", format_address(open->located.relative, node));
    out.set("prefab", source->located.relative);
    out.set("overrides", static_cast<std::int64_t>(instance->overrides.size()));
    if (context.options().dry_run) {
        return dry_run(std::move(out), "Apply Prefab");
    }
    EntityDocument merged = source->document.content();
    if (!authoring::merge_overrides(*instance, merged)) {
        out.set("command", "Apply Prefab");
        return fields(std::move(out));
    }
    authoring::DocumentState next{std::move(merged),
                                  source->document.settings()};
    source->document.apply(std::make_unique<authoring::ReplaceStateCommand>(
        std::move(next), "Apply Prefab"));
    source->dirty = true;
    authoring::clear_instance_overrides(open->document, node);
    if (!context.deferred_saves()) {
        if (const std::optional<Failure> problem =
                write_document(context, *source);
            problem.has_value()) {
            return failed(problem->code, problem->error, problem->message,
                          problem->address, problem->property);
        }
    }
    return saved(context, *open, std::move(out), "Apply Prefab");
}

OpResult prefab_unpack(Context& context, const Invocation& call) {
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
    OpenDocument* source = nullptr;
    if (const std::optional<Failure> problem =
            instance_source(context, *open, node, source);
        problem.has_value()) {
        return failed(problem->code, problem->error, problem->message,
                      problem->address, problem->property);
    }
    Value out = Value::object();
    out.set("document", open->located.relative);
    out.set("prefab", source->located.relative);
    if (context.options().dry_run) {
        return dry_run(std::move(out), "Unpack Prefab");
    }
    std::string error;
    const std::vector<Guid> added = authoring::unpack_instance(
        open->document, node, source->document.content(), error);
    if (added.empty()) {
        return failed(ExitCode::Validation, "unpack_failed",
                      error.empty() ? "Nothing to unpack" : error,
                      format_address(open->located.relative, node), {});
    }
    Value roots = Value::array();
    for (const Guid root : added) {
        roots.push(Value::text(format_address(open->located.relative, root)));
    }
    out.set("added", std::move(roots));
    return saved(context, *open, std::move(out), "Unpack Prefab");
}

OpResult instance_override(Context& context, const Invocation& call) {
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
    OpenDocument* source = nullptr;
    if (const std::optional<Failure> problem =
            instance_source(context, *open, node, source);
        problem.has_value()) {
        return failed(problem->code, problem->error, problem->message,
                      problem->address, problem->property);
    }
    if (!address.instance.valid()) {
        return failed(ExitCode::Usage, "no_target",
                      "Name the entity inside the prefab as "
                      "<document>#<instance>@<entity>",
                      format_address(open->located.relative, node), {});
    }
    const EntityRecord* inside =
        find_entity(source->document.content(), address.instance);
    if (inside == nullptr) {
        return failed(
            ExitCode::Usage, "unknown_entity",
            source->located.relative + " has no node " +
                to_string(address.instance),
            format_address(open->located.relative, node, address.instance), {});
    }
    Assignment assignment;
    if (!parse_assignment(call.argument(1), assignment)) {
        return failed(
            ExitCode::Usage, "bad_assignment",
            "Write assignments as <type>.<property>=<value>",
            format_address(open->located.relative, node, address.instance),
            std::string{call.argument(1)});
    }
    const ComponentTypeDescriptor* type =
        context.registry().find(assignment.component);
    const PropertyDescriptor* descriptor =
        type == nullptr ? nullptr : type->find_property(assignment.property);
    if (descriptor == nullptr) {
        return failed(
            ExitCode::Validation, "unknown_property",
            "No property is named " + assignment.component + "." +
                assignment.property,
            format_address(open->located.relative, node, address.instance),
            assignment.component + "." + assignment.property);
    }
    const ComponentRecord* component =
        inside->find_component(assignment.component);
    if (component == nullptr) {
        return failed(
            ExitCode::Validation, "no_such_component",
            "That entity has no " + assignment.component,
            format_address(open->located.relative, node, address.instance),
            assignment.component);
    }
    const std::string where =
        format_address(open->located.relative, node, address.instance);
    PropertyValue value;
    const PropertyTarget site{assignment.component, where};
    if (const std::optional<Failure> problem =
            read_property(context, *descriptor, site, assignment.text, value);
        problem.has_value()) {
        return failed(problem->code, problem->error, problem->message,
                      problem->address, problem->property);
    }
    Value out = Value::object();
    out.set("address", where);
    out.set("property", assignment.component + "." + assignment.property);
    out.set("value", from_property(value));
    if (context.options().dry_run) {
        return dry_run(std::move(out), "Override");
    }
    authoring::set_instance_override(
        open->document, node,
        authoring::ComponentTarget{address.instance, component->id},
        assignment.property, value);
    return saved(context, *open, std::move(out), "Override");
}

OpResult instance_revert(Context& context, const Invocation& call) {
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
    const PrefabInstanceRecord* instance =
        find_instance(open->document.content(), node);
    if (instance == nullptr) {
        return failed(ExitCode::Usage, "not_an_instance",
                      "That node is not a prefab instance",
                      format_address(open->located.relative, node), {});
    }
    Value out = Value::object();
    out.set("address", format_address(open->located.relative, node));
    const std::string property{call.argument(1)};
    if (property.empty()) {
        out.set("reverted",
                static_cast<std::int64_t>(instance->overrides.size()));
        if (context.options().dry_run) {
            return dry_run(std::move(out), "Revert Override");
        }
        authoring::clear_instance_overrides(open->document, node);
        return saved(context, *open, std::move(out), "Revert Override");
    }
    Assignment assignment;
    const std::size_t dot = property.rfind('.');
    if (dot == std::string::npos) {
        return failed(ExitCode::Usage, "bad_property",
                      "Write the property as <type>.<property>",
                      format_address(open->located.relative, node), property);
    }
    assignment.component = property.substr(0, dot);
    assignment.property = property.substr(dot + 1);
    if (!address.instance.valid()) {
        return failed(ExitCode::Usage, "no_target",
                      "Name the entity inside the prefab as "
                      "<document>#<instance>@<entity>",
                      format_address(open->located.relative, node), {});
    }
    Guid component{};
    for (const PropertyOverride& value : instance->overrides) {
        if (value.entity == address.instance &&
            value.property == assignment.property) {
            component = value.component;
        }
    }
    if (!component.valid()) {
        return failed(
            ExitCode::Usage, "no_such_override",
            "That property is not overridden",
            format_address(open->located.relative, node, address.instance),
            property);
    }
    out.set("property", property);
    if (context.options().dry_run) {
        return dry_run(std::move(out), "Revert Override");
    }
    authoring::clear_instance_override(
        open->document, node,
        authoring::ComponentTarget{address.instance, component},
        assignment.property);
    return saved(context, *open, std::move(out), "Revert Override");
}

} // namespace voxel::cli
