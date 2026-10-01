#include "app/editor_app.hpp"

#include "app/authoring.hpp"
#include "app/layout.hpp"
#include "app/shortcuts.hpp"
#include "app/theme.hpp"
#include "panels/panels.hpp"
#include "viewport/game_view.hpp"
#include "viewport/gizmo_draw.hpp"

#include <algorithm>
#include <array>
#include <exception>
#include <imgui.h>
#include <span>
#include <system_error>
#include <utility>
#include <vector>
#include <voxel/asset_meta.hpp>
#include <voxel/desktop.hpp>
#include <voxel/document_file.hpp>
#include <voxel/project.hpp>

namespace voxel::editor {
namespace {

constexpr const char* scene_extension = ".scene";
constexpr const char* prefab_extension = ".prefab";
constexpr const char* vox_extension = ".vox";
constexpr float status_bar_padding = 4.0F;

/**
 * @brief Returns the text with ASCII letters lowercased.
 * @param value Text to convert.
 */
[[nodiscard]] std::string lowered(std::string value) {
    std::ranges::transform(value, value.begin(), [](char character) {
        return static_cast<char>(
            std::tolower(static_cast<unsigned char>(character)));
    });
    return value;
}

/**
 * @brief Removes the selected nodes as one undo entry.
 * @param document Document to edit.
 * @param name Undo menu label.
 */
void remove_selection(Document& document, std::string name) {
    remove_nodes(document, document.selection().nodes(), std::move(name));
}

/**
 * @brief Replaces the selection with the given nodes.
 * @param document Document whose selection changes.
 * @param nodes Nodes to select.
 */
void select_nodes(Document& document, std::span<const Guid> nodes) {
    document.selection().clear();
    for (const Guid node : nodes) {
        document.selection().add(node);
    }
}

} // namespace

EditorApp::EditorApp(std::filesystem::path project_root)
    : project_root_{std::move(project_root)} {}

EditorApp::~EditorApp() = default;

bool EditorApp::plays_audio() const {
    return false;
}

bool EditorApp::plays_animation() const {
    return false;
}

bool EditorApp::simulates_physics() const {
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

void EditorApp::start(const AppContext& context) {
    Scene& scene = context.scene;
    components_ = &component_registry();
    register_builtin_subsystems(subsystems_);
    for (const std::unique_ptr<PanelContribution>& panel :
         subsystems_.panels()) {
        PanelContribution* contribution = panel.get();
        panels_.add(contribution->id(), contribution->title(),
                    contribution->visible(),
                    [contribution](EditorContext& context) {
                        contribution->draw(context);
                    });
    }

    viewport_.game_settings() =
        GameViewSettings{settings_.game_resolution, settings_.game_zoom};

    camera_ = scene.create_camera();
    Camera& camera = scene.camera(camera_);
    camera.set_perspective(viewport_.control().fov_degrees(),
                           ClipRange{0.05F, 500.0F});
    scene.set_current_camera(camera_);
    viewport_.set_camera(camera_);

    apply_preview_environment(scene, nullptr, false);

    panels_.add("hierarchy", "Hierarchy", &settings_.show_hierarchy,
                draw_hierarchy_panel);
    panels_.add("inspector", "Inspector", &settings_.show_inspector,
                draw_inspector_panel);
    panels_.add("project", "Project", &settings_.show_assets,
                draw_project_panel);
    panels_.add("console", "Console", &settings_.show_console,
                draw_console_panel);
    panels_.add("profiler", "Profiler", &settings_.show_profiler,
                draw_profiler_panel);

    const std::filesystem::path root =
        project_root_.empty() ? settings_.last_project : project_root_;
    if (!root.empty()) {
        open_project(root);
    }
    if (assets_ == nullptr) {
        assets_ =
            std::make_unique<AssetLibrary>(std::filesystem::current_path());
        preview_ = std::make_unique<Preview>(*assets_, *components_);
        console_.info("No project open. Use File, Open Project to begin.");
    }
    if (documents_.empty()) {
        static_cast<void>(documents_.create(DocumentKind::Scene));
    }
    refresh_window_title();
}

EditorContext EditorApp::make_context(Scene& scene) {
    return EditorContext{
        documents_, *assets_,      *components_, project_tree_,  *preview_,
        console_,   settings_,     project_,     project_state_, subsystems_,
        viewport_,  launcher_,     builder_,     actions_,       edits_,
        clipboard_, project_root_, &scene};
}

std::filesystem::path EditorApp::backup_directory() const {
    if (project_root_.empty()) {
        return {};
    }
    return project_state_directory(project_root_) / "backups";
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
    preview_ = std::make_unique<Preview>(*assets_, *components_);
    previewed_document_ = DocumentList::not_found;
    project_tree_.set_root(asset_root);

    ensure_project_state_directory(project_root_);
    recover_asset_moves(project_state_directory(project_root_));
    for (const std::string& clash : assets_->index().duplicates()) {
        console_.error("Duplicate asset identity: " + clash);
    }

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
    if (!project_.startup_scene.empty() &&
        !std::filesystem::exists(asset_root / project_.startup_scene,
                                 failure)) {
        console_.warning("The project's startup scene " +
                         project_.startup_scene.generic_string() +
                         " does not exist");
    } else if (documents_.empty() && !project_.startup_scene.empty()) {
        open_document(asset_root / project_.startup_scene);
    }

    refresh_schema(true);

    session_.set_allowed(settings_.allow_attach);
    session_.start(project_root_, console_);

    settings_.last_project = project_root_;
    std::erase(settings_.recent_projects, project_root_.generic_string());
    settings_.recent_projects.insert(settings_.recent_projects.begin(),
                                     project_root_.generic_string());
    if (settings_.recent_projects.size() > 8) {
        settings_.recent_projects.resize(8);
    }
    persist_settings();
    subsystems_.project_changed();
    console_.success("Opened project " + project_.name);
}

void EditorApp::open_document(const std::filesystem::path& path) {
    std::error_code failure;
    if (!std::filesystem::exists(path, failure)) {
        console_.error("No such document: " + path.string());
        return;
    }
    const std::size_t existing = documents_.find(path);
    if (existing != DocumentList::not_found) {
        documents_.set_current(existing);
        return;
    }
    try {
        Document document = load_document(path);
        document.set_saved_at(std::filesystem::last_write_time(path, failure));
        static_cast<void>(documents_.add(std::move(document)));
        console_.info("Opened " + path.filename().string());
    } catch (const std::exception& error) {
        console_.error(std::string{"Could not open the document: "} +
                       error.what());
    }
}

bool EditorApp::save_document(Document& document,
                              const std::filesystem::path& path) {
    std::error_code failure;
    if (!document.path().empty() && document.path() == path &&
        changed_on_disk(path, document.saved_at())) {
        console_.error(path.filename().string() +
                       " changed on disk since it was opened; use Save As "
                       "or reopen it");
        return false;
    }
    try {
        const Guid id = save_document_file(document, path, backup_directory());
        document.set_asset(id);
        document.set_path(path);
        document.mark_saved();
        document.set_saved_at(std::filesystem::last_write_time(path, failure));
        console_.success("Saved " + path.filename().string());
        project_tree_.rescan();
        assets_->index().add(
            id, std::filesystem::relative(path, assets_->root(), failure)
                    .generic_string());
        assets_->clear();
        return true;
    } catch (const std::exception& error) {
        console_.error(std::string{"Could not save the document: "} +
                       error.what());
        return false;
    }
}

void EditorApp::persist_settings() {
    settings_.game_resolution = viewport_.game_settings().resolution;
    settings_.game_zoom = viewport_.game_settings().zoom;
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

void EditorApp::reload_open_document(EditorContext& context,
                                     const std::string& relative) {
    const std::size_t index = documents_.find(assets_->root() / relative);
    if (index == DocumentList::not_found) {
        return;
    }
    std::string message;
    switch (reload_document(documents_.at(index), message)) {
    case ReloadOutcome::Reloaded:
        previewed_document_ = DocumentList::not_found;
        context.console.info(message);
        break;
    case ReloadOutcome::Conflict:
        context.console.warning(message);
        break;
    case ReloadOutcome::Failed:
        context.console.error(message);
        break;
    case ReloadOutcome::Unchanged:
        break;
    }
}

void EditorApp::poll_project_changes(EditorContext& context) {
    std::size_t reloaded = 0;
    bool reindex = false;
    for (const TreeChange& change : project_tree_.take_changes()) {
        if (change.kind == TreeChangeKind::Rescanned) {
            assets_->clear();
            assets_->rescan();
            previewed_document_ = DocumentList::not_found;
            context.console.warning("Many files changed at once; the project "
                                    "was rescanned");
            reloaded = 0;
            reindex = false;
            continue;
        }
        if (change.entry_kind == EntryKind::Source) {
            continue;
        }
        if (change.kind != TreeChangeKind::Modified) {
            reindex = true;
        }
        if (!is_placeable_entry(change.entry_kind) &&
            !is_document_entry(change.entry_kind)) {
            continue;
        }
        assets_->forget(change.relative);
        previewed_document_ = DocumentList::not_found;
        ++reloaded;
        if (is_document_entry(change.entry_kind)) {
            reload_open_document(context, change.relative);
        }
    }
    if (reindex) {
        assets_->rescan();
    }
    if (reloaded != 0) {
        context.console.info("Reloaded " + std::to_string(reloaded) +
                             " changed asset(s)");
    }

    const bool focused = window_focused();
    if (focused && !was_focused_ && !project_tree_.watching()) {
        project_tree_.rescan();
        assets_->clear();
        assets_->rescan();
        previewed_document_ = DocumentList::not_found;
    }
    was_focused_ = focused;
}

void EditorApp::sync_preview(Scene& scene) {
    Document* document = documents_.current();
    apply_preview_environment(scene, document, settings_.scene_lighting);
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
        static_cast<void>(document->take_focus());
        return;
    }
    const DocumentChange change = document->take_change();
    const Guid node = document->take_focus();
    if (change == DocumentChange::Structure) {
        preview_->rebuild(scene, *document);
        if (!preview_->error().empty()) {
            console_.error(preview_->error());
        }
    } else if (change == DocumentChange::Node) {
        if (node.valid()) {
            preview_->sync_node(scene, *document, node);
        } else {
            preview_->rebuild(scene, *document);
        }
    }
}

void EditorApp::add_entity(EditorContext& context, std::string_view type,
                           bool as_child) {
    Document* document = context.document();
    if (document == nullptr) {
        return;
    }
    const Guid selected = document->selection().primary();
    if (is_ui_component(context.components, type) &&
        find_instance(document->content(), selected) != nullptr) {
        console_.error("Open " +
                       std::string{node_name(document->content(), selected)} +
                       " to add widgets to it: an instanced interface is a "
                       "reference and cannot be changed from here");
        return;
    }
    const Guid parent = creation_parent(document->content(), context.components,
                                        selected, type, as_child);
    std::string error;
    const Guid added =
        create_entity(*document, context.components,
                      EntityRequest{parent, std::string{type}, {}}, error);
    if (!added.valid()) {
        console_.error(error.empty() ? "Could not create the entity" : error);
        return;
    }
    request_hierarchy_rename(added);
}

void EditorApp::save_selection_as_prefab(const std::filesystem::path& path) {
    Document* document = documents_.current();
    if (document == nullptr || document->selection().empty()) {
        return;
    }
    const PrefabExtract extract =
        extracted_prefab(document->content(), document->selection().nodes());
    if (!extract.ok()) {
        console_.error(extract.error);
        return;
    }
    try {
        const Guid id = save_prefab(extract.asset, path, backup_directory());
        project_tree_.rescan();
        assets_->clear();
        assets_->rescan();
        console_.success("Saved prefab " + path.filename().string() + " (" +
                         to_string(id) + ")");
    } catch (const std::exception& error) {
        console_.error(std::string{"Could not save the prefab: "} +
                       error.what());
    }
}

bool EditorApp::save_for_play() {
    Document* document = documents_.current();
    if (document == nullptr || document->kind() != DocumentKind::Scene) {
        console_.error("Open a scene document before pressing Play");
        return false;
    }
    if (document->path().empty()) {
        console_.error("Save the scene before pressing Play");
        actions_.request(EditorAction::SaveDocumentAs);
        return false;
    }
    if (document->modified() && !save_document(*document, document->path())) {
        return false;
    }
    for (std::size_t index = 0; index < documents_.size(); ++index) {
        Document& other = documents_.at(index);
        if (index == documents_.current_index() ||
            other.kind() == DocumentKind::Scene || !other.modified()) {
            continue;
        }
        if (other.path().empty()) {
            console_.error("Save " + other.title() + " before pressing Play");
            return false;
        }
        if (!save_document(other, other.path())) {
            return false;
        }
    }
    return true;
}

void EditorApp::start_game() {
    Document* document = documents_.current();
    if (document == nullptr) {
        return;
    }
    if (project_.game_executable.empty()) {
        console_.error("This project has no game_executable in project.voxel; "
                       "set it to the program that runs the project");
        return;
    }
    std::error_code failure;
    if (!std::filesystem::exists(game_binary(), failure)) {
        console_.error("The game has not been built yet; use Build and Play");
        return;
    }
    if (!schema_matches_binary()) {
        console_.error("The game schema does not match the built executable; "
                       "use Build and Play");
        return;
    }
    const std::string relative =
        std::filesystem::relative(document->path(), assets_->root(), failure)
            .generic_string();

    LaunchRequest launch;
    launch.working_directory = assets_->root();
    launch.embed_handle = window_handle();
    launch.executable = game_binary();
    launch.arguments = split_arguments(project_.game_arguments);
    launch.arguments.emplace_back("--scene");
    launch.arguments.push_back(relative);
    if (settings_.profile_game) {
        launch.profile =
            project_state_directory(project_root_) / "profile" / "play.vprof";
    }
    if (schema_.has_value()) {
        console_.info("Playing build " + schema_->build_id);
    }
    if (launcher_.launch(launch, console_) && launcher_.embedded()) {
        viewport_.set_centre(CentreView::Game);
    }
}

void EditorApp::perform(EditorContext& context, const ActionRequest& request) {
    Document* document = context.document();
    switch (request.action) {
    case EditorAction::None:
        break;
    case EditorAction::NewScene:
        static_cast<void>(documents_.create(DocumentKind::Scene));
        break;
    case EditorAction::NewPrefab:
        static_cast<void>(documents_.create(DocumentKind::Prefab));
        break;
    case EditorAction::NewUi:
        static_cast<void>(documents_.create(DocumentKind::Ui));
        break;
    case EditorAction::OpenDocument:
        if (!request.payload.empty()) {
            open_document(assets_->root() / request.payload);
        } else {
            FileDialog dialog;
            dialog.title = "Open Document";
            dialog.directory = assets_->root();
            dialog.filters.push_back(FileFilter{"Scene", "scene"});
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
            const DocumentKind kind = document->kind();
            const std::string label{document_label(kind)};
            const std::string extension{document_extension(kind).substr(1)};
            FileDialog dialog;
            dialog.title = "Save " + label + " As";
            dialog.directory = assets_->root();
            dialog.filters.push_back(FileFilter{label, extension});
            show_save_file_dialog(
                dialog,
                [this, kind](std::span<const std::filesystem::path> paths) {
                    Document* target = documents_.current();
                    if (target == nullptr || paths.empty()) {
                        return;
                    }
                    std::filesystem::path path = paths.front();
                    if (path.extension().empty()) {
                        path.replace_extension(document_extension(kind));
                    }
                    target->set_asset(Guid{});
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
    case EditorAction::NewBehavior: {
        BehaviorRequest wanted;
        wanted.name = request.payload;
        wanted.type_key = behavior_type_key(wanted.name);
        const BehaviorScaffold scaffold =
            add_project_behavior(project_root_, wanted);
        if (!scaffold.ok) {
            console_.error(scaffold.message);
            break;
        }
        project_tree_.rescan();
        console_.success("Created " + scaffold.message + " as " +
                         wanted.type_key);
        static_cast<void>(open_path(scaffold.source));
        static_cast<void>(build_project());
        break;
    }
    case EditorAction::RefreshSchema:
        refresh_schema(false);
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
            const std::vector<Guid> roots = selection_roots(
                document->content(), document->selection().nodes());
            if (roots.empty()) {
                break;
            }
            DocumentState next = document->state();
            std::vector<Guid> copies;
            for (const Guid root : roots) {
                const std::array<Guid, 1> one{root};
                const EntityDocument fragment =
                    extracted_nodes(document->content(), one);
                const std::vector<Guid> added =
                    inserted_document(next.content, fragment,
                                      node_parent(document->content(), root));
                for (const Guid copy : added) {
                    set_node_sibling_index(
                        next.content, copy,
                        node_sibling_index(next.content, root) + 1);
                }
                copies.insert(copies.end(), added.begin(), added.end());
            }
            document->apply(std::make_unique<ReplaceStateCommand>(
                std::move(next), "Duplicate"));
            select_nodes(*document, copies);
        }
        break;
    case EditorAction::CopySelection:
        if (document != nullptr && !document->selection().empty()) {
            clipboard_ = extracted_nodes(document->content(),
                                         document->selection().nodes());
        }
        break;
    case EditorAction::CutSelection:
        if (document != nullptr && !document->selection().empty()) {
            clipboard_ = extracted_nodes(document->content(),
                                         document->selection().nodes());
            remove_selection(*document, "Cut");
        }
        break;
    case EditorAction::PasteNodes:
        if (document != nullptr && !clipboard_.empty()) {
            const Guid primary = document->selection().primary();
            const Guid parent = has_node(document->content(), primary)
                                    ? node_parent(document->content(), primary)
                                    : Guid{};
            DocumentState next = document->state();
            const std::vector<Guid> added =
                inserted_document(next.content, clipboard_, parent);
            document->apply(std::make_unique<ReplaceStateCommand>(
                std::move(next), "Paste"));
            select_nodes(*document, added);
        }
        break;
    case EditorAction::RenameSelection:
        if (document != nullptr && !document->selection().empty()) {
            request_hierarchy_rename(document->selection().primary());
        }
        break;
    case EditorAction::SaveSelectionAsPrefab:
        if (document != nullptr && !document->selection().empty()) {
            FileDialog dialog;
            dialog.title = "Save Selection as Prefab";
            dialog.directory = assets_->root();
            dialog.filters.push_back(FileFilter{"Prefab", "prefab"});
            show_save_file_dialog(
                dialog, [this](std::span<const std::filesystem::path> paths) {
                    if (paths.empty() || assets_ == nullptr) {
                        return;
                    }
                    std::filesystem::path path = paths.front();
                    if (path.extension().empty()) {
                        path.replace_extension(prefab_extension);
                    }
                    save_selection_as_prefab(path);
                });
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
    case EditorAction::AddEntity:
        add_entity(context, request.payload, false);
        break;
    case EditorAction::AddChildEntity:
        add_entity(context, request.payload, true);
        break;
    case EditorAction::CreateEmptyParent:
        if (document != nullptr && !document->selection().empty()) {
            if (!create_empty_parent(*document, document->selection().nodes())
                     .valid()) {
                console_.error(
                    "Select nodes that share a parent before grouping them");
            }
        }
        break;
    case EditorAction::PasteAsChild:
        if (document != nullptr && !clipboard_.empty()) {
            const Guid parent = document->selection().primary();
            select_nodes(*document, insert_nodes(*document, clipboard_, parent,
                                                 "Paste As Child"));
        }
        break;
    case EditorAction::SelectChildren:
        if (document != nullptr && !document->selection().empty()) {
            std::vector<Guid> wanted;
            for (const Guid root : selection_roots(
                     document->content(), document->selection().nodes())) {
                for (const NodeRef& node :
                     subtree_nodes(document->content(), root)) {
                    wanted.push_back(node.id);
                }
            }
            select_nodes(*document, wanted);
        }
        break;
    case EditorAction::SetAsFirstSibling:
    case EditorAction::SetAsLastSibling:
        if (document != nullptr && !document->selection().empty()) {
            const Guid primary = document->selection().primary();
            const Guid parent = node_parent(document->content(), primary);
            const std::size_t index =
                request.action == EditorAction::SetAsFirstSibling
                    ? 0
                    : sibling_count(document->content(), parent);
            const std::array<Guid, 1> one{primary};
            move_nodes(*document, one, parent, index);
        }
        break;
    case EditorAction::ToggleActive:
        if (document != nullptr && !document->selection().empty()) {
            const bool active = node_active(document->content(),
                                            document->selection().primary());
            set_nodes_active(*document, document->selection().nodes(), !active);
        }
        break;
    case EditorAction::BuildAndPlay:
        if (save_for_play()) {
            play_after_build_ = build_project();
        }
        break;
    case EditorAction::PlayGame:
        if (save_for_play()) {
            start_game();
        }
        break;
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
        item(EditorAction::NewScene);
        item(EditorAction::NewPrefab);
        item(EditorAction::NewUi);
        item(EditorAction::OpenDocument);
        ImGui::Separator();
        item(EditorAction::SaveDocument, document != nullptr);
        item(EditorAction::SaveDocumentAs, document != nullptr);
        item(EditorAction::CloseDocument, document != nullptr);
        ImGui::Separator();
        item(EditorAction::NewProject);
        item(EditorAction::OpenProject);
        item(EditorAction::BuildProject, !project_root_.empty());
        item(EditorAction::RefreshSchema, !project_root_.empty());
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
        ImGui::Separator();
        item(EditorAction::SaveSelectionAsPrefab, has_selection);
        ImGui::EndMenu();
    }

    if (ImGui::BeginMenu("Add")) {
        const bool open = document != nullptr;
        const bool has_selection = open && !document->selection().empty();
        draw_create_menu(context, EditorAction::AddEntity, open);
        ImGui::Separator();
        item(EditorAction::AddChildEntity, has_selection);
        item(EditorAction::CreateEmptyParent, has_selection);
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
        std::string startup = project_.startup_scene.generic_string();
        std::array<char, 512> scene_buffer{};
        const std::size_t scene_copied =
            std::min(startup.size(), scene_buffer.size() - 1);
        std::ranges::copy_n(startup.begin(),
                            static_cast<std::ptrdiff_t>(scene_copied),
                            scene_buffer.begin());
        ImGui::SetNextItemWidth(ImGui::GetFontSize() * 20.0F);
        if (ImGui::InputTextWithHint("Startup scene", "scenes/main.scene",
                                     scene_buffer.data(),
                                     scene_buffer.size())) {
            project_.startup_scene = scene_buffer.data();
        }
        if (ImGui::IsItemDeactivatedAfterEdit() && !project_root_.empty()) {
            static_cast<void>(save_project(project_root_, project_));
        }
        if (schema_.has_value()) {
            ImGui::TextDisabled("Schema %s%s", schema_->build_id.c_str(),
                                schema_stale_ ? " (stale)" : "");
        } else {
            ImGui::TextDisabled("No game schema");
        }
        ImGui::Separator();
        if (ImGui::MenuItem("Allow attached sessions", nullptr,
                            &settings_.allow_attach)) {
            session_.set_allowed(settings_.allow_attach);
            if (settings_.allow_attach) {
                session_.start(project_root_, console_);
            } else {
                session_.stop();
                console_.info("Attached sessions refused");
            }
        }
        if (session_.listening()) {
            ImGui::TextDisabled("Session %s on 127.0.0.1:%u",
                                session_.name().c_str(),
                                static_cast<unsigned>(session_.port()));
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
    return builder_.start(project_root_, project_, console_);
}

void EditorApp::refresh_schema(bool quiet) {
    const std::filesystem::path path =
        project_schema_path(project_root_, project_);
    std::error_code failure;
    if (path.empty() || !std::filesystem::exists(path, failure)) {
        schema_stale_ = schema_.has_value();
        if (!quiet) {
            console_.warning("No exported game schema; build the project");
        }
        return;
    }
    try {
        GameSchema loaded = load_game_schema(path);
        apply_game_schema(loaded, *components_);
        schema_ = std::move(loaded);
        schema_stale_ = !schema_matches_binary();
        previewed_document_ = DocumentList::not_found;
        if (!quiet) {
            console_.success("Loaded game schema " + schema_->build_id + " (" +
                             std::to_string(schema_->types.size()) +
                             " type(s))");
        }
        if (schema_stale_) {
            console_.warning("The game schema is older than the executable");
        }
    } catch (const std::exception& error) {
        schema_stale_ = true;
        console_.error(std::string{"Could not read the game schema: "} +
                       error.what());
    }
}

bool EditorApp::schema_matches_binary() const {
    if (!schema_.has_value()) {
        return false;
    }
    const std::filesystem::path binary = game_binary();
    if (binary.empty()) {
        return false;
    }
    return schema_->build_id == executable_identity(binary);
}

void EditorApp::poll_build() {
    builder_.poll(console_);
    if (!builder_.take_succeeded()) {
        return;
    }
    refresh_schema(false);
    if (play_after_build_) {
        play_after_build_ = false;
        start_game();
    }
}

void EditorApp::place_game_window() {
    if (!launcher_.running() || !launcher_.embedded()) {
        return;
    }
    const GameSurface& surface = viewport_.game_surface();
    const bool showing = viewport_.centre() == CentreView::Game &&
                         surface.visible && surface.size.x >= 1.0F &&
                         surface.size.y >= 1.0F;
    const WindowRect rect{
        static_cast<int>(surface.min.x), static_cast<int>(surface.min.y),
        static_cast<int>(surface.size.x), static_cast<int>(surface.size.y)};
    static_cast<void>(place_embedded_window(launcher_.process_id(), rect,
                                            showing, viewport_.game_cutouts()));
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
            ImGui::TextUnformatted("No document");
        } else {
            ImGui::Text(
                "%s  |  %zu entities  |  %zu prefab instances  |  %s",
                document->tab_label().c_str(),
                document->content().entities.size(),
                document->content().instances.size(),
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
        ImGui::SameLine();
        if (!settings_.allow_attach) {
            ImGui::PushStyleColor(ImGuiCol_Text,
                                  to_vec4(palette().text_secondary));
            ImGui::TextUnformatted("  |  attach refused");
            ImGui::PopStyleColor();
        } else if (session_.listening()) {
            ImGui::PushStyleColor(ImGuiCol_Text, to_vec4(palette().accent));
            ImGui::Text("  |  session %s  |  %zu edit(s) attached",
                        session_.name().c_str(), session_.served());
            ImGui::PopStyleColor();
        }
    }
    ImGui::End();
    ImGui::PopStyleVar();
}

void EditorApp::update(const AppContext& app, const FrameInfo& frame) {
    Scene& scene = app.scene;
    EditorContext context = make_context(scene);

    launcher_.poll(console_);
    poll_build();
    poll_project_changes(context);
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
    subsystems_.update_frame(context, frame);
    viewport_.draw(context, scene, frame, central_area(dock_space));
    place_game_window();
    draw_status_bar(context);

    run_actions(context);
    session_.poll(documents_, assets_->root(), console_);
    sync_preview(scene);
    refresh_window_title();
    persist_project_state();
    persist_settings();
}

void EditorApp::file_dropped(const FileDrop& drop) {
    const std::string extension = lowered(drop.path.extension().string());
    if (extension == scene_extension || extension == prefab_extension) {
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
    const AssetMeta meta = ensure_asset_meta(drop.path);
    assets_->index().add(meta.id, relative);

    DocumentState next = document->state();
    EntityRecord entity = vox_entity(
        *components_, unique_node_name(next.content, drop.path.stem().string()),
        AssetReference{meta.id, relative});
    const Guid added = entity.id;
    next.content.entities.push_back(std::move(entity));
    document->apply(std::make_unique<ReplaceStateCommand>(std::move(next),
                                                          "Add Vox", added));
    document->selection().set(added);
    console_.info("Added " + relative);
}
} // namespace voxel::editor
