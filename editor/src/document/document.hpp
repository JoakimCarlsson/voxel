#pragma once

#include "document/command.hpp"
#include "document/history.hpp"
#include "document/selection.hpp"

#include <filesystem>
#include <memory>
#include <string>
#include <voxel/prefab.hpp>

namespace voxel::editor {

class Document final {
  public:
    Document() = default;
    Document(std::filesystem::path path, Prefab prefab);

    [[nodiscard]] const Prefab& prefab() const noexcept;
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

    void preview_node(std::int32_t node, const PrefabNode& value);
    [[nodiscard]] DocumentChange take_change() noexcept;
    [[nodiscard]] std::int32_t take_focus_node() noexcept;
    void note_change(DocumentChange change) noexcept;

    void mark_saved();

  private:
    void after(const HistoryStep& step);

    Prefab prefab_;
    std::filesystem::path path_;
    History history_;
    Selection selection_;
    DocumentChange pending_{DocumentChange::None};
    std::int32_t focus_node_{-1};
};

} // namespace voxel::editor
