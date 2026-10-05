#pragma once

#include "document/command.hpp"
#include "document/history.hpp"
#include "document/selection.hpp"

#include <filesystem>
#include <memory>
#include <string>
#include <string_view>
#include <voxel/document_file.hpp>

namespace voxel::authoring {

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

/** @brief An open scene, prefab or interface document with its history,
 * selection, file path and pending change notifications. */
class Document final {
  public:
    /** @brief Creates an empty scene document with no path. */
    Document() = default;
    /**
     * @brief Creates a document from its parts.
     * @param kind Document kind.
     * @param path File path, empty when unsaved.
     * @param state Initial content and settings.
     * @param asset Persistent asset identity.
     */
    Document(DocumentKind kind, std::filesystem::path path, DocumentState state,
             Guid asset);

    /**
     * @brief Creates a scene document from an asset.
     * @param path File path, empty when unsaved.
     * @param asset Scene asset to take content, settings and identity from.
     */
    [[nodiscard]] static Document scene(std::filesystem::path path,
                                        SceneAsset asset);
    /**
     * @brief Creates a prefab document from an asset.
     * @param path File path, empty when unsaved.
     * @param asset Prefab asset to take content and identity from.
     */
    [[nodiscard]] static Document prefab(std::filesystem::path path,
                                         PrefabAsset asset);
    /**
     * @brief Creates an interface document from an asset.
     * @param path File path, empty when unsaved.
     * @param asset Interface asset to take content and identity from.
     */
    [[nodiscard]] static Document ui(std::filesystem::path path, UiAsset asset);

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
    void set_asset(Guid asset) noexcept;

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
    void set_path(std::filesystem::path path);
    /** @brief Returns the file name, or an Untitled name when there is no path.
     */
    [[nodiscard]] std::string title() const;
    /** @brief Returns the title followed by an asterisk while there are unsaved
     * changes. */
    [[nodiscard]] std::string tab_label() const;
    /** @brief Tells whether the document differs from its last saved state. */
    [[nodiscard]] bool modified() const noexcept;

    /** @brief Returns the undo history. */
    [[nodiscard]] History& history() noexcept;
    /** @brief Returns the undo history. */
    [[nodiscard]] const History& history() const noexcept;
    /** @brief Returns the node selection. */
    [[nodiscard]] Selection& selection() noexcept;
    /** @brief Returns the node selection. */
    [[nodiscard]] const Selection& selection() const noexcept;

    /**
     * @brief Runs a command through the history, records the change it caused
     * and prunes the selection.
     * @param command Command to run.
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
    /** @brief Returns the strongest change noted since the last call and resets
     * it. */
    [[nodiscard]] DocumentChange take_change() noexcept;
    /** @brief Returns the node to focus since the last call and resets it. */
    [[nodiscard]] Guid take_focus() noexcept;
    /**
     * @brief Records that a change happened; a structural change outranks node
     * changes.
     * @param change Kind of change.
     */
    void note_change(DocumentChange change) noexcept;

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
    void set_saved_at(std::filesystem::file_time_type stamp) noexcept;

  private:
    /**
     * @brief Notes the change a history step made, adopts its focus node and
     * prunes the selection; unapplied steps are ignored.
     * @param step Step returned by the history.
     */
    void after(const HistoryStep& step);

    DocumentKind kind_{DocumentKind::Scene};
    DocumentState state_;
    Guid asset_{};
    std::filesystem::path path_;
    History history_;
    Selection selection_;
    DocumentChange pending_{DocumentChange::None};
    Guid focus_{};
    std::filesystem::file_time_type saved_at_{};
};

/**
 * @brief Loads a document from disk, choosing the kind from the extension.
 * @param path File to load.
 */
[[nodiscard]] Document load_document(const std::filesystem::path& path);
/**
 * @brief Parses document text of a given kind into editable state.
 * @param kind Kind of document the text holds.
 * @param text File contents.
 * @param fallback Settings used for kinds that carry none.
 */
[[nodiscard]] DocumentState read_document_text(DocumentKind kind,
                                               std::string_view text,
                                               const SceneSettings& fallback);
/**
 * @brief Writes a document to a file in the format of its kind.
 * @param document Document to save.
 * @param path Destination file.
 * @param backup_directory Where to keep a backup of an overwritten file; empty
 * for none.
 * @return The asset identity of the written file.
 */
Guid save_document_file(const Document& document,
                        const std::filesystem::path& path,
                        const std::filesystem::path& backup_directory = {});

} // namespace voxel::authoring
