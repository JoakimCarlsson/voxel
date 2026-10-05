#include "assets/document_bridge.hpp"

#include <voxel/document_file.hpp>

namespace voxel {
namespace {

/**
 * @brief Builds the request that opens a document of a format.
 * @param format Document format.
 * @return A request holding the format code.
 */
[[nodiscard]] ByteWriter request_for(DocumentFormat format) {
    ByteWriter request;
    request.u8(static_cast<std::uint8_t>(format));
    return request;
}

/**
 * @brief Parses document text through the Rust crate.
 * @param format Document format.
 * @param source Document text.
 * @return The answer holding the parsed asset.
 */
[[nodiscard]] std::vector<std::uint8_t> read_text(DocumentFormat format,
                                                  std::string_view source) {
    ByteWriter request = request_for(format);
    request.string(source);
    return document_call(DocumentOp::ReadText, request);
}

/**
 * @brief Loads a document file through the Rust crate.
 * @param format Document format.
 * @param path File to load.
 * @return The answer holding the parsed asset and its sidecar identity.
 */
[[nodiscard]] std::vector<std::uint8_t>
load_file(DocumentFormat format, const std::filesystem::path& path) {
    ByteWriter request = request_for(format);
    request.string(path_text(path));
    return document_call(DocumentOp::Load, request);
}

/**
 * @brief Serialises a prefab or interface asset to text.
 * @param format Document format.
 * @param id Asset identity.
 * @param content Entities and instances.
 * @return The document text.
 */
[[nodiscard]] std::string write_entity_text(DocumentFormat format, Guid id,
                                            const EntityDocument& content) {
    ByteWriter request = request_for(format);
    put_entity_asset(request, id, content);
    const std::vector<std::uint8_t> answer =
        document_call(DocumentOp::WriteText, request);
    return std::string{reinterpret_cast<const char*>(answer.data()),
                       answer.size()};
}

/**
 * @brief Saves a prefab or interface asset and its sidecar.
 * @param format Document format.
 * @param asset Identity and content to save.
 * @param path Destination file.
 * @param backup_directory Directory receiving a backup of the replaced file.
 * @return The identity stored in the sidecar.
 */
[[nodiscard]] Guid save_entity(DocumentFormat format, Guid id,
                               const EntityDocument& content,
                               const std::filesystem::path& path,
                               const std::filesystem::path& backup_directory) {
    ByteWriter request = request_for(format);
    put_entity_asset(request, id, content);
    request.string(path_text(path));
    request.string(path_text(backup_directory));
    const std::vector<std::uint8_t> answer =
        document_call(DocumentOp::Save, request);
    ByteReader reader{answer};
    return reader.guid();
}

} // namespace

std::string write_scene_text(const SceneAsset& asset) {
    ByteWriter request = request_for(DocumentFormat::Scene);
    put_scene(request, asset);
    const std::vector<std::uint8_t> answer =
        document_call(DocumentOp::WriteText, request);
    return std::string{reinterpret_cast<const char*>(answer.data()),
                       answer.size()};
}

SceneAsset read_scene_text(std::string_view source) {
    const std::vector<std::uint8_t> answer =
        read_text(DocumentFormat::Scene, source);
    ByteReader reader{answer};
    return get_scene(reader);
}

std::string write_prefab_text(const PrefabAsset& asset) {
    return write_entity_text(DocumentFormat::Prefab, asset.id, asset.content);
}

PrefabAsset read_prefab_text(std::string_view source) {
    const std::vector<std::uint8_t> answer =
        read_text(DocumentFormat::Prefab, source);
    ByteReader reader{answer};
    PrefabAsset asset;
    asset.content = get_entity_asset(reader, asset.id);
    return asset;
}

std::string write_ui_text(const UiAsset& asset) {
    return write_entity_text(DocumentFormat::Ui, asset.id, asset.content);
}

UiAsset read_ui_text(std::string_view source) {
    const std::vector<std::uint8_t> answer =
        read_text(DocumentFormat::Ui, source);
    ByteReader reader{answer};
    UiAsset asset;
    asset.content = get_entity_asset(reader, asset.id);
    return asset;
}

SceneAsset load_scene(const std::filesystem::path& path) {
    const std::vector<std::uint8_t> answer =
        load_file(DocumentFormat::Scene, path);
    ByteReader reader{answer};
    return get_scene(reader);
}

PrefabAsset load_prefab(const std::filesystem::path& path) {
    const std::vector<std::uint8_t> answer =
        load_file(DocumentFormat::Prefab, path);
    ByteReader reader{answer};
    PrefabAsset asset;
    asset.content = get_entity_asset(reader, asset.id);
    return asset;
}

UiAsset load_ui(const std::filesystem::path& path) {
    const std::vector<std::uint8_t> answer =
        load_file(DocumentFormat::Ui, path);
    ByteReader reader{answer};
    UiAsset asset;
    asset.content = get_entity_asset(reader, asset.id);
    return asset;
}

Guid save_scene(const SceneAsset& asset, const std::filesystem::path& path,
                const std::filesystem::path& backup_directory) {
    ByteWriter request = request_for(DocumentFormat::Scene);
    put_scene(request, asset);
    request.string(path_text(path));
    request.string(path_text(backup_directory));
    const std::vector<std::uint8_t> answer =
        document_call(DocumentOp::Save, request);
    ByteReader reader{answer};
    return reader.guid();
}

Guid save_prefab(const PrefabAsset& asset, const std::filesystem::path& path,
                 const std::filesystem::path& backup_directory) {
    return save_entity(DocumentFormat::Prefab, asset.id, asset.content, path,
                       backup_directory);
}

Guid save_ui(const UiAsset& asset, const std::filesystem::path& path,
             const std::filesystem::path& backup_directory) {
    return save_entity(DocumentFormat::Ui, asset.id, asset.content, path,
                       backup_directory);
}

} // namespace voxel
