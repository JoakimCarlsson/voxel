#include "document/document_edit.hpp"
#include "ops/describe.hpp"
#include "ops/document.hpp"
#include "ops/ops.hpp"

#include <system_error>
#include <utility>
#include <voxel/asset_meta.hpp>
#include <voxel/project_tree.hpp>

namespace voxel::cli {
namespace {

struct Problem {
    std::string severity;
    std::string message;
    std::string address;
};

void add_problem(Value& out, Problem problem) {
    Value row = Value::object();
    row.set("severity", std::move(problem.severity));
    row.set("message", std::move(problem.message));
    row.set("address", std::move(problem.address));
    out.push(std::move(row));
}

struct PropertySite {
    std::string relative;
    Guid entity{};
    std::string component;
};

void check_property(Value& out, Context& context,
                    const EntityDocument& document, const PropertySite& site,
                    const PropertyEntry& entry) {
    const PropertyValue& value = entry.value;
    std::string path = site.component;
    path += '.';
    path += entry.key;
    if (value.type == PropertyType::AssetRef && value.asset.asset.valid() &&
        context.assets().index().path_for(value.asset.asset).empty()) {
        std::string message = path;
        message += " points at a missing asset ";
        message += value.asset.last_known_path.empty()
                       ? to_string(value.asset.asset)
                       : value.asset.last_known_path;
        add_problem(out, Problem{"error", std::move(message),
                                 format_address(site.relative, site.entity)});
    }
    if ((value.type == PropertyType::EntityRef ||
         value.type == PropertyType::ComponentRef) &&
        value.entity.entity.valid() && value.entity.instances.empty() &&
        !has_node(document, value.entity.entity)) {
        std::string message = path;
        message += " points at a node this document does not have";
        add_problem(out, Problem{"error", std::move(message),
                                 format_address(site.relative, site.entity)});
    }
}

void check_instance(Value& out, Context& context, const std::string& relative,
                    const PrefabInstanceRecord& instance) {
    const std::string source_path =
        instance.prefab.asset.valid()
            ? context.assets().index().path_for(instance.prefab.asset)
            : instance.prefab.last_known_path;
    if (source_path.empty()) {
        add_problem(out,
                    Problem{"error",
                            "The prefab instance points at a missing prefab",
                            format_address(relative, instance.id)});
        return;
    }
    Failure inner;
    const std::optional<OpenDocument> source =
        open_document(context, source_path, inner);
    if (!source.has_value()) {
        add_problem(out, Problem{"error", inner.message,
                                 format_address(relative, instance.id)});
        return;
    }
    for (const authoring::OverrideDiagnostic& problem :
         authoring::orphaned_overrides(instance, source->document.content(),
                                       context.registry())) {
        add_problem(out, Problem{"error", problem.message,
                                 format_address(relative, instance.id,
                                                problem.value.entity)});
    }
}

void check_document(Value& out, Context& context, const std::string& relative) {
    Failure failure;
    const std::optional<OpenDocument> open =
        open_document(context, relative, failure);
    if (!open.has_value()) {
        add_problem(out, Problem{"error", failure.message, relative});
        return;
    }
    const EntityDocument& document = open->document.content();
    for (const DocumentDiagnostic& entry :
         validate_document(document, context.registry())) {
        add_problem(out, Problem{entry.severity == DiagnosticSeverity::Error
                                     ? "error"
                                     : "warning",
                                 entry.message,
                                 entry.entity.valid()
                                     ? format_address(relative, entry.entity)
                                     : relative});
    }
    for (const EntityRecord& entity : document.entities) {
        for (const ComponentRecord& record : entity.components) {
            const PropertySite site{relative, entity.id, record.type};
            for (const PropertyEntry& entry : record.properties) {
                check_property(out, context, document, site, entry);
            }
        }
    }
    for (const PrefabInstanceRecord& instance : document.instances) {
        check_instance(out, context, relative, instance);
    }
}

void check_sidecars(Value& out, const ProjectTree& tree) {
    std::error_code problem;
    for (const ProjectEntry& entry : tree.files()) {
        if (is_asset_path(entry.absolute)) {
            if (!load_asset_meta(entry.absolute).has_value()) {
                add_problem(
                    out,
                    Problem{"warning",
                            "No .meta sidecar, so nothing can reference it",
                            entry.relative});
            }
            continue;
        }
        if (entry.absolute.extension() != ".meta") {
            continue;
        }
        std::filesystem::path owner = entry.absolute;
        owner.replace_extension();
        if (!std::filesystem::exists(owner, problem)) {
            add_problem(out,
                        Problem{"error", "Orphaned .meta: its asset is gone",
                                entry.relative});
        }
    }
}

} // namespace

OpResult validate_project(Context& context, const Invocation&) {
    Value out = Value::array();
    AssetIndex& index = context.assets().index();
    for (const std::string& duplicate : index.duplicates()) {
        std::string message = "Two assets carry the same identity: ";
        message += duplicate;
        add_problem(out, Problem{"error", std::move(message), duplicate});
    }

    ProjectTree tree;
    tree.set_root(context.asset_root());
    tree.rescan();
    check_sidecars(out, tree);
    for (const ProjectEntry& entry : tree.files()) {
        if (entry.kind == EntryKind::Scene || entry.kind == EntryKind::Prefab) {
            check_document(out, context, entry.relative);
        }
    }

    OpResult result = rows(std::move(out));
    for (const Value& row : result.value.items()) {
        const Value* severity = row.find("severity");
        if (severity != nullptr && severity->as_text() == "error") {
            result.failure = Failure{ExitCode::Validation,
                                     "project_invalid",
                                     "The project has errors",
                                     {},
                                     {}};
            break;
        }
    }
    return result;
}

} // namespace voxel::cli
