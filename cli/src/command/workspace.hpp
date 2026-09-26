#pragma once

#include "command/address.hpp"
#include "command/context.hpp"
#include "document/document.hpp"
#include "output/result.hpp"

#include <memory>
#include <optional>
#include <string>
#include <string_view>
#include <voxel/project_tree.hpp>

namespace voxel::cli {

struct OpenDocument {
    Located located;
    authoring::Document document;
    std::filesystem::file_time_type opened_at{};
    std::string label;
    bool dirty{false};
};

[[nodiscard]] std::unique_ptr<OpenDocument>
load_document(Context& context, std::string_view spec, Failure& failure);

[[nodiscard]] std::unique_ptr<OpenDocument>
fetch_document(Context& context, const Located& located, Failure& failure);

[[nodiscard]] std::optional<Failure> write_document(Context& context,
                                                    OpenDocument& open);

[[nodiscard]] std::optional<Failure>
resolve_node(const OpenDocument& open, const Address& address, Guid& node);

[[nodiscard]] Guid node_or_default(const OpenDocument& open,
                                   const Address& address);

[[nodiscard]] OpenDocument*
open_document(Context& context, std::string_view spec, Failure& failure);

struct AssetFile {
    std::string relative;
    std::filesystem::path absolute;
};

struct AssetKindCheck {
    EntryKind kind{EntryKind::Other};
    std::string_view error;
    std::string_view noun;
};

[[nodiscard]] std::optional<Failure>
locate_asset_file(Context& context, std::string_view wanted,
                  const AssetKindCheck& check, AssetFile& file);

[[nodiscard]] OpResult dry_run(Value result, std::string command);
[[nodiscard]] OpResult saved(Context& context, OpenDocument& open, Value result,
                             std::string command);

} // namespace voxel::cli
