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

[[nodiscard]] std::string_view document_extension(DocumentKind kind) noexcept;
[[nodiscard]] std::string_view document_label(DocumentKind kind) noexcept;
[[nodiscard]] DocumentKind
document_kind_of(const std::filesystem::path& path) noexcept;

class Document final {
  public:
    Document() = default;
    Document(DocumentKind kind, std::filesystem::path path, DocumentState state,
             Guid asset);

    [[nodiscard]] static Document scene(std::filesystem::path path,
                                        SceneAsset asset);
    [[nodiscard]] static Document prefab(std::filesystem::path path,
                                         PrefabAsset asset);
    [[nodiscard]] static Document ui(std::filesystem::path path, UiAsset asset);

    [[nodiscard]] DocumentKind kind() const noexcept;
    [[nodiscard]] const EntityDocument& content() const noexcept;
    [[nodiscard]] const SceneSettings& settings() const noexcept;
    [[nodiscard]] const DocumentState& state() const noexcept;
    [[nodiscard]] Guid asset() const noexcept;
    void set_asset(Guid asset) noexcept;

    [[nodiscard]] SceneAsset as_scene() const;
    [[nodiscard]] PrefabAsset as_prefab() const;
    [[nodiscard]] UiAsset as_ui() const;

    [[nodiscard]] const std::filesystem::path& path() const noexcept;
    void set_path(std::filesystem::path path);
    [[nodiscard]] std::string title() const;
    [[nodiscard]] std::string tab_label() const;
    [[nodiscard]] bool modified() const noexcept;

    [[nodiscard]] History& history() noexcept;
    [[nodiscard]] const History& history() const noexcept;
    [[nodiscard]] Selection& selection() noexcept;
    [[nodiscard]] const Selection& selection() const noexcept;

    void apply(std::unique_ptr<Command> command);
    void undo();
    void redo();

    void preview_entity(Guid id, const EntityRecord& value);
    void preview_instance(Guid id, const PrefabInstanceRecord& value);
    [[nodiscard]] DocumentChange take_change() noexcept;
    [[nodiscard]] Guid take_focus() noexcept;
    void note_change(DocumentChange change) noexcept;

    [[nodiscard]] std::string text() const;

    void mark_saved();
    [[nodiscard]] std::filesystem::file_time_type saved_at() const noexcept;
    void set_saved_at(std::filesystem::file_time_type stamp) noexcept;

  private:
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

[[nodiscard]] Document load_document(const std::filesystem::path& path);
[[nodiscard]] DocumentState read_document_text(DocumentKind kind,
                                               std::string_view text,
                                               const SceneSettings& fallback);
Guid save_document_file(const Document& document,
                        const std::filesystem::path& path,
                        const std::filesystem::path& backup_directory = {});

} // namespace voxel::authoring
