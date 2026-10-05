#include "app/actions.hpp"

#include <algorithm>
#include <array>
#include <utility>

namespace voxel::editor {
namespace {

/** @brief Menu labels and shortcut text of every action with a binding. */
constexpr std::array<ActionBinding, 43> bindings{{
    {EditorAction::NewScene, "New Scene", "Ctrl+N"},
    {EditorAction::NewPrefab, "New Prefab", nullptr},
    {EditorAction::NewUi, "New Interface", nullptr},
    {EditorAction::OpenDocument, "Open...", "Ctrl+O"},
    {EditorAction::SaveDocument, "Save", "Ctrl+S"},
    {EditorAction::SaveDocumentAs, "Save As...", "Ctrl+Shift+S"},
    {EditorAction::CloseDocument, "Close", "Ctrl+W"},
    {EditorAction::OpenProject, "Open Project...", "Ctrl+Shift+O"},
    {EditorAction::NewProject, "New Project...", nullptr},
    {EditorAction::BuildProject, "Build Project", "Ctrl+B"},
    {EditorAction::NewBehavior, "New Behaviour", nullptr},
    {EditorAction::Undo, "Undo", "Ctrl+Z"},
    {EditorAction::Redo, "Redo", "Ctrl+Y"},
    {EditorAction::DeleteSelection, "Delete", "Del"},
    {EditorAction::DuplicateSelection, "Duplicate", "Ctrl+D"},
    {EditorAction::CopySelection, "Copy", "Ctrl+C"},
    {EditorAction::CutSelection, "Cut", "Ctrl+X"},
    {EditorAction::PasteNodes, "Paste", "Ctrl+V"},
    {EditorAction::RenameSelection, "Rename", "F2"},
    {EditorAction::FocusSelection, "Focus Selection", "F"},
    {EditorAction::FocusOrigin, "Focus Origin", "O"},
    {EditorAction::ToolSelect, "Select Tool", "Q"},
    {EditorAction::ToolMove, "Move Tool", "W"},
    {EditorAction::ToolRotate, "Rotate Tool", "E or R"},
    {EditorAction::ToggleLocalSpace, "Local Space", "T"},
    {EditorAction::AddEntity, "Create Empty", "Ctrl+Shift+N"},
    {EditorAction::AddChildEntity, "Create Empty Child", "Alt+Shift+N"},
    {EditorAction::CreateEmptyParent, "Create Empty Parent", "Ctrl+Shift+G"},
    {EditorAction::PasteAsChild, "Paste As Child", "Ctrl+Shift+V"},
    {EditorAction::SelectChildren, "Select Children", nullptr},
    {EditorAction::SetAsFirstSibling, "Set as First Sibling", nullptr},
    {EditorAction::SetAsLastSibling, "Set as Last Sibling", nullptr},
    {EditorAction::ToggleActive, "Toggle Active", nullptr},
    {EditorAction::SaveSelectionAsPrefab, "Save as Prefab...", nullptr},
    {EditorAction::RefreshSchema, "Refresh Game Schema", nullptr},
    {EditorAction::BuildAndPlay, "Build and Play", "Ctrl+F5"},
    {EditorAction::PlayGame, "Play", "F5"},
    {EditorAction::StopGame, "Stop", "F5 or Esc"},
    {EditorAction::ResetLayout, "Reset Layout", nullptr},
    {EditorAction::ClearConsole, "Clear Console", nullptr},
    {EditorAction::Quit, "Quit", "Alt+F4"},
}};

} // namespace

std::span<const ActionBinding> action_bindings() noexcept {
    return bindings;
}

const ActionBinding* find_binding(EditorAction action) noexcept {
    const auto found =
        std::ranges::find(action_bindings(), action, &ActionBinding::action);
    if (found == action_bindings().end()) {
        return nullptr;
    }
    return &*found;
}

const char* action_label(EditorAction action) noexcept {
    const ActionBinding* binding = find_binding(action);
    return binding == nullptr ? "" : binding->label;
}

const char* action_shortcut(EditorAction action) noexcept {
    const ActionBinding* binding = find_binding(action);
    return binding == nullptr ? nullptr : binding->shortcut;
}

void ActionQueue::request(EditorAction action, std::string payload) {
    if (action != EditorAction::None) {
        pending_.push_back(ActionRequest{action, std::move(payload)});
    }
}

void ActionQueue::withdraw(EditorAction action) {
    std::erase_if(pending_, [action](const ActionRequest& request) {
        return request.action == action;
    });
}

std::vector<ActionRequest> ActionQueue::take() {
    std::vector<ActionRequest> taken;
    taken.swap(pending_);
    return taken;
}

bool ActionQueue::empty() const noexcept {
    return pending_.empty();
}

} // namespace voxel::editor
