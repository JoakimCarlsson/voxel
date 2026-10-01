#include "ops/describe.hpp"
#include "ops/diff.hpp"
#include "ops/ops.hpp"
#include "ops/process.hpp"

#include <system_error>
#include <utility>
#include <vector>
#include <voxel/asset_meta.hpp>
#include <voxel/project_tree.hpp>

namespace voxel::cli {
namespace {

/**
 * @brief Splits text into lines, trimming trailing spaces and carriage returns
 * and dropping empty lines.
 * @param text The text to split.
 */
[[nodiscard]] std::vector<std::string> lines_of(const std::string& text) {
    std::vector<std::string> lines;
    std::size_t start = 0;
    while (start < text.size()) {
        std::size_t end = text.find('\n', start);
        if (end == std::string::npos) {
            end = text.size();
        }
        std::string line = text.substr(start, end - start);
        while (!line.empty() && (line.back() == '\r' || line.back() == ' ')) {
            line.pop_back();
        }
        start = end + 1;
        if (!line.empty()) {
            lines.push_back(std::move(line));
        }
    }
    return lines;
}

/**
 * @brief Reports whether a path is a scene, prefab or interface.
 * @param path The path.
 */
[[nodiscard]] bool is_document(std::string_view path) noexcept {
    return path.ends_with(".scene") || path.ends_with(".prefab") ||
           path.ends_with(".ui");
}

/** @brief Builds the failure for a project outside a git work tree. */
[[nodiscard]] Failure no_git() {
    return Failure{ExitCode::Operation,
                   "no_git",
                   "This project is not in a git work tree",
                   {},
                   {}};
}

/**
 * @brief Appends every row of one array to another.
 * @param out The destination array.
 * @param rows The rows to append.
 */
void append(Value& out, const Value& rows) {
    for (const Value& row : rows.items()) {
        out.push(row);
    }
}

/** @brief A document and the git revision to compare it against. */
struct Comparison {
    std::string relative;
    std::string revision;
};

/**
 * @brief Diffs a document's committed revision against its current content.
 * @param context The command context.
 * @param what The document and revision.
 * @param out Receives the change rows.
 * @return The failure when either side cannot be read, or an empty optional.
 */
[[nodiscard]] std::optional<Failure>
compare_revision(Context& context, const Comparison& what, Value& out) {
    const std::string prefix = git_prefix(context.root());
    const std::string relative_to_root =
        prefix + context.relative_of(context.absolute(what.relative));
    const authoring::DocumentKind kind =
        authoring::document_kind_of(what.relative);
    SceneSettings before_settings;
    std::string error;
    const std::optional<EntityDocument> before =
        read_revision(context.root(), what.revision + ":" + relative_to_root,
                      kind, before_settings, error);
    if (!before.has_value()) {
        return Failure{ExitCode::Document,
                       "revision_unreadable",
                       error,
                       what.relative,
                       {}};
    }
    Failure failure;
    OpenDocument* open = open_document(context, what.relative, failure);
    if (open == nullptr) {
        return failure;
    }
    append(out, document_diff(context.registry(), what.relative, *before,
                              open->document.content()));
    if (kind == authoring::DocumentKind::Scene) {
        append(out, settings_diff(what.relative, before_settings,
                                  open->document.settings()));
    }
    return std::nullopt;
}

} // namespace

OpResult diff_documents(Context& context, const Invocation& call) {
    const std::string first{call.argument(0)};
    const std::string second{call.argument(1)};
    Value out = Value::array();
    if (!second.empty()) {
        Failure failure;
        OpenDocument* before = open_document(context, first, failure);
        if (before == nullptr) {
            return failed(failure.code, failure.error, failure.message,
                          failure.address, failure.property);
        }
        const EntityDocument left = before->document.content();
        const SceneSettings left_settings = before->document.settings();
        OpenDocument* after = open_document(context, second, failure);
        if (after == nullptr) {
            return failed(failure.code, failure.error, failure.message,
                          failure.address, failure.property);
        }
        append(out, document_diff(context.registry(), second, left,
                                  after->document.content()));
        append(out, settings_diff(second, left_settings,
                                  after->document.settings()));
        return rows(std::move(out));
    }
    if (!git_available(context.root())) {
        const Failure problem = no_git();
        return failed(problem.code, problem.error, problem.message,
                      problem.address, problem.property);
    }
    const Comparison what{first, call.option_or("revision", "HEAD")};
    if (const std::optional<Failure> problem =
            compare_revision(context, what, out);
        problem.has_value()) {
        return failed(problem->code, problem->error, problem->message,
                      problem->address, problem->property);
    }
    return rows(std::move(out));
}

OpResult project_status(Context& context, const Invocation& call) {
    if (!git_available(context.root())) {
        const Failure problem = no_git();
        return failed(problem.code, problem.error, problem.message,
                      problem.address, problem.property);
    }
    const CommandOutput status =
        run_git(context.root(), {"status", "--porcelain", "--", "."});
    if (!status.ok()) {
        return failed(ExitCode::Operation, "git_failed", status.output);
    }
    const std::string prefix = git_prefix(context.root());
    Value out = Value::array();
    std::vector<std::string> changed;
    for (const std::string& line : lines_of(status.output)) {
        if (line.size() < 4) {
            continue;
        }
        const std::string state = line.substr(0, 2);
        std::string path = line.substr(3);
        const std::size_t arrow = path.find(" -> ");
        if (arrow != std::string::npos) {
            path = path.substr(arrow + 4);
        }
        if (!prefix.empty() && path.starts_with(prefix)) {
            path = path.substr(prefix.size());
        }
        Value row = Value::object();
        row.set("state", state);
        row.set("path", path);
        const std::filesystem::path absolute = context.absolute(path);
        if (is_asset_path(absolute) && !path.ends_with(".meta")) {
            std::string sidecar = path;
            sidecar += ".meta";
            const bool listed =
                status.output.find(sidecar) != std::string::npos;
            std::error_code problem;
            const bool exists =
                std::filesystem::exists(asset_meta_path(absolute), problem);
            const bool fresh =
                state.find('A') != std::string::npos || state == "??";
            row.set("meta",
                    exists && (!fresh || listed) ? "paired" : "unpaired");
        }
        out.push(std::move(row));
        if (is_document(path) && state != "D " && state != " D") {
            changed.push_back(path);
        }
    }
    Value differences = Value::array();
    for (const std::string& path : changed) {
        const Comparison what{path, call.option_or("revision", "HEAD")};
        Value rows_for_path = Value::array();
        if (compare_revision(context, what, rows_for_path).has_value()) {
            continue;
        }
        append(differences, rows_for_path);
    }
    append(out, differences);
    return rows(std::move(out));
}

OpResult merge_conflicts(Context& context, const Invocation&) {
    if (!git_available(context.root())) {
        const Failure problem = no_git();
        return failed(problem.code, problem.error, problem.message,
                      problem.address, problem.property);
    }
    const CommandOutput unresolved = run_git(
        context.root(), {"diff", "--name-only", "--diff-filter=U", "--", "."});
    if (!unresolved.ok()) {
        return failed(ExitCode::Operation, "git_failed", unresolved.output);
    }
    const std::string prefix = git_prefix(context.root());
    Value out = Value::array();
    for (const std::string& line : lines_of(unresolved.output)) {
        std::string path = line;
        if (!prefix.empty() && path.starts_with(prefix)) {
            path = path.substr(prefix.size());
        }
        Value row = Value::object();
        row.set("change", "conflict");
        row.set("address", path);
        row.set("detail", is_document(path) ? "document" : "file");
        out.push(std::move(row));
        if (!is_document(path)) {
            continue;
        }
        const authoring::DocumentKind kind = authoring::document_kind_of(path);
        SceneSettings base_settings;
        std::string error;
        std::string base_spec = ":1:";
        base_spec += prefix;
        base_spec += path;
        const std::optional<EntityDocument> base = read_revision(
            context.root(), base_spec, kind, base_settings, error);
        if (!base.has_value()) {
            continue;
        }
        const std::array<std::pair<const char*, const char*>, 2> sides{
            std::pair{"ours", ":2:"}, std::pair{"theirs", ":3:"}};
        for (const auto& side : sides) {
            SceneSettings side_settings;
            std::string side_spec = side.second;
            side_spec += prefix;
            side_spec += path;
            const std::optional<EntityDocument> other = read_revision(
                context.root(), side_spec, kind, side_settings, error);
            if (!other.has_value()) {
                continue;
            }
            Value rows_for_side =
                document_diff(context.registry(), path, *base, *other);
            for (const Value& change : rows_for_side.items()) {
                Value tagged = change;
                tagged.set("side", std::string{side.first});
                out.push(std::move(tagged));
            }
        }
    }
    return rows(std::move(out));
}

} // namespace voxel::cli
