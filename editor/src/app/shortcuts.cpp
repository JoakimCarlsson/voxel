#include "app/shortcuts.hpp"

#include <array>
#include <imgui.h>
#include <utility>

namespace voxel::editor {
namespace {

struct Shortcut {
    EditorAction action{EditorAction::None};
    ImGuiKeyChord chord{};
    bool needs_viewport{false};
};

[[nodiscard]] std::array<Shortcut, 18> shortcuts() noexcept {
    return {{
        {EditorAction::NewDocument, ImGuiMod_Ctrl | ImGuiKey_N, false},
        {EditorAction::OpenDocument, ImGuiMod_Ctrl | ImGuiKey_O, false},
        {EditorAction::SaveDocument, ImGuiMod_Ctrl | ImGuiKey_S, false},
        {EditorAction::SaveDocumentAs,
         ImGuiMod_Ctrl | ImGuiMod_Shift | ImGuiKey_S, false},
        {EditorAction::CloseDocument, ImGuiMod_Ctrl | ImGuiKey_W, false},
        {EditorAction::OpenProject, ImGuiMod_Ctrl | ImGuiMod_Shift | ImGuiKey_O,
         false},
        {EditorAction::Undo, ImGuiMod_Ctrl | ImGuiKey_Z, false},
        {EditorAction::Redo, ImGuiMod_Ctrl | ImGuiKey_Y, false},
        {EditorAction::DuplicateSelection, ImGuiMod_Ctrl | ImGuiKey_D, false},
        {EditorAction::DeleteSelection, ImGuiKey_Delete, true},
        {EditorAction::FocusSelection, ImGuiKey_F, true},
        {EditorAction::FocusOrigin, ImGuiKey_O, true},
        {EditorAction::ToolSelect, ImGuiKey_Q, true},
        {EditorAction::ToolMove, ImGuiKey_W, true},
        {EditorAction::ToolRotate, ImGuiKey_E, true},
        {EditorAction::ToolRotate, ImGuiKey_R, true},
        {EditorAction::ToggleLocalSpace, ImGuiKey_T, true},
        {EditorAction::PlayGame, ImGuiKey_F5, false},
    }};
}

} // namespace

void poll_shortcuts(ActionQueue& actions) {
    const ImGuiIO& io = ImGui::GetIO();
    if (io.WantTextInput) {
        return;
    }
    const bool navigating = ImGui::IsMouseDown(ImGuiMouseButton_Right);
    for (const Shortcut& shortcut : shortcuts()) {
        if (shortcut.needs_viewport && navigating) {
            continue;
        }
        if (ImGui::IsKeyChordPressed(shortcut.chord)) {
            actions.request(shortcut.action);
        }
    }
    if (ImGui::IsKeyChordPressed(ImGuiMod_Shift | ImGuiKey_F5)) {
        actions.request(EditorAction::StopGame);
    }
}

} // namespace voxel::editor
