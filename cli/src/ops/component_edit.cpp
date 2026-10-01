#include "document/document_edit.hpp"
#include "ops/describe.hpp"
#include "ops/ops.hpp"

#include <memory>
#include <utility>

namespace voxel::cli {
namespace {

/** @brief An open document and an entity inside it. */
struct EntitySite {
    OpenDocument* open{};
    Guid node{};
};

/**
 * @brief Opens the document and resolves the entity an address names.
 * @param context The command context.
 * @param text The entity address.
 * @param found Receives the document and entity.
 * @return The failure when the address is malformed, the document cannot be
 * opened or the entity is missing, or an empty optional.
 */
[[nodiscard]] std::optional<Failure>
locate(Context& context, std::string_view text, EntitySite& found) {
    Address address;
    if (!parse_address(text, address)) {
        return Failure{ExitCode::Usage,
                       "bad_address",
                       "Could not read the address " + std::string{text},
                       std::string{text},
                       {}};
    }
    Failure failure;
    found.open = open_document(context, address.document, failure);
    if (found.open == nullptr) {
        return failure;
    }
    return resolve_node(*found.open, address, found.node);
}

/**
 * @brief Finds an entity's component by identity or by type key.
 * @param entity The entity.
 * @param key A component identity or a type key.
 * @return The component, or null when none matches.
 */
[[nodiscard]] const ComponentRecord* component_of(const EntityRecord& entity,
                                                  std::string_view key) {
    if (const std::optional<Guid> identity = guid_from_string(key);
        identity.has_value()) {
        return entity.find_component(*identity);
    }
    return entity.find_component(key);
}

} // namespace

OpResult component_add(Context& context, const Invocation& call) {
    EntitySite found;
    if (const std::optional<Failure> problem =
            locate(context, call.argument(0), found);
        problem.has_value()) {
        return failed(problem->code, problem->error, problem->message,
                      problem->address, problem->property);
    }
    const std::string key{call.argument(1)};
    const ComponentTypeDescriptor* type = context.registry().find(key);
    if (type == nullptr) {
        return failed(ExitCode::Validation, "unknown_component_type",
                      "No component type is named " + key,
                      format_address(found.open->located.relative, found.node),
                      key);
    }
    const EntityRecord* record =
        find_entity(found.open->document.content(), found.node);
    if (record == nullptr) {
        return failed(ExitCode::Usage, "not_an_entity",
                      "A prefab instance has no components of its own",
                      format_address(found.open->located.relative, found.node),
                      {});
    }
    const authoring::ComponentEdit edit =
        authoring::added_component(*record, *type, context.registry());
    if (!edit.ok()) {
        return failed(ExitCode::Validation, "component_refused", edit.error,
                      format_address(found.open->located.relative, found.node),
                      key);
    }
    Value out = Value::object();
    out.set("address",
            format_address(found.open->located.relative, found.node));
    Value added = Value::array();
    for (const std::string& entry : edit.changed) {
        added.push(Value::text(entry));
    }
    out.set("added", std::move(added));
    const ComponentRecord* made = edit.entity.find_component(key);
    if (made != nullptr) {
        out.set("component", to_string(made->id));
        out.set("type", key);
    }
    if (context.options().dry_run) {
        return dry_run(std::move(out), "Add Component");
    }
    found.open->document.apply(std::make_unique<authoring::SetEntityCommand>(
        *record, edit.entity, "Add Component",
        authoring::DocumentChange::Structure));
    return saved(context, *found.open, std::move(out), "Add Component");
}

OpResult component_remove(Context& context, const Invocation& call) {
    EntitySite found;
    if (const std::optional<Failure> problem =
            locate(context, call.argument(0), found);
        problem.has_value()) {
        return failed(problem->code, problem->error, problem->message,
                      problem->address, problem->property);
    }
    const std::string key{call.argument(1)};
    const EntityRecord* record =
        find_entity(found.open->document.content(), found.node);
    const ComponentRecord* component =
        record == nullptr ? nullptr : component_of(*record, key);
    if (component == nullptr) {
        return failed(
            ExitCode::Usage, "no_such_component", "This entity has no " + key,
            format_address(found.open->located.relative, found.node), key);
    }
    const authoring::ComponentEdit edit =
        authoring::removed_component(*record, component->id, context.registry(),
                                     call.flag("with-dependents"));
    if (!edit.ok()) {
        return failed(ExitCode::Validation, "component_refused", edit.error,
                      format_address(found.open->located.relative, found.node),
                      key);
    }
    Value out = Value::object();
    out.set("address",
            format_address(found.open->located.relative, found.node));
    Value gone = Value::array();
    for (const std::string& entry : edit.changed) {
        gone.push(Value::text(entry));
    }
    out.set("removed", std::move(gone));
    if (context.options().dry_run) {
        return dry_run(std::move(out), "Remove Component");
    }
    found.open->document.apply(std::make_unique<authoring::SetEntityCommand>(
        *record, edit.entity, "Remove Component",
        authoring::DocumentChange::Structure));
    return saved(context, *found.open, std::move(out), "Remove Component");
}

OpResult component_set(Context& context, const Invocation& call) {
    EntitySite found;
    if (const std::optional<Failure> problem =
            locate(context, call.argument(0), found);
        problem.has_value()) {
        return failed(problem->code, problem->error, problem->message,
                      problem->address, problem->property);
    }
    const EntityRecord* record =
        find_entity(found.open->document.content(), found.node);
    if (record == nullptr) {
        return failed(ExitCode::Usage, "not_an_entity",
                      "A prefab instance has no components of its own",
                      format_address(found.open->located.relative, found.node),
                      {});
    }
    const std::string address =
        format_address(found.open->located.relative, found.node);
    EntityRecord after = *record;
    Value written = Value::object();
    for (std::size_t index = 1; index < call.count(); ++index) {
        Assignment assignment;
        if (!parse_assignment(call.argument(index), assignment)) {
            return failed(ExitCode::Usage, "bad_assignment",
                          "Write assignments as <type>.<property>=<value>",
                          address, std::string{call.argument(index)});
        }
        const ComponentTypeDescriptor* type =
            context.registry().find(assignment.component);
        if (type == nullptr) {
            return failed(ExitCode::Validation, "unknown_component_type",
                          "No component type is named " + assignment.component,
                          address, assignment.component);
        }
        const PropertyDescriptor* descriptor =
            type->find_property(assignment.property);
        if (descriptor == nullptr) {
            return failed(
                ExitCode::Validation, "unknown_property",
                type->label + " has no property " + assignment.property,
                address, assignment.component + "." + assignment.property);
        }
        ComponentRecord* target = nullptr;
        for (ComponentRecord& entry : after.components) {
            if (entry.type == assignment.component) {
                target = &entry;
                break;
            }
        }
        if (target == nullptr) {
            return failed(ExitCode::Validation, "no_such_component",
                          "This entity has no " + assignment.component, address,
                          assignment.component);
        }
        PropertyValue value;
        const PropertyTarget site{assignment.component, address};
        if (const std::optional<Failure> problem = read_property(
                context, *descriptor, site, assignment.text, value);
            problem.has_value()) {
            return failed(problem->code, problem->error, problem->message,
                          problem->address, problem->property);
        }
        target->set(assignment.property, value);
        written.set(assignment.component + "." + assignment.property,
                    from_property(value));
    }
    Value out = Value::object();
    out.set("address", address);
    out.set("properties", std::move(written));
    if (context.options().dry_run) {
        return dry_run(std::move(out), "Set Property");
    }
    if (after == *record) {
        return fields(std::move(out));
    }
    found.open->document.apply(std::make_unique<authoring::SetEntityCommand>(
        *record, std::move(after), "Set Property",
        authoring::DocumentChange::Node));
    return saved(context, *found.open, std::move(out), "Set Property");
}

OpResult component_reset(Context& context, const Invocation& call) {
    EntitySite found;
    if (const std::optional<Failure> problem =
            locate(context, call.argument(0), found);
        problem.has_value()) {
        return failed(problem->code, problem->error, problem->message,
                      problem->address, problem->property);
    }
    const std::string key{call.argument(1)};
    const EntityRecord* record =
        find_entity(found.open->document.content(), found.node);
    const ComponentRecord* component =
        record == nullptr ? nullptr : component_of(*record, key);
    if (component == nullptr) {
        return failed(
            ExitCode::Usage, "no_such_component", "This entity has no " + key,
            format_address(found.open->located.relative, found.node), key);
    }
    Value out = Value::object();
    out.set("address",
            format_address(found.open->located.relative, found.node));
    out.set("type", component->type);
    if (context.options().dry_run) {
        return dry_run(std::move(out), "Reset Component");
    }
    authoring::reset_component(
        found.open->document, context.registry(),
        authoring::ComponentTarget{found.node, component->id});
    return saved(context, *found.open, std::move(out), "Reset Component");
}

} // namespace voxel::cli
