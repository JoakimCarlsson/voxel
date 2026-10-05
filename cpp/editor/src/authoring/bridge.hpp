#pragma once

#include "assets/document_bridge.hpp"

#include <chrono>
#include <cstdint>
#include <filesystem>
#include <span>
#include <string>
#include <string_view>
#include <vector>
#include <voxel/component_type.hpp>
#include <voxel/entity_document.hpp>
#include <voxel/scene_asset.hpp>

extern "C" {

/** @brief Creates an empty list of open documents and returns its token. */
std::uint64_t voxel_authoring_list_create();
/** @brief Drops a list of open documents with every document in it. */
void voxel_authoring_list_close(std::uint64_t list);
/** @brief Creates a stopped session server and returns its token. */
std::uint64_t voxel_authoring_server_create();
/** @brief Drops a session server, stopping it. */
void voxel_authoring_server_close(std::uint64_t server);
/**
 * @brief Runs one operation of the Rust authoring crate.
 * @param op Operation code, one of voxel::authoring::AuthoringOp.
 * @param list Token of the list of open documents the operation acts on.
 * @param subject Document identifier, source list token or server token,
 * according to the operation.
 * @param input Request bytes in the layout of
 * `crates/voxel_native/src/ffi/document_layout.rs`; may be null when length is
 * zero.
 * @param length Size of input.
 * @param output Receives the answer.
 * @param message Receives a UTF-8 description on a failure.
 * @return voxel::voxel_document_ok, voxel::voxel_document_buffer_too_small or a
 * failure status.
 */
std::int32_t voxel_authoring_call(std::uint32_t op, std::uint64_t list,
                                  std::uint64_t subject,
                                  const std::uint8_t* input, std::size_t length,
                                  VoxelDocumentBuffer* output,
                                  VoxelDocumentBuffer* message);

} // extern "C"

namespace voxel::authoring {

/** @brief Operation codes of voxel_authoring_call; mirror `authoring.rs`,
 * `authoring_edit.rs` and `authoring_session.rs`. */
enum class AuthoringOp : std::uint8_t {
    ListLayout = 0,
    ListAdd = 1,
    ListCreateDocument = 2,
    ListLoad = 3,
    ListAdopt = 4,
    ListCloseDocument = 5,
    ListSetCurrent = 6,
    ListFind = 7,
    DocumentSnapshot = 20,
    DocumentSetPath = 21,
    DocumentSetAsset = 22,
    DocumentSetSavedAt = 23,
    DocumentMarkSaved = 24,
    DocumentApply = 25,
    DocumentUndo = 26,
    DocumentRedo = 27,
    DocumentPreviewEntity = 28,
    DocumentPreviewInstance = 29,
    SelectionSet = 30,
    SelectionAdd = 31,
    SelectionRemove = 32,
    SelectionToggle = 33,
    SelectionClear = 34,
    DocumentTakeChange = 35,
    DocumentTakeFocus = 36,
    DocumentNoteChange = 37,
    DocumentText = 38,
    DocumentSaveFile = 39,
    DocumentReload = 40,
    ChangedOnDisk = 41,
    ComponentAdded = 50,
    ComponentRemoved = 51,
    SetComponentEnabled = 52,
    ResetComponent = 53,
    MoveComponent = 54,
    PasteComponentValues = 55,
    OrphanedOverrides = 56,
    SetInstanceOverride = 57,
    ClearInstanceOverride = 58,
    ClearInstanceOverrides = 59,
    MergeOverrides = 60,
    UnpackInstance = 61,
    ExtractedPrefab = 62,
    PreviewNodeTransform = 63,
    CommitNodeTransform = 64,
    VoxEntity = 65,
    PrefabInstance = 66,
    CreateEntries = 67,
    InterfaceParent = 68,
    CreationParent = 69,
    CreateEntity = 70,
    RenameNode = 71,
    RemoveNodes = 72,
    CreateEmptyParent = 73,
    MoveNodes = 74,
    SetNodesActive = 75,
    InsertNodes = 76,
    InstantiateAsset = 77,
    ServerStart = 80,
    ServerStop = 81,
    ServerSetAllowed = 82,
    ServerState = 83,
    ServerPoll = 84,
    SessionAsk = 85,
};

/**
 * @brief Runs an operation of the Rust authoring crate, growing the answer
 * buffer when the first one is too small.
 * @param op Operation to run.
 * @param list Token of the list of open documents.
 * @param subject Document identifier, source list token or server token.
 * @param request Request bytes.
 * @return The answer bytes.
 * @throws std::runtime_error With the crate's message when it refuses.
 */
[[nodiscard]] std::vector<std::uint8_t>
authoring_call(AuthoringOp op, std::uint64_t list, std::uint64_t subject,
               const ByteWriter& request);

/**
 * @brief Converts a file time to the nanoseconds the crate records; zero means
 * unknown.
 * @param stamp File time; a default value is unknown.
 */
[[nodiscard]] std::int64_t wire_time(std::filesystem::file_time_type stamp);
/**
 * @brief Converts recorded nanoseconds to a file time.
 * @param nanos Nanoseconds since the Unix epoch; zero is unknown.
 */
[[nodiscard]] std::filesystem::file_time_type
time_from_wire(std::int64_t nanos);

/**
 * @brief Appends an entity record as a document of one entity.
 * @param out Request being built.
 * @param entity Record to append.
 */
void put_entity_record(ByteWriter& out, const EntityRecord& entity);
/**
 * @brief Reads an entity record.
 * @param in Answer being read.
 * @throws std::runtime_error When the answer holds no entity.
 */
[[nodiscard]] EntityRecord get_entity_record(ByteReader& in);
/**
 * @brief Appends a component record as an entity of one component.
 * @param out Request being built.
 * @param component Record to append.
 */
void put_component_record(ByteWriter& out, const ComponentRecord& component);
/**
 * @brief Appends a prefab instance record as a document of one instance.
 * @param out Request being built.
 * @param instance Record to append.
 */
void put_instance_record(ByteWriter& out, const PrefabInstanceRecord& instance);
/**
 * @brief Reads a prefab instance record.
 * @param in Answer being read.
 * @throws std::runtime_error When the answer holds no instance.
 */
[[nodiscard]] PrefabInstanceRecord get_instance_record(ByteReader& in);
/**
 * @brief Appends the identity, content and settings of a document.
 * @param out Request being built.
 * @param asset Asset identity.
 * @param content Entities and instances.
 * @param settings Scene settings.
 */
void put_state(ByteWriter& out, Guid asset, const EntityDocument& content,
               const SceneSettings& settings);
/**
 * @brief Appends the component types edits are checked against.
 * @param out Request being built.
 * @param registry Registry whose types to append.
 */
void put_registry(ByteWriter& out, const ComponentRegistry& registry);
/**
 * @brief Appends a run of identifiers.
 * @param out Request being built.
 * @param guids Identifiers to append.
 */
void put_guids(ByteWriter& out, std::span<const Guid> guids);
/**
 * @brief Reads a run of identifiers.
 * @param in Answer being read.
 * @throws std::runtime_error When the answer is malformed.
 */
[[nodiscard]] std::vector<Guid> get_guids(ByteReader& in);
/**
 * @brief Appends a reference to an asset.
 * @param out Request being built.
 * @param reference Reference to append.
 */
void put_asset_reference(ByteWriter& out, const AssetReference& reference);
/**
 * @brief Reads the outcome of a fallible operation: true when it succeeded,
 * otherwise the failure text is read into the error.
 * @param in Answer being read.
 * @param error Receives the failure description.
 */
[[nodiscard]] bool read_outcome(ByteReader& in, std::string& error);

} // namespace voxel::authoring
