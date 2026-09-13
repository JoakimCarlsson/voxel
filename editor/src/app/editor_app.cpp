#include "app/editor_app.hpp"

#include "app/layout.hpp"
#include "app/shortcuts.hpp"
#include "app/theme.hpp"
#include "document/prefab_edit.hpp"
#include "panels/panels.hpp"
#include "viewport/gizmo_draw.hpp"

#include <algorithm>
#include <array>
#include <exception>
#include <imgui.h>
#include <span>
#include <system_error>
#include <utility>
#include <vector>
#include <voxel/desktop.hpp>
#include <voxel/prefab_file.hpp>
#include <voxel/project.hpp>

namespace voxel::editor {
namespace {

constexpr const char* prefab_extension = ".prefab";
constexpr const char* vox_extension = ".vox";
constexpr float status_bar_padding = 4.0F;

[[nodiscard]] std::string lowered(std::string value) {
    std::ranges::transform(value, value.begin(), [](char character) {
        return static_cast<char>(
            std::tolower(static_cast<unsigned char>(character)));
    });
    return value;
}

[[nodiscard]] PrefabNode make_node(PrefabNodeKind kind) {
    PrefabNode node;
    node.kind = kind;
    switch (kind) {
    case PrefabNodeKind::Group:
        node.name = "Group";
        break;
    case PrefabNodeKind::Vox:
        node.name = "Vox";
        break;
    case PrefabNodeKind::Light:
        node.name = "Light";
        node.light.kind = PrefabLightKind::Point;
        break;
    case PrefabNodeKind::Location:
        node.name = "Location";
        break;
    case PrefabNodeKind::Instance:
        node.name = "Instance";
        break;
    case PrefabNodeKind::Camera:
        node.name = "Camera";
        break;
    }
    return node;
}

void remove_selection(Document& document, std::string name) {
    const std::vector<std::int32_t> roots =
        selection_roots(document.prefab(), document.selection().nodes());
    if (roots.empty()) {
        return;
    }
    document.apply(std::make_unique<ReplacePrefabCommand>(
        removed_nodes(document.prefab(), roots), std::move(name)));
    document.selection().clear();
}

void select_nodes(Document& document, std::span<const std::int32_t> nodes) {
    document.selection().clear();
    for (const std::int32_t node : nodes) {
        document.selection().add(node);
    }
}

[[nodiscard]] std::vector<std::int32_t>
inserted_roots(const Prefab& fragment, std::span<const std::int32_t> added) {
    std::vector<std::int32_t> roots;
    for (std::size_t index = 0; index < added.size(); ++index) {
        if (fragment.nodes()[index].parent < 0) {
            roots.push_back(added[index]);
        }
    }
    return roots;
}
} // namespace

EditorApp::EditorApp(std::filesystem::path project_root)
    : project_root_{std::move(project_root)} {}

EditorApp::~EditorApp() = default;

bool EditorApp::simulates_physics() const {
    return false;
}

bool EditorApp::has_engine_hud() const {
    return false;
}

bool EditorApp::has_engine_debug_panel() const {
    return false;
}

void EditorApp::configure_input(InputMap&) {}

void EditorApp::configure_ui() {
    KeyValueFile file;
    if (file.load(user_settings_path())) {
        settings_.read(file);
    }

    scale_ = settings_.display_scale > 0.0F ? settings_.display_scale
                                            : display_scale();
    ImGuiIO& io = ImGui::GetIO();
    io.ConfigFlags |= ImGuiConfigFlags_DockingEnable;
    io.ConfigWindowsMoveFromTitleBarOnly = true;
    io.ConfigDragClickToInputText = true;

    std::error_code failure;
    std::filesystem::create_directories(user_settings_directory(), failure);
    layout_path_ = user_layout_path().string();
    io.IniFilename = layout_path_.c_str();

    static_cast<void>(load_interface_font(scale_, settings_.font_size));
    apply_theme(scale_, settings_.accent);
}

void EditorApp::start(Scene& scene) {
    register_builtin_subsystems(subsystems_);

    camera_ = scene.create_camera();
    Camera& camera = scene.camera(camera_);
    camera.set_perspective(viewport_.control().fov_degrees(),
                           ClipRange{0.05F, 500.0F});
    scene.set_current_camera(camera_);
    viewport_.set_camera(camera_);

    Environment& environment = scene.environment();
    environment.set_background_mode(BackgroundMode::Color);
    environment.set_background_color(Color{0.078F, 0.078F, 0.086F});
    environment.set_ambient_source(AmbientSource::Color);
    environment.set_ambient_color(Color{0.30F, 0.31F, 0.36F});
    environment.set_ambient_energy(0.8F);

    panels_.add("hierarchy", "Hierarchy", &settings_.show_hierarchy,
                draw_hierarchy_panel);
    panels_.add("inspector", "Inspector", &settings_.show_inspector,
                draw_inspector_panel);
    panels_.add("assets", "Assets", &settings_.show_assets, draw_assets_panel);
    panels_.add("console", "Console", &settings_.show_console,
                draw_console_panel);

    const std::filesystem::path root =
        project_root_.empty() ? settings_.last_project : project_root_;
    if (!root.empty()) {
        open_project(root);
    }
    if (assets_ == nullptr) {
        assets_ =
            std::make_unique<AssetLibrary>(std::filesystem::current_path());
        preview_ = std::make_unique<Preview>(*assets_);
        console_.info("No project open. Use File, Open Project to begin.");
    }
    if (documents_.empty()) {
        static_cast<void>(documents_.create());
    }
    refresh_window_title();
}

EditorContext EditorApp::make_context(Scene& scene) {
    return EditorContext{documents_,  *assets_,  asset_watch_, *preview_,
                         console_,    settings_, project_,     project_state_,
                         subsystems_, viewport_, launcher_,    builder_,
                         actions_,    edits_,    clipboard_,   project_root_,
                         &scene};
}

void EditorApp::open_project(const std::filesystem::path& root) {
    std::error_code failure;
    if (!std::filesystem::is_directory(root, failure)) {
        console_.error("Not a project directory: " + root.string());
        return;
    }
    project_root_ = std::filesystem::absolute(root, failure);

    if (!is_project(project_root_)) {
        console_.error("No project.voxel in " + project_root_.string());
        return;
    }
    project_ = load_project(project_root_);

    const std::filesystem::path asset_root = std::filesystem::weakly_canonical(
        project_root_ / project_.asset_root, failure);
    assets_ = std::make_unique<AssetLibrary>(asset_root);
    preview_ = std::make_unique<Preview>(*assets_);
    previewed_document_ = DocumentList::not_found;
    asset_watch_.set_root(asset_root);
    asset_watch_.scan();

    ensure_project_state_directory(project_root_);
    KeyValueFile state;
    project_state_ = ProjectState{};
    if (state.load(project_state_path(project_root_))) {
        project_state_.read(state);
    }

    while (!documents_.empty()) {
        documents_.close(0);
    }
    for (const std::string& relative : project_state_.open_documents) {
        open_document(asset_root / relative);
    }
    if (!project_state_.current_document.empty()) {
        const std::size_t index =
            documents_.find(asset_root / project_state_.current_document);
        if (index != DocumentList::not_found) {
            documents_.set_current(index);
        }
    }

    settings_.last_project = project_root_;
    std::erase(settings_.recent_projects, project_root_.generic_string());
    settings_.recent_projects.insert(settings_.recent_projects.begin(),
                                     project_root_.generic_string());
    if (settings_.recent_projects.size() > 8) {
        settings_.recent_projects.resize(8);
    }
    persist_settings();
    console_.success("Opened project " + project_.name);
}

void EditorApp::open_document(const std::filesystem::path& path) {
    std::error_code failure;
    if (!std::filesystem::exists(path, failure)) {
        console_.error("No such scene: " + path.string());
        return;
    }
    try {
        static_cast<void>(documents_.open(path, load_prefab(path)));
        console_.info("Opened " + path.filename().string());
    } catch (const std::exception& error) {
        console_.error(std::string{"Could not open the scene: "} +
                       error.what());
    }
}

bool EditorApp::save_document(Document& document,
                              const std::filesystem::path& path) {
    try {
        save_prefab(document.prefab(), path);
        document.set_path(path);
        document.mark_saved();
        console_.success("Saved " + path.filename().string());
        asset_watch_.scan();
        return true;
    } catch (const std::exception& error) {
        console_.error(std::string{"Could not save the scene: "} +
                       error.what());
        return false;
    }
}

void EditorApp::persist_settings() {
    KeyValueFile file;
    settings_.write(file);
    std::string text = file.to_text();
    if (text == saved_settings_) {
        return;
    }
    saved_settings_ = std::move(text);
    static_cast<void>(file.save(user_settings_path()));
}

void EditorApp::persist_project_state() {
    if (project_root_.empty()) {
        return;
    }
    project_state_.open_documents.clear();
    std::error_code failure;
    for (std::size_t index = 0; index < documents_.size(); ++index) {
        const std::filesystem::path& path = documents_.at(index).path();
        if (path.empty()) {
            continue;
        }
        const std::string relative =
            std::filesystem::relative(path, assets_->root(), failure)
                .generic_string();
        project_state_.open_documents.push_back(relative);
        if (index == documents_.current_index()) {
            project_state_.current_document = relative;
        }
    }
    KeyValueFile file;
    project_state_.write(file);
    std::string text = file.to_text();
    if (text == saved_project_state_) {
        return;
    }
    saved_project_state_ = std::move(text);
    ensure_project_state_directory(project_root_);
    static_cast<void>(file.save(project_state_path(project_root_)));
}

void EditorApp::refresh_window_title() {
    const Document* document = documents_.current();
    std::string title = "Voxel Editor";
    if (!project_.name.empty()) {
        title += " - " + project_.name;
    }
    if (document != nullptr) {
        title += " - " + document->tab_label();
    }
    if (title != window_title_) {
        window_title_ = title;
        set_window_title(window_title_);
    }
}

void EditorApp::poll_focus(EditorContext& context) {
    const bool focused = window_focused();
    if (focused && !was_focused_) {
        const std::vector<std::string> changed = asset_watch_.poll_changes();
        if (!changed.empty()) {
            assets_->clear();
            context.console.info("Reloaded " + std::to_string(changed.size()) +
                                 " changed asset(s)");
            previewed_document_ = DocumentList::not_found;
        }
    }
    was_focused_ = focused;
}

void EditorApp::sync_preview(Scene& scene) {
    Document* document = documents_.current();
    if (document == nullptr) {
        preview_->clear(scene);
        previewed_document_ = DocumentList::not_found;
        return;
    }
    if (previewed_document_ != documents_.current_index()) {
        previewed_document_ = documents_.current_index();
        preview_->rebuild(scene, *document);
        if (!preview_->error().empty()) {
            console_.error(preview_->error());
        }
        static_cast<void>(document->take_change());
        static_cast<void>(document->take_focus_node());
        return;
    }
    const DocumentChange change = document->take_change();
    const std::int32_t node = document->take_focus_node();
    if (change == DocumentChange::Structure) {
        preview_->rebuild(scene, *document);
        if (!preview_->error().empty()) {
            console_.error(preview_->error());
        }
    } else if (change == DocumentChange::Node) {
        if (node >= 0) {
            preview_->sync_node(scene, *document, node);
        } else {
            preview_->rebuild(scene, *document);
        }
    }
}

void EditorApp::add_node(EditorContext& context, PrefabNodeKind kind) {
    Document* document = context.document();
    if (document == nullptr) {
        return;
    }
    document->apply(std::make_unique<AddNodeCommand>(
        make_node(kind), document->selection().primary(), "Add Node"));
    const std::int32_t added =
        static_cast<std::int32_t>(document->prefab().nodes().size()) - 1;
    document->selection().set(added);
}

void EditorApp::perform(EditorContext& context, const ActionRequest& request) {
    Document* document = context.document();
    switch (request.action) {
    case EditorAction::None:
        break;
    case EditorAction::NewDocument:
        static_cast<void>(documents_.create());
        break;
    case EditorAction::OpenDocument:
        if (!request.payload.empty()) {
            open_document(assets_->root() / request.payload);
        } else {
            FileDialog dialog;
            dialog.title = "Open Scene";
            dialog.directory = assets_->root();
            dialog.filters.push_back(FileFilter{"Prefab", "prefab"});
            show_open_file_dialog(
                dialog, [this](std::span<const std::filesystem::path> paths) {
                    for (const std::filesystem::path& path : paths) {
                        open_document(path);
                    }
                });
        }
        break;
    case EditorAction::SaveDocument:
        if (document != nullptr) {
            if (document->path().empty()) {
                perform(context,
                        ActionRequest{EditorAction::SaveDocumentAs, {}});
            } else {
                static_cast<void>(save_document(*document, document->path()));
            }
        }
        break;
    case EditorAction::SaveDocumentAs:
        if (document != nullptr) {
            FileDialog dialog;
            dialog.title = "Save Scene As";
            dialog.directory = assets_->root();
            dialog.filters.push_back(FileFilter{"Prefab", "prefab"});
            show_save_file_dialog(
                dialog, [this](std::span<const std::filesystem::path> paths) {
                    Document* target = documents_.current();
                    if (target == nullptr || paths.empty()) {
                        return;
                    }
                    std::filesystem::path path = paths.front();
                    if (path.extension().empty()) {
                        path.replace_extension(prefab_extension);
                    }
                    static_cast<void>(save_document(*target, path));
                });
        }
        break;
    case EditorAction::CloseDocument:
        if (document != nullptr) {
            if (document->modified()) {
                console_.warning("Closing " + document->title() +
                                 " with unsaved changes");
            }
            documents_.close(documents_.current_index());
            previewed_document_ = DocumentList::not_found;
        }
        break;
    case EditorAction::NewProject: {
        FileDialog dialog;
        dialog.title = "New Project Folder";
        show_open_folder_dialog(
            dialog, [this](std::span<const std::filesystem::path> paths) {
                if (paths.empty()) {
                    return;
                }
                const ProjectResult result = create_project(paths.front());
                if (!result.ok) {
                    console_.error(result.message);
                    return;
                }
                console_.success("Created project " + result.message);
                open_project(paths.front());
            });
        break;
    }
    case EditorAction::BuildProject:
        static_cast<void>(build_project());
        break;
    case EditorAction::OpenProject: {
        FileDialog dialog;
        dialog.title = "Open Project";
        show_open_folder_dialog(
            dialog, [this](std::span<const std::filesystem::path> paths) {
                if (!paths.empty()) {
                    open_project(paths.front());
                }
            });
        break;
    }
    case EditorAction::Undo:
        if (document != nullptr) {
            document->undo();
        }
        break;
    case EditorAction::Redo:
        if (document != nullptr) {
            document->redo();
        }
        break;
    case EditorAction::DeleteSelection:
        if (document != nullptr) {
            remove_selection(*document, "Delete");
        }
        break;
    case EditorAction::DuplicateSelection:
        if (document != nullptr) {
            const std::vector<std::int32_t> roots = selection_roots(
                document->prefab(), document->selection().nodes());
            if (roots.empty()) {
                break;
            }
            Prefab next = document->prefab();
            std::vector<std::int32_t> copies;
            for (const std::int32_t root : roots) {
                const std::array<std::int32_t, 1> one{root};
                const Prefab fragment =
                    extracted_nodes(document->prefab(), one);
                const std::vector<std::int32_t> added =
                    inserted_prefab(next, fragment,
                                    document->prefab()
                                        .nodes()[static_cast<std::size_t>(root)]
                                        .parent);
                if (!added.empty()) {
                    copies.push_back(added.front());
                }
            }
            document->apply(std::make_unique<ReplacePrefabCommand>(
                std::move(next), "Duplicate"));
            select_nodes(*document, copies);
        }
        break;
    case EditorAction::CopySelection:
        if (document != nullptr && !document->selection().empty()) {
            clipboard_ = extracted_nodes(document->prefab(),
                                         document->selection().nodes());
        }
        break;
    case EditorAction::CutSelection:
        if (document != nullptr && !document->selection().empty()) {
            clipboard_ = extracted_nodes(document->prefab(),
                                         document->selection().nodes());
            remove_selection(*document, "Cut");
        }
        break;
    case EditorAction::PasteNodes:
        if (document != nullptr && !clipboard_.empty()) {
            const std::int32_t primary = document->selection().primary();
            const std::int32_t parent =
                is_valid_node(document->prefab(), primary)
                    ? document->prefab()
                          .nodes()[static_cast<std::size_t>(primary)]
                          .parent
                    : -1;
            Prefab next = document->prefab();
            const std::vector<std::int32_t> added =
                inserted_prefab(next, clipboard_, parent);
            document->apply(std::make_unique<ReplacePrefabCommand>(
                std::move(next), "Paste"));
            select_nodes(*document, inserted_roots(clipboard_, added));
        }
        break;
    case EditorAction::RenameSelection:
        if (document != nullptr && !document->selection().empty()) {
            request_hierarchy_rename(document->selection().primary());
        }
        break;
    case EditorAction::FocusSelection:
        viewport_.focus_selection(context);
        break;
    case EditorAction::FocusOrigin:
        viewport_.focus_origin();
        break;
    case EditorAction::ToolSelect:
        viewport_.set_mode(GizmoMode::Select);
        break;
    case EditorAction::ToolMove:
        viewport_.set_mode(GizmoMode::Move);
        break;
    case EditorAction::ToolRotate:
        viewport_.set_mode(GizmoMode::Rotate);
        break;
    case EditorAction::ToggleLocalSpace:
        viewport_.toggle_space();
        break;
    case EditorAction::AddGroup:
        add_node(context, PrefabNodeKind::Group);
        break;
    case EditorAction::AddVox:
        add_node(context, PrefabNodeKind::Vox);
        break;
    case EditorAction::AddLight:
        add_node(context, PrefabNodeKind::Light);
        break;
    case EditorAction::AddCamera:
        add_node(context, PrefabNodeKind::Camera);
        break;
    case EditorAction::AddLocation:
        add_node(context, PrefabNodeKind::Location);
        break;
    case EditorAction::AddInstance:
        add_node(context, PrefabNodeKind::Instance);
        break;
    case EditorAction::PlayGame: {
        if (document == nullptr || document->path().empty()) {
            console_.error("Save the scene before pressing Play");
            break;
        }
        std::error_code failure;
        const std::string relative =
            std::filesystem::relative(document->path(), assets_->root(),
                                      failure)
                .generic_string();

        if (project_.game_executable.empty()) {
            console_.error("This project has no game_executable in "
                           "project.voxel; set it to the program that runs "
                           "the project");
            break;
        }
        LaunchRequest launch;
        launch.working_directory = project_root_;
        launch.embed_handle = window_handle();
        launch.executable =
            std::filesystem::absolute(project_root_ / project_.game_executable);
        launch.arguments = split_arguments(project_.game_arguments);
        launch.arguments.emplace_back("--project");
        launch.arguments.push_back(assets_->root().generic_string());
        launch.arguments.emplace_back("--scene");
        launch.arguments.push_back(relative);

        std::error_code missing;
        if (!std::filesystem::exists(game_binary(), missing)) {
            if (build_project()) {
                pending_launch_ = std::move(launch);
            }
            break;
        }

        if (launcher_.launch(launch, console_) && launcher_.embedded()) {
            viewport_.set_centre(CentreView::Game);
        }
        break;
    }
    case EditorAction::StopGame:
        launcher_.stop(console_);
        viewport_.set_centre(CentreView::Scene);
        break;
    case EditorAction::ResetLayout:
        reset_layout_ = true;
        break;
    case EditorAction::ClearConsole:
        console_.clear();
        break;
    case EditorAction::Quit:
        persist_project_state();
        persist_settings();
        request_quit();
        break;
    }
}

void EditorApp::run_actions(EditorContext& context) {
    for (const ActionRequest& request : actions_.take()) {
        perform(context, request);
    }
}

void EditorApp::draw_menu_bar(EditorContext& context) {
    if (!ImGui::BeginMainMenuBar()) {
        return;
    }
    const auto item = [&context](EditorAction action, bool enabled = true) {
        if (ImGui::MenuItem(action_label(action), action_shortcut(action),
                            false, enabled)) {
            context.actions.request(action);
        }
    };
    Document* document = context.document();

    if (ImGui::BeginMenu("File")) {
        item(EditorAction::NewDocument);
        item(EditorAction::OpenDocument);
        ImGui::Separator();
        item(EditorAction::SaveDocument, document != nullptr);
        item(EditorAction::SaveDocumentAs, document != nullptr);
        item(EditorAction::CloseDocument, document != nullptr);
        ImGui::Separator();
        item(EditorAction::NewProject);
        item(EditorAction::OpenProject);
        item(EditorAction::BuildProject, !project_root_.empty());
        if (ImGui::BeginMenu("Recent Projects",
                             !settings_.recent_projects.empty())) {
            for (const std::string& recent : settings_.recent_projects) {
                if (ImGui::MenuItem(recent.c_str())) {
                    open_project(recent);
                }
            }
            ImGui::EndMenu();
        }
        ImGui::Separator();
        item(EditorAction::Quit);
        ImGui::EndMenu();
    }

    if (ImGui::BeginMenu("Edit")) {
        const bool can_undo =
            document != nullptr && document->history().can_undo();
        const bool can_redo =
            document != nullptr && document->history().can_redo();
        const bool has_selection =
            document != nullptr && !document->selection().empty();
        item(EditorAction::Undo, can_undo);
        item(EditorAction::Redo, can_redo);
        ImGui::Separator();
        item(EditorAction::CopySelection, has_selection);
        item(EditorAction::CutSelection, has_selection);
        item(EditorAction::PasteNodes,
             document != nullptr && !clipboard_.empty());
        ImGui::Separator();
        item(EditorAction::DuplicateSelection, has_selection);
        item(EditorAction::RenameSelection, has_selection);
        item(EditorAction::DeleteSelection, has_selection);
        ImGui::EndMenu();
    }

    if (ImGui::BeginMenu("Add")) {
        item(EditorAction::AddGroup, document != nullptr);
        item(EditorAction::AddVox, document != nullptr);
        item(EditorAction::AddLight, document != nullptr);
        item(EditorAction::AddCamera, document != nullptr);
        item(EditorAction::AddLocation, document != nullptr);
        item(EditorAction::AddInstance, document != nullptr);
        ImGui::EndMenu();
    }

    if (ImGui::BeginMenu("View")) {
        for (const Panel& panel : panels_.panels()) {
            if (panel.visible != nullptr) {
                static_cast<void>(ImGui::MenuItem(panel.title.c_str(), nullptr,
                                                  panel.visible));
            }
        }
        ImGui::Separator();
        item(EditorAction::FocusSelection, document != nullptr);
        item(EditorAction::FocusOrigin, document != nullptr);
        item(EditorAction::ResetLayout);
        ImGui::EndMenu();
    }

    if (ImGui::BeginMenu("Project")) {
        ImGui::TextDisabled("%s", project_.name.c_str());
        ImGui::Separator();
        std::string executable = project_.game_executable.generic_string();
        ImGui::SetNextItemWidth(ImGui::GetFontSize() * 20.0F);
        std::array<char, 512> buffer{};
        const std::size_t copied =
            std::min(executable.size(), buffer.size() - 1);
        std::ranges::copy_n(executable.begin(),
                            static_cast<std::ptrdiff_t>(copied),
                            buffer.begin());
        if (ImGui::InputTextWithHint("Game", "build/game.exe", buffer.data(),
                                     buffer.size())) {
            project_.game_executable = buffer.data();
        }
        if (ImGui::IsItemDeactivatedAfterEdit() && !project_root_.empty()) {
            static_cast<void>(save_project(project_root_, project_));
        }
        ImGui::EndMenu();
    }

    const float right = ImGui::GetWindowWidth() - (ImGui::GetFontSize() * 8.0F);
    ImGui::SetCursorPosX(std::max(right, 0.0F));
    if (launcher_.running()) {
        if (ImGui::Button(action_label(EditorAction::StopGame))) {
            context.actions.request(EditorAction::StopGame);
        }
    } else if (ImGui::Button(action_label(EditorAction::PlayGame))) {
        context.actions.request(EditorAction::PlayGame);
    }
    ImGui::EndMainMenuBar();
}

std::filesystem::path EditorApp::game_binary() const {
    return project_binary(project_root_, project_);
}

bool EditorApp::build_project() {
    return builder_.start(project_root_, project_.name, console_);
}

void EditorApp::poll_build() {
    builder_.poll(console_);
    if (!builder_.take_succeeded() || !pending_launch_.has_value()) {
        return;
    }
    const LaunchRequest launch = *std::move(pending_launch_);
    pending_launch_.reset();
    if (launcher_.launch(launch, console_) && launcher_.embedded()) {
        viewport_.set_centre(CentreView::Game);
    }
}

void EditorApp::place_game_window() {
    if (!launcher_.running() || !launcher_.embedded()) {
        return;
    }
    const ViewportView& view = viewport_.view();
    const WindowRect rect{static_cast<int>(view.input_min.x),
                          static_cast<int>(view.input_min.y),
                          static_cast<int>(view.input_size.x),
                          static_cast<int>(view.input_size.y)};
    static_cast<void>(place_embedded_window(
        launcher_.process_id(), rect, viewport_.centre() == CentreView::Game));
}

void EditorApp::draw_status_bar(EditorContext& context) {
    const ImGuiViewport* main = ImGui::GetMainViewport();
    const float height = ImGui::GetFrameHeight();
    ImGui::SetNextWindowPos(
        ImVec2{main->Pos.x, main->Pos.y + main->Size.y - height});
    ImGui::SetNextWindowSize(ImVec2{main->Size.x, height});
    const ImGuiWindowFlags flags =
        ImGuiWindowFlags_NoDecoration | ImGuiWindowFlags_NoDocking |
        ImGuiWindowFlags_NoSavedSettings | ImGuiWindowFlags_NoNav |
        ImGuiWindowFlags_NoBringToFrontOnFocus;
    ImGui::PushStyleVar(ImGuiStyleVar_WindowPadding,
                        ImVec2{status_bar_padding * scale_,
                               status_bar_padding * 0.25F * scale_});
    if (ImGui::Begin("##status", nullptr, flags)) {
        const Document* document = context.document();
        ImGui::PushStyleColor(ImGuiCol_Text, to_vec4(palette().text_secondary));
        if (document == nullptr) {
            ImGui::TextUnformatted("No scene");
        } else {
            ImGui::Text(
                "%s  |  %zu nodes  |  %s", document->tab_label().c_str(),
                document->prefab().nodes().size(),
                document->history().can_undo()
                    ? std::string{document->history().undo_name()}.c_str()
                    : "no history");
        }
        ImGui::SameLine();
        ImGui::Text("  |  %s  |  %s",
                    viewport_.space() == GizmoSpace::Local ? "local" : "world",
                    launcher_.running() ? "game running" : "game stopped");
        ImGui::PopStyleColor();
        if (builder_.running()) {
            ImGui::SameLine();
            ImGui::PushStyleColor(ImGuiCol_Text, to_vec4(palette().accent));
            if (builder_.total() > 0) {
                ImGui::Text("  |  %s %d/%d", builder_.status().c_str(),
                            builder_.done(), builder_.total());
            } else {
                ImGui::Text("  |  %s...", builder_.status().c_str());
            }
            ImGui::PopStyleColor();
        }
    }
    ImGui::End();
    ImGui::PopStyleVar();
}

void EditorApp::update(Scene& scene, const FrameInfo& frame) {
    EditorContext context = make_context(scene);

    launcher_.poll(console_);
    poll_build();
    poll_focus(context);
    poll_shortcuts(actions_, launcher_.running());

    draw_menu_bar(context);
    const ImGuiID dock_space = begin_dock_space();
    const bool wants_reset = reset_layout_;
    if (!layout_built_ || wants_reset) {
        std::error_code failure;
        const bool has_layout =
            std::filesystem::exists(user_layout_path(), failure);
        if (wants_reset || !has_layout) {
            build_default_layout(dock_space);
        }
        layout_built_ = true;
        reset_layout_ = false;
    }

    panels_.draw_all(context);
    viewport_.draw(context, scene, frame, central_area(dock_space));
    place_game_window();
    draw_status_bar(context);

    run_actions(context);
    sync_preview(scene);
    refresh_window_title();
    persist_project_state();
    persist_settings();
}

void EditorApp::file_dropped(const FileDrop& drop) {
    const std::string extension = lowered(drop.path.extension().string());
    if (extension == prefab_extension) {
        open_document(drop.path);
        return;
    }
    if (extension != vox_extension) {
        console_.warning("Ignored dropped file " +
                         drop.path.filename().string());
        return;
    }
    Document* document = documents_.current();
    if (document == nullptr) {
        return;
    }
    std::error_code failure;
    const std::string relative =
        std::filesystem::relative(drop.path, assets_->root(), failure)
            .generic_string();
    PrefabNode node = make_node(PrefabNodeKind::Vox);
    node.name = drop.path.stem().string();
    node.vox.file = relative.empty() ? drop.path.string() : relative;
    console_.info("Added " + node.vox.file);
    document->apply(std::make_unique<AddNodeCommand>(
        std::move(node), document->selection().primary(), "Add Vox"));
}
} // namespace voxel::editor
