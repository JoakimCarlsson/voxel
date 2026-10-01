#include "app/authoring.hpp"
#include "app/console_log.hpp"
#include "app/editor_context.hpp"
#include "app/icons.hpp"
#include "app/theme.hpp"
#include "panels/panels.hpp"
#include "panels/search.hpp"
#include "subsystems/animation/animation_timeline.hpp"
#include "subsystems/audio/audio_preview.hpp"
#include "subsystems/audio/audio_resource_editor.hpp"
#include "subsystems/particles/particle_effect_editor.hpp"

#include <algorithm>
#include <array>
#include <cstddef>
#include <cstdint>
#include <cstring>
#include <imgui.h>
#include <memory>
#include <optional>
#include <string>
#include <string_view>
#include <utility>
#include <vector>
#include <voxel/asset_library.hpp>
#include <voxel/asset_meta.hpp>
#include <voxel/audio_resource.hpp>
#include <voxel/desktop.hpp>
#include <voxel/project.hpp>
#include <voxel/project_tree.hpp>

namespace voxel::editor {
namespace {

constexpr std::size_t filter_capacity = 128;
constexpr std::size_t name_capacity = 128;
constexpr const char* asset_payload = "voxel.editor.asset";
constexpr float tree_width = 170.0F;

/** The dialog the panel is showing: a creation prompt, a rename or a delete
 * confirmation. */
enum class Modal : std::uint8_t {
    None,
    NewFolder,
    NewScene,
    NewPrefab,
    NewUi,
    NewAudioResource,
    NewAnimation,
    NewParticles,
    NewBehavior,
    Rename,
    Delete,
};

/** The panel's persistent state: current folder, selection, filter, dialog and
 * name field. */
struct PanelState {
    std::string folder;
    std::string selected;
    std::string target;
    std::array<char, filter_capacity> filter{};
    std::array<char, name_capacity> name{};
    std::string error;
    Modal modal{Modal::None};
    bool open_modal{false};
    bool focus_name{false};
};

/** @brief Returns the panel's persistent state. */
[[nodiscard]] PanelState& state() {
    static PanelState value;
    return value;
}

/**
 * @brief Returns the folder part of a project-relative path.
 * @param relative Project-relative path with forward slashes.
 * @return The path before the last slash, empty at the project root.
 */
[[nodiscard]] std::string parent_of(std::string_view relative) {
    const std::size_t slash = relative.rfind('/');
    return slash == std::string_view::npos
               ? std::string{}
               : std::string{relative.substr(0, slash)};
}

/**
 * @brief Returns the final component of a project-relative path.
 * @param relative Project-relative path with forward slashes.
 */
[[nodiscard]] std::string name_of(std::string_view relative) {
    const std::size_t slash = relative.rfind('/');
    return std::string{slash == std::string_view::npos
                           ? relative
                           : relative.substr(slash + 1)};
}

/**
 * @brief Joins a folder and a name into a project-relative path.
 * @param folder Folder path, empty for the project root.
 * @param name Final component.
 */
[[nodiscard]] std::string joined(std::string_view folder,
                                 std::string_view name) {
    return folder.empty() ? std::string{name}
                          : std::string{folder} + "/" + std::string{name};
}

/**
 * @brief Resolves a project-relative path against the project root.
 * @param context Editor state providing the project tree.
 * @param relative Project-relative path.
 */
[[nodiscard]] std::filesystem::path absolute_of(EditorContext& context,
                                                std::string_view relative) {
    return context.project_tree.root() / std::filesystem::path{relative};
}

/**
 * @brief Fills the dialog's name field, truncating to its capacity, and asks
 * for keyboard focus.
 * @param value Text shown initially.
 */
void set_name(std::string_view value) {
    PanelState& panel = state();
    panel.name.fill('\0');
    const std::size_t count = std::min(value.size(), panel.name.size() - 1);
    if (count != 0) {
        std::memcpy(panel.name.data(), value.data(), count);
    }
    panel.focus_name = true;
}

/** The target path and the initial name text of a dialog being opened. */
struct ModalRequest {
    std::string_view target;
    std::string_view initial;
};

/**
 * @brief Opens a dialog on the next frame, clearing any previous error.
 * @param modal Dialog to show.
 * @param request Target path and initial name.
 */
void begin_modal(Modal modal, const ModalRequest& request) {
    PanelState& panel = state();
    panel.modal = modal;
    panel.target = request.target;
    panel.open_modal = true;
    panel.error.clear();
    set_name(request.initial);
}

/**
 * @brief Picks the icon of a project entry kind.
 * @param kind Kind of entry.
 */
[[nodiscard]] const char* glyph_for(EntryKind kind) {
    switch (kind) {
    case EntryKind::Folder:
        return VOXEL_ICON_FOLDER;
    case EntryKind::Vox:
        return VOXEL_ICON_VOXEL;
    case EntryKind::Scene:
        return VOXEL_ICON_SCENE;
    case EntryKind::Prefab:
        return VOXEL_ICON_PREFAB;
    case EntryKind::Ui:
        return VOXEL_ICON_TEXT;
    case EntryKind::Audio:
        return VOXEL_ICON_AUDIO;
    case EntryKind::AudioResource:
        return VOXEL_ICON_AUDIO_LIST;
    case EntryKind::Animation:
        return VOXEL_ICON_ANIMATION;
    case EntryKind::Particles:
        return VOXEL_ICON_PARTICLES;
    case EntryKind::Source:
        return VOXEL_ICON_SCRIPT;
    case EntryKind::Text:
        return VOXEL_ICON_TEXT;
    case EntryKind::Other:
        break;
    }
    return VOXEL_ICON_FILE;
}

/**
 * @brief Picks the colour of a project entry kind.
 * @param kind Kind of entry.
 */
[[nodiscard]] ImU32 color_for(EntryKind kind) {
    switch (kind) {
    case EntryKind::Scene:
    case EntryKind::Prefab:
    case EntryKind::Ui:
        return palette().accent;
    case EntryKind::Source:
        return palette().warning;
    case EntryKind::Vox:
        return palette().text;
    case EntryKind::Audio:
    case EntryKind::AudioResource:
        return palette().axis_z;
    case EntryKind::Animation:
        return palette().axis_y;
    case EntryKind::Particles:
        return palette().axis_x;
    case EntryKind::Folder:
    case EntryKind::Text:
    case EntryKind::Other:
        break;
    }
    return palette().text_secondary;
}

/**
 * @brief Adds an asset to the open document under the primary selection,
 * logging the result.
 * @param context Editor state.
 * @param entry Asset to instantiate.
 */
void place(EditorContext& context, const ProjectEntry& entry) {
    Document* document = context.document();
    if (document == nullptr) {
        return;
    }
    std::string error;
    const Guid added = instantiate_asset(
        *document, context.components, context.assets, entry.relative,
        document->selection().primary(), error);
    if (!added.valid()) {
        context.console.error(error);
        return;
    }
    context.console.info("Added " + entry.relative);
}

/**
 * @brief Opens an entry according to its kind: documents and editors in their
 * panels, models are placed, audio is previewed, others go to the system
 * handler.
 * @param context Editor state.
 * @param entry Entry opened.
 */
void open_entry(EditorContext& context, const ProjectEntry& entry) {
    if (is_document_entry(entry.kind)) {
        context.actions.request(EditorAction::OpenDocument, entry.relative);
        return;
    }
    if (entry.kind == EntryKind::Vox) {
        place(context, entry);
        return;
    }
    if (entry.kind == EntryKind::Animation) {
        open_animation_clip(entry.relative);
        return;
    }
    if (entry.kind == EntryKind::Particles) {
        open_particle_effect(entry.relative);
        return;
    }
    if (is_audio_entry(entry.kind)) {
        audio_preview().play(context, entry.relative);
        if (entry.kind == EntryKind::AudioResource) {
            open_audio_resource(entry.relative);
        }
        return;
    }
    if (!open_path(entry.absolute)) {
        context.console.error("Could not open " + entry.relative);
    }
}

/**
 * @brief Moves an asset into a folder, journaling the move, then rescans the
 * project.
 * @param context Editor state.
 * @param relative Project-relative path moved.
 * @param folder Destination folder; nothing happens when it is the current one.
 */
void move_entry(EditorContext& context, std::string_view relative,
                std::string_view folder) {
    if (parent_of(relative) == folder) {
        return;
    }
    const std::string target = joined(folder, name_of(relative));
    AssetMove move;
    move.from = absolute_of(context, relative);
    move.to = absolute_of(context, target);
    move.journal_directory = project_state_directory(context.project_root);
    std::string error;
    if (!move_asset(move, error)) {
        context.console.error(error);
        return;
    }
    context.project_tree.rescan();
    context.assets.rescan();
    context.console.info("Moved " + std::string{relative} + " to " + target);
}

/**
 * @brief Copies an asset beside the original under the first free numbered
 * name, then rescans the project.
 * @param context Editor state.
 * @param entry Entry duplicated.
 */
void duplicate_entry(EditorContext& context, const ProjectEntry& entry) {
    const std::filesystem::path source = entry.absolute;
    const std::string stem = source.stem().string();
    const std::string extension = source.extension().string();
    std::error_code failure;
    std::filesystem::path target;
    for (int attempt = 1; attempt < 1000; ++attempt) {
        std::string candidate = stem;
        candidate += " ";
        candidate += std::to_string(attempt);
        candidate += extension;
        target = source.parent_path() / candidate;
        if (!std::filesystem::exists(target, failure)) {
            break;
        }
    }
    std::string error;
    if (!duplicate_asset(source, target, error).valid()) {
        context.console.error(
            error.empty() ? "Could not duplicate " + entry.relative : error);
        return;
    }
    context.project_tree.rescan();
    context.assets.rescan();
    context.console.success("Duplicated " + entry.relative);
}

/**
 * @brief Creates a folder in the current folder.
 * @param context Editor state.
 * @param wanted Folder name.
 * @return True on success; otherwise the dialog error is set.
 */
[[nodiscard]] bool commit_create_folder(EditorContext& context,
                                        std::string_view wanted) {
    if (wanted.empty()) {
        state().error = "The folder needs a name";
        return false;
    }
    const std::string relative = joined(state().folder, wanted);
    const ProjectResult made =
        create_project_folder(absolute_of(context, relative));
    if (!made.ok) {
        state().error = made.message;
        return false;
    }
    context.project_tree.rescan();
    context.console.info("Created " + relative);
    return true;
}

/**
 * @brief Creates a document asset in the current folder and opens it.
 * @param context Editor state.
 * @param wanted Name, given the kind's extension when missing.
 * @param kind Kind of document created.
 * @return True on success; otherwise the dialog error is set.
 */
[[nodiscard]] bool commit_create_document(EditorContext& context,
                                          std::string_view wanted,
                                          DocumentAssetKind kind) {
    if (wanted.empty()) {
        state().error = "The document needs a name";
        return false;
    }
    std::string extension = ".prefab";
    if (kind == DocumentAssetKind::Scene) {
        extension = ".scene";
    } else if (kind == DocumentAssetKind::Ui) {
        extension = ".ui";
    } else if (kind == DocumentAssetKind::AudioResource) {
        extension = std::string{audio_resource_extension};
    } else if (kind == DocumentAssetKind::Animation) {
        extension = std::string{animation_clip_extension};
    } else if (kind == DocumentAssetKind::Particles) {
        extension = std::string{particle_effect_extension};
    }
    std::string name{wanted};
    if (!name.ends_with(extension)) {
        name += extension;
    }
    const std::string relative = joined(state().folder, name);
    const ProjectResult made =
        create_document_asset(absolute_of(context, relative), kind);
    if (!made.ok) {
        state().error = made.message;
        return false;
    }
    context.project_tree.rescan();
    context.assets.rescan();
    context.console.success("Created " + relative);
    if (kind == DocumentAssetKind::AudioResource) {
        open_audio_resource(relative);
    } else if (kind == DocumentAssetKind::Animation) {
        open_animation_clip(relative);
    } else if (kind == DocumentAssetKind::Particles) {
        open_particle_effect(relative);
    } else {
        context.actions.request(EditorAction::OpenDocument, relative);
    }
    return true;
}

/**
 * @brief Requests creation of a C++ behaviour.
 * @param context Editor state receiving the action.
 * @param wanted Behaviour name.
 * @return True when requested; false with the dialog error set when the name is
 * empty.
 */
[[nodiscard]] bool commit_create_behavior(EditorContext& context,
                                          std::string_view wanted) {
    if (wanted.empty()) {
        state().error = "The behaviour needs a name";
        return false;
    }
    context.actions.request(EditorAction::NewBehavior, std::string{wanted});
    return true;
}

/**
 * @brief Renames the dialog's target, journaling the move, then rescans the
 * project.
 * @param context Editor state.
 * @param wanted New name; an empty or unchanged name does nothing.
 * @return True on success; otherwise the dialog error is set.
 */
[[nodiscard]] bool commit_rename(EditorContext& context,
                                 std::string_view wanted) {
    const PanelState& panel = state();
    if (wanted.empty() || wanted == name_of(panel.target)) {
        return true;
    }
    AssetMove move;
    move.from = absolute_of(context, panel.target);
    move.to = absolute_of(context, joined(parent_of(panel.target), wanted));
    move.journal_directory = project_state_directory(context.project_root);
    std::string error;
    if (!move_asset(move, error)) {
        state().error = error;
        return false;
    }
    context.project_tree.rescan();
    context.assets.rescan();
    context.console.info("Renamed " + panel.target + " to " +
                         std::string{wanted});
    return true;
}

/**
 * @brief Deletes the dialog's target and rescans the project.
 * @param context Editor state.
 * @return True on success; otherwise the dialog error is set.
 */
[[nodiscard]] bool commit_delete(EditorContext& context) {
    const PanelState& panel = state();
    const ProjectResult gone =
        remove_project_entry(absolute_of(context, panel.target));
    if (!gone.ok) {
        state().error = gone.message;
        return false;
    }
    if (state().folder == panel.target) {
        state().folder = parent_of(panel.target);
    }
    context.project_tree.rescan();
    context.assets.rescan();
    context.console.info("Deleted " + panel.target);
    return true;
}

/**
 * @brief Accepts an asset dragged onto the last item and moves it into a
 * folder.
 * @param context Editor state.
 * @param folder Destination folder.
 */
void accept_folder_drop(EditorContext& context, std::string_view folder) {
    if (!ImGui::BeginDragDropTarget()) {
        return;
    }
    const ImGuiPayload* payload = ImGui::AcceptDragDropPayload(asset_payload);
    if (payload != nullptr && payload->Data != nullptr) {
        const std::string dropped{static_cast<const char*>(payload->Data)};
        move_entry(context, dropped, folder);
    }
    ImGui::EndDragDropTarget();
}

/**
 * @brief Draws the menu items that open the creation dialogs; the behaviour
 * item needs an open project.
 * @param context Editor state.
 */
void draw_create_menu(EditorContext& context) {
    if (ImGui::MenuItem("Folder")) {
        begin_modal(Modal::NewFolder, ModalRequest{{}, "New Folder"});
    }
    ImGui::Separator();
    if (ImGui::MenuItem("Scene")) {
        begin_modal(Modal::NewScene, ModalRequest{{}, "New Scene"});
    }
    if (ImGui::MenuItem("Prefab")) {
        begin_modal(Modal::NewPrefab, ModalRequest{{}, "New Prefab"});
    }
    if (ImGui::MenuItem("Interface")) {
        begin_modal(Modal::NewUi, ModalRequest{{}, "New Interface"});
    }
    if (ImGui::MenuItem("Animation")) {
        begin_modal(Modal::NewAnimation, ModalRequest{{}, "New Animation"});
    }
    if (ImGui::MenuItem("Particle Effect")) {
        begin_modal(Modal::NewParticles, ModalRequest{{}, "New Particles"});
    }
    if (ImGui::MenuItem("Audio Resource")) {
        begin_modal(Modal::NewAudioResource,
                    ModalRequest{{}, "New Audio Resource"});
    }
    ImGui::Separator();
    const bool buildable = !context.project_root.empty();
    if (ImGui::MenuItem("Behaviour (C++)", nullptr, false, buildable)) {
        begin_modal(Modal::NewBehavior, ModalRequest{{}, "New Behaviour"});
    }
}

/**
 * @brief Draws the context menu of a folder: create, rename, delete and show in
 * the file manager.
 * @param context Editor state.
 * @param relative Project-relative folder path.
 */
void draw_folder_menu(EditorContext& context, const std::string& relative) {
    if (!ImGui::BeginPopupContextItem("folder_menu")) {
        return;
    }
    if (ImGui::BeginMenu("Create")) {
        state().folder = relative;
        draw_create_menu(context);
        ImGui::EndMenu();
    }
    ImGui::Separator();
    if (ImGui::MenuItem("Rename")) {
        begin_modal(Modal::Rename, ModalRequest{relative, name_of(relative)});
    }
    if (ImGui::MenuItem("Delete")) {
        begin_modal(Modal::Delete, ModalRequest{relative, {}});
    }
    ImGui::Separator();
    if (ImGui::MenuItem("Show in Explorer")) {
        static_cast<void>(reveal_path(absolute_of(context, relative)));
    }
    ImGui::EndPopup();
}

/**
 * @brief Draws the context menu of a file: open, add to document, rename,
 * duplicate, delete and show in the file manager.
 * @param context Editor state.
 * @param entry File the menu acts on.
 */
void draw_file_menu(EditorContext& context, const ProjectEntry& entry) {
    if (!ImGui::BeginPopupContextItem("file_menu")) {
        return;
    }
    if (is_document_entry(entry.kind) && ImGui::MenuItem("Open")) {
        context.actions.request(EditorAction::OpenDocument, entry.relative);
    }
    if (is_editable_entry(entry.kind) && ImGui::MenuItem("Open in Editor")) {
        static_cast<void>(open_path(entry.absolute));
    }
    if (is_placeable_entry(entry.kind) && ImGui::MenuItem("Add to document")) {
        place(context, entry);
    }
    ImGui::Separator();
    if (ImGui::MenuItem("Rename")) {
        begin_modal(Modal::Rename,
                    ModalRequest{entry.relative, name_of(entry.relative)});
    }
    if (ImGui::MenuItem("Duplicate")) {
        duplicate_entry(context, entry);
    }
    if (ImGui::MenuItem("Delete")) {
        begin_modal(Modal::Delete, ModalRequest{entry.relative, {}});
    }
    ImGui::Separator();
    if (ImGui::MenuItem("Show in Explorer")) {
        static_cast<void>(reveal_path(entry.absolute));
    }
    ImGui::EndPopup();
}

/**
 * @brief Draws the folder tree below a folder recursively; clicking selects the
 * folder and dropping moves assets into it.
 * @param context Editor state.
 * @param parent Folder whose children are drawn, empty for the root.
 */
void draw_tree(EditorContext& context, const std::string& parent) {
    for (const ProjectEntry& folder : context.project_tree.folders()) {
        if (parent_of(folder.relative) != parent) {
            continue;
        }
        const bool leaf = std::ranges::none_of(
            context.project_tree.folders(), [&folder](const ProjectEntry& e) {
                return parent_of(e.relative) == folder.relative;
            });
        auto flags = static_cast<ImGuiTreeNodeFlags>(
            static_cast<int>(ImGuiTreeNodeFlags_OpenOnArrow) |
            static_cast<int>(ImGuiTreeNodeFlags_SpanAvailWidth));
        if (leaf) {
            flags = static_cast<ImGuiTreeNodeFlags>(
                static_cast<int>(flags) |
                static_cast<int>(ImGuiTreeNodeFlags_Leaf));
        }
        if (state().folder == folder.relative) {
            flags = static_cast<ImGuiTreeNodeFlags>(
                static_cast<int>(flags) |
                static_cast<int>(ImGuiTreeNodeFlags_Selected));
        }
        const bool open =
            ImGui::TreeNodeEx(folder.relative.c_str(), flags, "%s",
                              name_of(folder.relative).c_str());
        if (ImGui::IsItemClicked() && !ImGui::IsItemToggledOpen()) {
            state().folder = folder.relative;
        }
        accept_folder_drop(context, folder.relative);
        draw_folder_menu(context, folder.relative);
        if (open) {
            draw_tree(context, folder.relative);
            ImGui::TreePop();
        }
    }
}

/**
 * @brief Draws a file row that selects on click, opens on double-click, drags
 * as an asset and has a context menu.
 * @param context Editor state.
 * @param entry File drawn.
 * @param label Text shown beside the icon.
 */
void draw_file_row(EditorContext& context, const ProjectEntry& entry,
                   const std::string& label) {
    ImGui::PushID(entry.relative.c_str());
    ImGui::PushStyleColor(ImGuiCol_Text, to_vec4(color_for(entry.kind)));
    const std::string badged = std::string{icon(glyph_for(entry.kind))} +
                               (icons_available() ? "  " : "") + label;
    if (ImGui::Selectable(badged.c_str(), state().selected == entry.relative)) {
        state().selected = entry.relative;
    }
    ImGui::PopStyleColor();

    if (ImGui::BeginDragDropSource()) {
        ImGui::SetDragDropPayload(asset_payload, entry.relative.c_str(),
                                  entry.relative.size() + 1);
        ImGui::TextUnformatted(entry.relative.c_str());
        ImGui::EndDragDropSource();
    }
    if (ImGui::IsItemHovered() &&
        ImGui::IsMouseDoubleClicked(ImGuiMouseButton_Left)) {
        open_entry(context, entry);
    }
    draw_file_menu(context, entry);
    ImGui::PopID();
}

/**
 * @brief Draws the current folder's subfolders and files, or every file
 * matching a search ordered by score.
 * @param context Editor state.
 * @param query Search text; empty shows the current folder.
 */
void draw_contents(EditorContext& context, std::string_view query) {
    if (!query.empty()) {
        struct Scored {
            const ProjectEntry* entry{};
            float score{};
        };
        std::vector<Scored> matches;
        for (const ProjectEntry& entry : context.project_tree.files()) {
            const std::optional<float> score =
                subsequence_score(query, entry.relative);
            if (score.has_value()) {
                matches.push_back(Scored{&entry, *score});
            }
        }
        std::ranges::stable_sort(matches, [](const Scored& a, const Scored& b) {
            return a.score > b.score;
        });
        for (const Scored& match : matches) {
            draw_file_row(context, *match.entry, match.entry->relative);
        }
        return;
    }

    for (const ProjectEntry& folder : context.project_tree.folders()) {
        if (parent_of(folder.relative) != state().folder) {
            continue;
        }
        ImGui::PushID(folder.relative.c_str());
        ImGui::PushStyleColor(ImGuiCol_Text, to_vec4(palette().text_secondary));
        const std::string label = name_of(folder.relative) + "/";
        if (ImGui::Selectable(label.c_str(),
                              state().selected == folder.relative)) {
            state().selected = folder.relative;
        }
        ImGui::PopStyleColor();
        if (ImGui::IsItemHovered() &&
            ImGui::IsMouseDoubleClicked(ImGuiMouseButton_Left)) {
            state().folder = folder.relative;
        }
        accept_folder_drop(context, folder.relative);
        draw_folder_menu(context, folder.relative);
        ImGui::PopID();
    }

    for (const ProjectEntry& entry : context.project_tree.files()) {
        if (parent_of(entry.relative) != state().folder) {
            continue;
        }
        draw_file_row(context, entry, name_of(entry.relative));
    }
}

/**
 * @brief Returns the title of a dialog.
 * @param modal Dialog named.
 */
[[nodiscard]] const char* modal_title(Modal modal) {
    switch (modal) {
    case Modal::NewFolder:
        return "New Folder";
    case Modal::NewScene:
        return "New Scene";
    case Modal::NewPrefab:
        return "New Prefab";
    case Modal::NewUi:
        return "New Interface";
    case Modal::NewAudioResource:
        return "New Audio Resource";
    case Modal::NewAnimation:
        return "New Animation";
    case Modal::NewParticles:
        return "New Particle Effect";
    case Modal::NewBehavior:
        return "New Behaviour";
    case Modal::Rename:
        return "Rename";
    case Modal::Delete:
        return "Delete";
    case Modal::None:
        break;
    }
    return "";
}

/**
 * @brief Runs the action of the open dialog with the entered name.
 * @param context Editor state.
 * @return True when the dialog may close.
 */
[[nodiscard]] bool commit_modal(EditorContext& context) {
    const std::string wanted{state().name.data()};
    switch (state().modal) {
    case Modal::NewFolder:
        return commit_create_folder(context, wanted);
    case Modal::NewScene:
        return commit_create_document(context, wanted,
                                      DocumentAssetKind::Scene);
    case Modal::NewPrefab:
        return commit_create_document(context, wanted,
                                      DocumentAssetKind::Prefab);
    case Modal::NewUi:
        return commit_create_document(context, wanted, DocumentAssetKind::Ui);
    case Modal::NewAudioResource:
        return commit_create_document(context, wanted,
                                      DocumentAssetKind::AudioResource);
    case Modal::NewAnimation:
        return commit_create_document(context, wanted,
                                      DocumentAssetKind::Animation);
    case Modal::NewParticles:
        return commit_create_document(context, wanted,
                                      DocumentAssetKind::Particles);
    case Modal::NewBehavior:
        return commit_create_behavior(context, wanted);
    case Modal::Rename:
        return commit_rename(context, wanted);
    case Modal::Delete:
        return commit_delete(context);
    case Modal::None:
        break;
    }
    return true;
}

/**
 * @brief Draws the open dialog with its name field, error, OK and Cancel,
 * closing it on success or cancel.
 * @param context Editor state.
 */
void draw_modal(EditorContext& context) {
    PanelState& panel = state();
    if (panel.modal == Modal::None) {
        return;
    }
    const char* title = modal_title(panel.modal);
    if (panel.open_modal) {
        ImGui::OpenPopup(title);
        panel.open_modal = false;
    }
    ImGui::SetNextWindowPos(ImGui::GetMainViewport()->GetCenter(),
                            ImGuiCond_Appearing, ImVec2{0.5F, 0.5F});
    if (!ImGui::BeginPopupModal(title, nullptr,
                                ImGuiWindowFlags_AlwaysAutoResize)) {
        return;
    }

    bool commit = false;
    if (panel.modal == Modal::Delete) {
        ImGui::Text("Delete %s?", panel.target.c_str());
        ImGui::TextDisabled("This cannot be undone.");
    } else {
        if (panel.modal == Modal::NewBehavior) {
            ImGui::TextDisabled("Writes a C++ behaviour into src and builds "
                                "the project.");
        }
        if (panel.focus_name) {
            ImGui::SetKeyboardFocusHere();
            panel.focus_name = false;
        }
        ImGui::SetNextItemWidth(300.0F);
        commit =
            ImGui::InputText("##name", panel.name.data(), panel.name.size(),
                             ImGuiInputTextFlags_EnterReturnsTrue);
        if (panel.modal == Modal::NewBehavior) {
            ImGui::TextDisabled(
                "%s",
                behavior_type_key(std::string{panel.name.data()}).c_str());
        }
    }
    if (!panel.error.empty()) {
        ImGui::PushStyleColor(ImGuiCol_Text, to_vec4(palette().error));
        ImGui::TextWrapped("%s", panel.error.c_str());
        ImGui::PopStyleColor();
    }

    ImGui::Separator();
    commit = ImGui::Button("OK", ImVec2{110.0F, 0.0F}) || commit;
    const bool cancel = [] {
        ImGui::SameLine();
        return ImGui::Button("Cancel", ImVec2{110.0F, 0.0F}) ||
               ImGui::IsKeyPressed(ImGuiKey_Escape);
    }();
    if (cancel || (commit && commit_modal(context))) {
        panel.modal = Modal::None;
        ImGui::CloseCurrentPopup();
    }
    ImGui::EndPopup();
}

} // namespace

void draw_project_panel(EditorContext& context) {
    if (context.project_tree.root().empty()) {
        ImGui::TextDisabled("No project open");
        return;
    }
    PanelState& panel = state();

    if (ImGui::Button("Create")) {
        ImGui::OpenPopup("create_menu");
    }
    if (ImGui::BeginPopup("create_menu")) {
        draw_create_menu(context);
        ImGui::EndPopup();
    }
    ImGui::SameLine();
    if (ImGui::Button("R")) {
        context.project_tree.rescan();
        context.assets.rescan();
    }
    if (ImGui::IsItemHovered()) {
        ImGui::SetTooltip(context.project_tree.watching()
                              ? "Rescan the project (watching for changes)"
                              : "Rescan the project (not watching)");
    }
    ImGui::SameLine();
    ImGui::SetNextItemWidth(-1.0F);
    ImGui::InputTextWithHint("##filter", "Search", panel.filter.data(),
                             panel.filter.size());
    const std::string_view query{panel.filter.data()};

    const float scale = ImGui::GetFontSize() / 15.0F;
    if (ImGui::BeginChild("tree", ImVec2{tree_width * scale, 0.0F},
                          ImGuiChildFlags_Borders | ImGuiChildFlags_ResizeX)) {
        if (ImGui::Selectable(context.project.name.c_str(),
                              panel.folder.empty())) {
            panel.folder.clear();
        }
        accept_folder_drop(context, {});
        draw_tree(context, {});
    }
    ImGui::EndChild();

    ImGui::SameLine();
    if (ImGui::BeginChild("contents", ImVec2{0.0F, 0.0F},
                          ImGuiChildFlags_Borders)) {
        ImGui::TextDisabled("%s",
                            panel.folder.empty() ? "/" : panel.folder.c_str());
        ImGui::Separator();
        draw_contents(context, query);
        if (ImGui::BeginPopupContextWindow(
                "contents_menu", ImGuiPopupFlags_MouseButtonRight |
                                     ImGuiPopupFlags_NoOpenOverItems)) {
            if (ImGui::BeginMenu("Create")) {
                draw_create_menu(context);
                ImGui::EndMenu();
            }
            if (ImGui::MenuItem("Show in Explorer")) {
                static_cast<void>(
                    reveal_path(absolute_of(context, panel.folder)));
            }
            ImGui::EndPopup();
        }
    }
    ImGui::EndChild();

    draw_modal(context);
}

} // namespace voxel::editor
