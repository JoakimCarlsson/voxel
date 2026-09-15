#include "ops/describe.hpp"
#include "ops/ops.hpp"

#include <algorithm>
#include <system_error>
#include <utility>
#include <voxel/project_tree.hpp>

namespace voxel::cli {
namespace {

[[nodiscard]] std::string kind_key(EntryKind kind) {
    switch (kind) {
    case EntryKind::Folder:
        return "folder";
    case EntryKind::Vox:
        return "vox";
    case EntryKind::Scene:
        return "scene";
    case EntryKind::Prefab:
        return "prefab";
    case EntryKind::Source:
        return "source";
    case EntryKind::Text:
        return "text";
    case EntryKind::Other:
        break;
    }
    return "other";
}

[[nodiscard]] bool contains(std::string_view text, std::string_view needle) {
    if (needle.empty()) {
        return true;
    }
    const auto found =
        std::ranges::search(text, needle, [](char left, char right) {
            return std::tolower(static_cast<unsigned char>(left)) ==
                   std::tolower(static_cast<unsigned char>(right));
        });
    return !found.empty();
}

struct AssetFilter {
    std::string needle;
    std::string kind;
};

[[nodiscard]] Value asset_rows(Context& context, const AssetFilter& filter) {
    Value out = Value::array();
    for (const AssetIndexEntry& entry : context.assets().index().entries()) {
        if (!contains(entry.relative, filter.needle)) {
            continue;
        }
        const std::string entry_kind =
            kind_key(entry_kind_of(std::filesystem::path{entry.relative}));
        if (!filter.kind.empty() && entry_kind != filter.kind) {
            continue;
        }
        Value row = Value::object();
        row.set("path", entry.relative);
        row.set("asset", to_string(entry.id));
        row.set("kind", entry_kind);
        out.push(std::move(row));
    }
    return out;
}

} // namespace

OpResult asset_list(Context& context, const Invocation& call) {
    return rows(
        asset_rows(context, AssetFilter{{}, call.option_or("kind", {})}));
}

OpResult asset_find(Context& context, const Invocation& call) {
    return rows(asset_rows(context, AssetFilter{std::string{call.argument(0)},
                                                call.option_or("kind", {})}));
}

OpResult asset_show(Context& context, const Invocation& call) {
    const std::string_view wanted = call.argument(0);
    AssetIndex& index = context.assets().index();
    std::string relative{wanted};
    const std::optional<Guid> identity = guid_from_string(wanted);
    if (identity.has_value()) {
        relative = index.path_for(*identity);
    }
    const Guid asset = identity.value_or(index.id_for(relative));
    if (relative.empty() || !asset.valid()) {
        std::string message = "No asset in this project is ";
        message += wanted;
        return failed(ExitCode::Usage, "unknown_asset", std::move(message),
                      std::string{wanted}, {});
    }
    const std::filesystem::path absolute = context.absolute(relative);
    std::error_code problem;
    Value out = Value::object();
    out.set("path", relative);
    out.set("asset", to_string(asset));
    out.set("kind", kind_key(entry_kind_of(absolute)));
    out.set("absolute", absolute.generic_string());
    out.set("exists", std::filesystem::exists(absolute, problem));
    out.set("meta", asset_meta_path(absolute).generic_string());
    out.set("has_meta",
            std::filesystem::exists(asset_meta_path(absolute), problem));
    if (std::filesystem::is_regular_file(absolute, problem)) {
        out.set("size", static_cast<std::int64_t>(
                            std::filesystem::file_size(absolute, problem)));
    }
    return fields(std::move(out));
}

} // namespace voxel::cli
