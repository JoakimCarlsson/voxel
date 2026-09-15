#pragma once

#include "command/address.hpp"
#include "command/context.hpp"
#include "document/document.hpp"
#include "output/result.hpp"

#include <optional>
#include <string_view>

namespace voxel::cli {

struct OpenDocument {
    Located located;
    authoring::Document document;
    std::filesystem::file_time_type opened_at{};
};

[[nodiscard]] std::optional<OpenDocument>
open_document(Context& context, std::string_view spec, Failure& failure);

[[nodiscard]] std::optional<Failure> write_document(Context& context,
                                                    OpenDocument& open);

[[nodiscard]] std::optional<Failure>
resolve_node(const OpenDocument& open, const Address& address, Guid& node);

[[nodiscard]] Guid node_or_default(const OpenDocument& open,
                                   const Address& address);

} // namespace voxel::cli
