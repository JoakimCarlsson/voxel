#include "app/actions.hpp"

#include <algorithm>
#include <array>
#include <utility>

namespace voxel::editor {
namespace {

constexpr std::array<ActionBinding, 33> bindings{{
    {EditorAction::NewDocument, "New Scene", "Ctrl+N"},
    {EditorAction::OpenDocument, "Open Scene...", "Ctrl+O"},
    {EditorAction::SaveDocument, "Save Scene", "Ctrl+S"},
    {EditorAction::SaveDocumentAs, "Save Scene As...", "Ctrl+Shift+S"},
    {EditorAction::CloseDocument, "Close Scene", "Ctrl+W"},
    {EditorAction::OpenProject, "Open Project...", "Ctrl+Shift+O"},
    {EditorAction::NewProject, "New Project...", nullptr},
    {EditorAction::BuildProject, "Build Project", "Ctrl+B"},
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
    {EditorAction::AddGroup, "Add Group", nullptr},
    {EditorAction::AddVox, "Add Vox", nullptr},
    {EditorAction::AddLight, "Add Light", nullptr},
    {EditorAction::AddCamera, "Add Camera", nullptr},
    {EditorAction::AddLocation, "Add Location", nullptr},
    {EditorAction::AddInstance, "Add Prefab Instance", nullptr},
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

std::vector<ActionRequest> ActionQueue::take() {
    std::vector<ActionRequest> taken;
    taken.swap(pending_);
    return taken;
}

bool ActionQueue::empty() const noexcept {
    return pending_.empty();
}

} // namespace voxel::editor
