#pragma once

#include <cstdint>
#include <span>
#include <string>
#include <vector>

namespace voxel::editor {

/** @brief Every user-invokable editor command, whether from a menu, a shortcut
 * or a panel. */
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

/** @brief An action with its menu label and shortcut text. */
struct ActionBinding {
    EditorAction action{EditorAction::None};
    const char* label{};
    const char* shortcut{};
};

/** @brief Returns every action binding in menu order. */
[[nodiscard]] std::span<const ActionBinding> action_bindings() noexcept;
/**
 * @brief Finds the binding of an action.
 * @param action Action to look up.
 * @return The binding, or nullptr when the action has none.
 */
[[nodiscard]] const ActionBinding* find_binding(EditorAction action) noexcept;
/**
 * @brief Returns the menu label of an action, or an empty string.
 * @param action Action to look up.
 */
[[nodiscard]] const char* action_label(EditorAction action) noexcept;
/**
 * @brief Returns the shortcut text of an action, or nullptr when it has none.
 * @param action Action to look up.
 */
[[nodiscard]] const char* action_shortcut(EditorAction action) noexcept;

/** @brief A queued action with an optional string argument. */
struct ActionRequest {
    EditorAction action{EditorAction::None};
    std::string payload;
};

/** @brief Actions requested during a frame, executed together once the frame's
 * interface is built. */
class ActionQueue final {
  public:
    /**
     * @brief Queues an action; None is ignored.
     * @param action Action to run.
     * @param payload Optional argument such as a path or component type.
     */
    void request(EditorAction action, std::string payload = {});
    /**
     * @brief Removes every queued request of an action.
     * @param action Action to remove.
     */
    void withdraw(EditorAction action);
    /** @brief Returns the queued requests in order and empties the queue. */
    [[nodiscard]] std::vector<ActionRequest> take();
    /** @brief Tells whether nothing is queued. */
    [[nodiscard]] bool empty() const noexcept;

  private:
    std::vector<ActionRequest> pending_;
};

} // namespace voxel::editor
