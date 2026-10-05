#include "app/shortcuts.hpp"

#include <array>
#include <imgui.h>
#include <utility>

namespace voxel::editor {
namespace {

/** @brief A key chord bound to an action; viewport-only chords are inactive
 * while navigating. */
struct Shortcut {
    EditorAction action{EditorAction::None};
    ImGuiKeyChord chord{};
    bool needs_viewport{false};
};

/** @brief Returns the table of keyboard shortcuts. */
[[nodiscard]] std::array<Shortcut, 25> shortcuts() noexcept {
    return {{
        {EditorAction::NewScene, ImGuiMod_Ctrl | ImGuiKey_N, false},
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
        {EditorAction::CopySelection, ImGuiMod_Ctrl | ImGuiKey_C, false},
        {EditorAction::CutSelection, ImGuiMod_Ctrl | ImGuiKey_X, false},
        {EditorAction::PasteNodes, ImGuiMod_Ctrl | ImGuiKey_V, false},
        {EditorAction::PasteAsChild,
         ImGuiMod_Ctrl | ImGuiMod_Shift | ImGuiKey_V, false},
        {EditorAction::AddEntity, ImGuiMod_Ctrl | ImGuiMod_Shift | ImGuiKey_N,
         false},
        {EditorAction::AddChildEntity,
         ImGuiMod_Alt | ImGuiMod_Shift | ImGuiKey_N, false},
        {EditorAction::CreateEmptyParent,
         ImGuiMod_Ctrl | ImGuiMod_Shift | ImGuiKey_G, false},
        {EditorAction::RenameSelection, ImGuiKey_F2, true},
        {EditorAction::DeleteSelection, ImGuiKey_Delete, true},
        {EditorAction::FocusSelection, ImGuiKey_F, true},
        {EditorAction::FocusOrigin, ImGuiKey_O, true},
        {EditorAction::ToolSelect, ImGuiKey_Q, true},
        {EditorAction::ToolMove, ImGuiKey_W, true},
        {EditorAction::ToolRotate, ImGuiKey_E, true},
        {EditorAction::ToolRotate, ImGuiKey_R, true},
        {EditorAction::ToggleLocalSpace, ImGuiKey_T, true},
    }};
}

} // namespace

void poll_shortcuts(ActionQueue& actions, bool game_running) {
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
    if (ImGui::IsKeyChordPressed(ImGuiMod_Ctrl | ImGuiKey_F5)) {
        actions.request(EditorAction::BuildAndPlay);
        return;
    }
    if (ImGui::IsKeyChordPressed(ImGuiMod_Shift | ImGuiKey_F5)) {
        actions.request(EditorAction::StopGame);
        return;
    }
    if (ImGui::IsKeyChordPressed(ImGuiKey_F5)) {
        actions.request(game_running ? EditorAction::StopGame
                                     : EditorAction::PlayGame);
        return;
    }
    if (game_running && ImGui::IsKeyChordPressed(ImGuiKey_Escape)) {
        actions.request(EditorAction::StopGame);
    }
}

} // namespace voxel::editor
