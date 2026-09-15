#pragma once

#include "command/context.hpp"
#include "document/document.hpp"
#include "output/result.hpp"

#include <filesystem>
#include <optional>
#include <string>
#include <string_view>
#include <voxel/document_file.hpp>
#include <voxel/guid.hpp>

namespace voxel::cli {

struct Address {
    std::string document;
    Guid entity{};
    Guid instance{};

    [[nodiscard]] bool has_document() const noexcept {
        return !document.empty();
    }
};

[[nodiscard]] bool parse_address(std::string_view text, Address& address);
[[nodiscard]] std::string format_address(std::string_view document, Guid entity,
                                         Guid instance = {});

struct Located {
    std::filesystem::path path;
    std::string relative;
    Guid asset{};
    authoring::DocumentKind kind{authoring::DocumentKind::Scene};
};

[[nodiscard]] std::optional<Located>
resolve_document(Context& context, std::string_view document, Failure& failure);

} // namespace voxel::cli
