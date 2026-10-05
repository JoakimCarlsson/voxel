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

/** @brief A parsed document address of the form document#entity@instance. */
struct Address {
    std::string document;
    Guid entity{};
    Guid instance{};

    /**
     * @brief Reports whether the address names a document.
     * @return True when the document part is not empty.
     */
    [[nodiscard]] bool has_document() const noexcept {
        return !document.empty();
    }
};

/**
 * @brief Parses text of the form document, document#entity or
 * document@instance.
 * @param text The address text.
 * @param address Receives the parsed parts; reset to empty first.
 * @return False when the text is empty or an identity part is malformed.
 */
[[nodiscard]] bool parse_address(std::string_view text, Address& address);
/**
 * @brief Formats a document, an optional entity and an optional instance as one
 * address.
 * @param document The document path or text.
 * @param entity Appended after '#' when valid.
 * @param instance Appended after '@' when valid.
 * @return The address text.
 */
[[nodiscard]] std::string format_address(std::string_view document, Guid entity,
                                         Guid instance = {});

/** @brief A document resolved to a file inside the project. */
struct Located {
    std::filesystem::path path;
    std::string relative;
    Guid asset{};
    authoring::DocumentKind kind{authoring::DocumentKind::Scene};
};

/**
 * @brief Resolves a document path or asset identity to an existing scene,
 * prefab or interface file.
 * @param context The command context whose project is searched.
 * @param document A project-relative path, an absolute path or an asset
 * identity.
 * @param failure Receives the reason when resolution fails.
 * @return The located document, or an empty optional on failure.
 */
[[nodiscard]] std::optional<Located>
resolve_document(Context& context, std::string_view document, Failure& failure);

} // namespace voxel::cli
