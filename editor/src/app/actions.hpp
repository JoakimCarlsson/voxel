#pragma once

#include <cstdint>
#include <span>
#include <string>
#include <vector>

namespace voxel::editor {

enum class EditorAction : std::uint8_t {
    None,
    NewScene,
    NewPrefab,
    NewUi,
    OpenDocument,
    SaveDocument,
    SaveDocumentAs,
    CloseDocument,
    OpenProject,
    NewProject,
    BuildProject,
    NewBehavior,
    Undo,
    Redo,
    DeleteSelection,
    DuplicateSelection,
    CopySelection,
    CutSelection,
    PasteNodes,
    RenameSelection,
    FocusSelection,
    FocusOrigin,
    ToolSelect,
    ToolMove,
    ToolRotate,
    ToggleLocalSpace,
    AddEntity,
    AddChildEntity,
    CreateEmptyParent,
    PasteAsChild,
    SelectChildren,
    SetAsFirstSibling,
    SetAsLastSibling,
    ToggleActive,
    SaveSelectionAsPrefab,
    RefreshSchema,
    BuildAndPlay,
    PlayGame,
    StopGame,
    ResetLayout,
    ClearConsole,
    Quit,
};

struct ActionBinding {
    EditorAction action{EditorAction::None};
    const char* label{};
    const char* shortcut{};
};

[[nodiscard]] std::span<const ActionBinding> action_bindings() noexcept;
[[nodiscard]] const ActionBinding* find_binding(EditorAction action) noexcept;
[[nodiscard]] const char* action_label(EditorAction action) noexcept;
[[nodiscard]] const char* action_shortcut(EditorAction action) noexcept;

struct ActionRequest {
    EditorAction action{EditorAction::None};
    std::string payload;
};

class ActionQueue final {
  public:
    void request(EditorAction action, std::string payload = {});
    void withdraw(EditorAction action);
    [[nodiscard]] std::vector<ActionRequest> take();
    [[nodiscard]] bool empty() const noexcept;

  private:
    std::vector<ActionRequest> pending_;
};

} // namespace voxel::editor
