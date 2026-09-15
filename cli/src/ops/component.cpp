#include "ops/describe.hpp"
#include "ops/document.hpp"
#include "ops/ops.hpp"

#include <utility>

namespace voxel::cli {

OpResult component_types(Context& context, const Invocation& call) {
    const std::string filter = call.option_or("category", {});
    const std::string source = call.option_or("source", {});
    Value out = Value::array();
    for (const ComponentTypeDescriptor& type : context.registry().types()) {
        if (!filter.empty() && type.category != filter) {
            continue;
        }
        const char* origin =
            type.source == ComponentSource::Game ? "game" : "engine";
        if (!source.empty() && source != origin) {
            continue;
        }
        out.push(describe_component_type(type));
    }
    return rows(std::move(out));
}

OpResult component_list(Context& context, const Invocation& call) {
    Failure failure;
    Address address;
    if (!parse_address(call.argument(0), address)) {
        return failed(ExitCode::Usage, "bad_address",
                      "Could not read the address " +
                          std::string{call.argument(0)});
    }
    const std::optional<OpenDocument> open =
        open_document(context, address.document, failure);
    if (!open.has_value()) {
        return failed(failure.code, std::move(failure.error),
                      std::move(failure.message), std::move(failure.address),
                      std::move(failure.property));
    }
    Guid node{};
    if (const std::optional<Failure> problem =
            resolve_node(*open, address, node);
        problem.has_value()) {
        return failed(problem->code, problem->error, problem->message,
                      problem->address, problem->property);
    }
    const EntityRecord* entity = find_entity(open->document.content(), node);
    Value out = Value::array();
    if (entity == nullptr) {
        return rows(std::move(out));
    }
    for (const ComponentRecord& record : entity->components) {
        out.push(describe_component(record, context.registry()));
    }
    return rows(std::move(out));
}

} // namespace voxel::cli
