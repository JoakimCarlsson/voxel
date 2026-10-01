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

/**
 * @brief A document loaded for editing together with its location and unsaved
 * state.
 */
struct OpenDocument {
    Located located;
    authoring::Document document;
    std::filesystem::file_time_type opened_at{};
    std::string label;
    bool dirty{false};
};

/**
 * @brief Loads a document from disk.
 * @param context The command context.
 * @param spec A document path or asset identity.
 * @param failure Receives the reason when loading fails.
 * @return The loaded document, or null on failure.
 */
[[nodiscard]] std::unique_ptr<OpenDocument>
load_document(Context& context, std::string_view spec, Failure& failure);

/**
 * @brief Fetches a document's current text from the attached editor.
 * @param context The command context, which must hold a session.
 * @param located The document to fetch.
 * @param failure Receives the reason when the editor refuses or the text is
 * rejected.
 * @return The document, or null on failure.
 */
[[nodiscard]] std::unique_ptr<OpenDocument>
fetch_document(Context& context, const Located& located, Failure& failure);

/**
 * @brief Saves a document to disk, or sends it to the attached editor.
 * @param context The command context.
 * @param open The document to write; its dirty flag is cleared on success.
 * @return The failure, or an empty optional on success.
 */
[[nodiscard]] std::optional<Failure> write_document(Context& context,
                                                    OpenDocument& open);

/**
 * @brief Checks that an address names an entity of the document.
 * @param open The document.
 * @param address The address to check.
 * @param node Receives the entity identity on success.
 * @return The failure, or an empty optional on success.
 */
[[nodiscard]] std::optional<Failure>
resolve_node(const OpenDocument& open, const Address& address, Guid& node);

/**
 * @brief Returns the entity an address names, if it exists in the document.
 * @param open The document.
 * @param address The address.
 * @return The entity identity, or an invalid identity.
 */
[[nodiscard]] Guid node_or_default(const OpenDocument& open,
                                   const Address& address);

/**
 * @brief Returns the context's open copy of a document.
 * @param context The command context.
 * @param spec A document path or asset identity.
 * @param failure Receives the reason on failure.
 * @return The open document, or null on failure.
 */
[[nodiscard]] OpenDocument*
open_document(Context& context, std::string_view spec, Failure& failure);

/** @brief An asset's project-relative and absolute paths. */
struct AssetFile {
    std::string relative;
    std::filesystem::path absolute;
};

/**
 * @brief The kind an asset file must have, with the error key and noun used
 * when it does not.
 */
struct AssetKindCheck {
    EntryKind kind{EntryKind::Other};
    std::string_view error;
    std::string_view noun;
};

/**
 * @brief Resolves an asset path or identity to an existing file of the required
 * kind.
 * @param context The command context.
 * @param wanted A project-relative path or asset identity.
 * @param check The required kind and the wording of the failure.
 * @param file Receives the paths on success.
 * @return The failure, or an empty optional on success.
 */
[[nodiscard]] std::optional<Failure>
locate_asset_file(Context& context, std::string_view wanted,
                  const AssetKindCheck& check, AssetFile& file);

/**
 * @brief Builds the result of a command run with --dry-run.
 * @param result The fields the command would report.
 * @param command The command's name.
 * @return A field result marked as a dry run.
 */
[[nodiscard]] OpResult dry_run(Value result, std::string command);
/**
 * @brief Marks a document edited and saves it unless saves are deferred.
 * @param context The command context.
 * @param open The edited document; labelled with the command name.
 * @param result The fields to report.
 * @param command The command's name.
 * @return The field result, or the save failure.
 */
[[nodiscard]] OpResult saved(Context& context, OpenDocument& open, Value result,
                             std::string command);

} // namespace voxel::cli
