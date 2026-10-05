#pragma once

#include "authoring/command.hpp"

#include <chrono>
#include <cstddef>
#include <cstdint>
#include <filesystem>
#include <memory>
#include <span>
#include <string>
#include <string_view>
#include <vector>
#include <voxel/entity_document.hpp>
#include <voxel/scene_asset.hpp>

namespace voxel {
class ByteWriter;
} // namespace voxel

namespace voxel::authoring {

enum class AuthoringOp : std::uint8_t;

/**
 * @brief Returns the file extension, with its dot, used by a document kind.
 * @param kind Document kind.
 */
[[nodiscard]] std::string_view document_extension(DocumentKind kind) noexcept;
/**
 * @brief Returns the human-readable name of a document kind.
 * @param kind Document kind.
 */
[[nodiscard]] std::string_view document_label(DocumentKind kind) noexcept;
/**
 * @brief Classifies a path by its extension; anything but .prefab and .ui is a
 * scene.
 * @param path File path.
 */
[[nodiscard]] DocumentKind
document_kind_of(const std::filesystem::path& path) noexcept;

class Document;

/** @brief Where a document lives in Rust: the token of its list and its
 * identifier in that list. */
struct DocumentLocation {
    std::uint64_t list{};
    std::uint64_t id{};
};

/** @brief A read copy of a document's undo history, refreshed from the Rust
 * history after every call that can change it. */
class History final {
  public:
    /** @brief Tells whether a command can be undone. */
    [[nodiscard]] bool can_undo() const noexcept;
    /** @brief Tells whether a command can be redone. */
    [[nodiscard]] bool can_redo() const noexcept;
    /** @brief Returns the name of the command undo would revert, or an empty
     * string. */
    [[nodiscard]] std::string_view undo_name() const noexcept;
    /** @brief Returns the name of the command redo would apply, or an empty
     * string. */
    [[nodiscard]] std::string_view redo_name() const noexcept;
    /** @brief Tells whether the current position is the saved state. */
    [[nodiscard]] bool saved() const noexcept;
    /** @brief Returns the number of commands currently applied. */
    [[nodiscard]] std::size_t depth() const noexcept;

  private:
    friend class Document;

    bool can_undo_{false};
    bool can_redo_{false};
    std::string undo_name_;
    std::string redo_name_;
    bool saved_{true};
    std::size_t depth_{};
};

/** @brief An ordered set of selected document nodes with one primary node, the
 * most recently selected; the Rust document holds it and each change goes
 * there. */
class Selection final {
  public:
    /** @brief Deselects every node. */
    void clear();
    /**
     * @brief Replaces the selection with a single node; an invalid Guid leaves
     * it empty.
     * @param node Node to select.
     */
    void set(Guid node);
    /**
     * @brief Adds a node and makes it primary; an already selected node only
     * becomes primary.
     * @param node Node to add.
     */
    void add(Guid node);
    /**
     * @brief Removes a node; the last remaining node becomes primary.
     * @param node Node to remove.
     */
    void remove(Guid node);
    /**
     * @brief Removes the node when selected, otherwise adds it.
     * @param node Node to toggle.
     */
    void toggle(Guid node);

    /**
     * @brief Tells whether the node is selected.
     * @param node Node to look for.
     */
    [[nodiscard]] bool contains(Guid node) const noexcept;
    /** @brief Tells whether nothing is selected. */
    [[nodiscard]] bool empty() const noexcept;
    /** @brief Returns the primary node, or an invalid Guid when nothing is
     * selected. */
    [[nodiscard]] Guid primary() const noexcept;
    /** @brief Returns the selected nodes in selection order. */
    [[nodiscard]] std::span<const Guid> nodes() const noexcept;

  private:
    friend class Document;

    /**
     * @brief Creates an empty selection of a document.
     * @param owner Document whose Rust selection this mirrors.
     */
    explicit Selection(Document& owner) noexcept;
    /**
     * @brief Runs a selection operation in Rust and adopts the result.
     * @param op Operation to run.
     * @param node Node the operation names.
     */
    void run(AuthoringOp op, Guid node);

    Document* owner_;
    std::vector<Guid> nodes_;
    Guid primary_{};
};

/** @brief An open scene, prefab or interface document with its history,
 * selection, file path and pending change notifications. The document lives in
 * Rust; this class names it and keeps a read copy of its content, refreshed
 * after every call that can change it. */
class Document final {
  public:
    /** @brief Creates an empty scene document with no path. */
    Document();
    /**
     * @brief Creates a document from its parts.
     * @param kind Document kind.
     * @param path File path, empty when unsaved.
     * @param state Initial content and settings.
     * @param asset Persistent asset identity.
     */
    Document(DocumentKind kind, const std::filesystem::path& path,
             const DocumentState& state, Guid asset);
    /** @brief Releases the document. */
    ~Document();

    /** @brief Takes over the document of another, which is left unusable. */
    Document(Document&& other) noexcept;
    /** @brief Releases this document and takes over that of another. */
    Document& operator=(Document&& other) noexcept;
    Document(const Document&) = delete;
    Document& operator=(const Document&) = delete;

    /**
     * @brief Creates a scene document from an asset.
     * @param path File path, empty when unsaved.
     * @param asset Scene asset to take content, settings and identity from.
     */
    [[nodiscard]] static Document scene(const std::filesystem::path& path,
                                        SceneAsset asset);
    /**
     * @brief Creates a prefab document from an asset.
     * @param path File path, empty when unsaved.
     * @param asset Prefab asset to take content and identity from.
     */
    [[nodiscard]] static Document prefab(const std::filesystem::path& path,
                                         PrefabAsset asset);
    /**
     * @brief Creates an interface document from an asset.
     * @param path File path, empty when unsaved.
     * @param asset Interface asset to take content and identity from.
     */
    [[nodiscard]] static Document ui(const std::filesystem::path& path,
                                     UiAsset asset);
    /**
     * @brief Loads a document from disk, choosing the kind from the extension.
     * @param path File to load.
     * @throws std::runtime_error When the file cannot be read or parsed.
     */
    [[nodiscard]] static Document load(const std::filesystem::path& path);
    /**
     * @brief Names a document that lives in a list.
     * @param location The list and the document in it.
     */
    [[nodiscard]] static Document attach(const DocumentLocation& location);

    /** @brief Returns the document kind. */
    [[nodiscard]] DocumentKind kind() const noexcept;
    /** @brief Returns the entities and instances of the document. */
    [[nodiscard]] const EntityDocument& content() const noexcept;
    /** @brief Returns the scene settings; only scene documents author them. */
    [[nodiscard]] const SceneSettings& settings() const noexcept;
    /** @brief Returns the whole editable state. */
    [[nodiscard]] const DocumentState& state() const noexcept;
    /** @brief Returns the persistent asset identity. */
    [[nodiscard]] Guid asset() const noexcept;
    /**
     * @brief Sets the persistent asset identity.
     * @param asset New identity.
     */
    void set_asset(Guid asset);

    /** @brief Returns the document as a scene asset. */
    [[nodiscard]] SceneAsset as_scene() const;
    /** @brief Returns the document as a prefab asset. */
    [[nodiscard]] PrefabAsset as_prefab() const;
    /** @brief Returns the document as an interface asset. */
    [[nodiscard]] UiAsset as_ui() const;

    /** @brief Returns the file path, empty when the document was never saved.
     */
    [[nodiscard]] const std::filesystem::path& path() const noexcept;
    /**
     * @brief Sets the file path.
     * @param path New path.
     */
    void set_path(const std::filesystem::path& path);
    /** @brief Returns the file name, or an Untitled name when there is no path.
     */
    [[nodiscard]] std::string title() const;
    /** @brief Returns the title followed by an asterisk while there are unsaved
     * changes. */
    [[nodiscard]] std::string tab_label() const;
    /** @brief Tells whether the document differs from its last saved state. */
    [[nodiscard]] bool modified() const noexcept;

    /** @brief Returns the undo history. */
    [[nodiscard]] const History& history() const noexcept;
    /** @brief Returns the node selection. */
    [[nodiscard]] Selection& selection() noexcept;
    /** @brief Returns the node selection. */
    [[nodiscard]] const Selection& selection() const noexcept;

    /**
     * @brief Runs a command through the history, records the change it caused
     * and prunes the selection.
     * @param command Command to run; a null command does nothing.
     */
    void apply(std::unique_ptr<Command> command);
    /** @brief Undoes the latest command and records the change it caused. */
    void undo();
    /** @brief Redoes the latest undone command and records the change it
     * caused. */
    void redo();

    /**
     * @brief Overwrites an entity record without an undo entry, as a live drag
     * preview; unknown entities are ignored.
     * @param id Entity to overwrite.
     * @param value New record.
     */
    void preview_entity(Guid id, const EntityRecord& value);
    /**
     * @brief Overwrites a prefab instance record without an undo entry; unknown
     * instances are ignored.
     * @param id Instance to overwrite.
     * @param value New record.
     */
    void preview_instance(Guid id, const PrefabInstanceRecord& value);
    /**
     * @brief Sets an entity's or instance's transform without an undo entry,
     * as a live drag preview; unknown nodes are ignored.
     * @param node Entity or instance node.
     * @param transform Transform to show.
     */
    void preview_transform(Guid node, const Transform& transform);
    /** @brief Returns the strongest change noted since the last call and resets
     * it. */
    [[nodiscard]] DocumentChange take_change() const;
    /** @brief Returns the node to focus since the last call and resets it. */
    [[nodiscard]] Guid take_focus() const;
    /**
     * @brief Records that a change happened; a structural change outranks node
     * changes.
     * @param change Kind of change.
     */
    void note_change(DocumentChange change) const;

    /** @brief Serializes the document to its file format. */
    [[nodiscard]] std::string text() const;

    /** @brief Marks the current history position as the saved state. */
    void mark_saved();
    /** @brief Returns the file timestamp recorded at the last save or load. */
    [[nodiscard]] std::filesystem::file_time_type saved_at() const noexcept;
    /**
     * @brief Records the file timestamp of the last save or load.
     * @param stamp File modification time.
     */
    void set_saved_at(std::filesystem::file_time_type stamp);

    /** @brief Returns the identifier of the document in its list. */
    [[nodiscard]] std::uint64_t id() const noexcept;
    /** @brief Returns the token of the list that holds the document. */
    [[nodiscard]] std::uint64_t list_token() const noexcept;
    /**
     * @brief Runs an operation on this document in Rust without refreshing the
     * read copy.
     * @param op Operation to run.
     * @param request Request bytes.
     * @return The answer bytes.
     * @throws std::runtime_error With the crate's message when it refuses.
     */
    [[nodiscard]] std::vector<std::uint8_t>
    call(AuthoringOp op, const ByteWriter& request) const;
    /**
     * @brief Runs an operation that can change the document, then refreshes
     * the read copy.
     * @param op Operation to run.
     * @param request Request bytes.
     * @return The answer bytes.
     * @throws std::runtime_error With the crate's message when it refuses.
     */
    std::vector<std::uint8_t> edit(AuthoringOp op, const ByteWriter& request);
    /** @brief Refreshes the read copy from the Rust document. */
    void refresh();

  private:
    struct Link;

    /**
     * @brief Takes a link to a document and refreshes the read copy.
     * @param link Where the document lives.
     */
    explicit Document(std::unique_ptr<Link> link);

    std::unique_ptr<Link> link_;
    DocumentKind kind_{DocumentKind::Scene};
    DocumentState state_;
    Guid asset_{};
    std::filesystem::path path_;
    std::string title_;
    std::string tab_label_;
    bool modified_{false};
    std::filesystem::file_time_type saved_at_{};
    std::uint64_t revision_{};
    History history_;
    Selection selection_;
};

/**
 * @brief Loads a document from disk, choosing the kind from the extension.
 * @param path File to load.
 * @throws std::runtime_error When the file cannot be read or parsed.
 */
[[nodiscard]] Document load_document(const std::filesystem::path& path);
/**
 * @brief Writes a document to a file in the format of its kind.
 * @param document Document to save.
 * @param path Destination file.
 * @param backup_directory Where to keep a backup of an overwritten file; empty
 * for none.
 * @return The asset identity of the written file.
 * @throws std::runtime_error When the file cannot be written.
 */
Guid save_document_file(const Document& document,
                        const std::filesystem::path& path,
                        const std::filesystem::path& backup_directory = {});

} // namespace voxel::authoring
