#pragma once

#include "app/actions.hpp"
#include "app/authoring.hpp"
#include "app/console_log.hpp"
#include "app/editor_context.hpp"
#include "app/panel_registry.hpp"
#include "app/session_server.hpp"
#include "app/settings.hpp"
#include "app/subsystem.hpp"
#include "panels/property_table.hpp"
#include "run/game_launcher.hpp"
#include "run/project_builder.hpp"
#include "viewport/viewport.hpp"

#include <filesystem>
#include <memory>
#include <optional>
#include <string>
#include <string_view>
#include <voxel/app.hpp>
#include <voxel/asset_library.hpp>
#include <voxel/game_schema.hpp>
#include <voxel/project.hpp>

namespace voxel::editor {

/** @brief The editor application: owns the open project, documents, panels and
 * viewport, and runs one editor frame per update. */
class EditorApp final : public App {
  public:
    /**
     * @brief Creates the editor; the project is opened in start.
     * @param project_root Project to open at startup, or empty to reopen the
     * last one.
     */
    explicit EditorApp(std::filesystem::path project_root);
    /** @brief Destroys the editor. */
    ~EditorApp() override;

    /** @brief Loads user settings, enables docking, and sets up the layout
     * file, the interface font and the theme. */
    void configure_ui() override;
    /**
     * @brief Adds no input bindings; the editor reads input through Dear ImGui.
     * @param input_map Unused.
     */
    void configure_input(InputMap& input_map) override;
    /**
     * @brief Registers panels and subsystems, creates the editor camera and
     * opens the startup project and a document.
     * @param context Engine context holding the scene.
     */
    void start(const AppContext& context) override;
    /**
     * @brief Runs one editor frame: polls the game, build and project files,
     * draws the interface, then runs queued actions, serves attached sessions
     * and syncs the preview scene.
     * @param app Engine context holding the scene.
     * @param frame Timing of the frame.
     */
    void update(const AppContext& app, const FrameInfo& frame) override;
    /**
     * @brief Opens a dropped scene or prefab, or adds a dropped vox model to
     * the current document.
     * @param drop The dropped file.
     */
    void file_dropped(const FileDrop& drop) override;

    /** @brief Returns false: nothing simulates while authoring. */
    [[nodiscard]] bool simulates_physics() const override;
    /** @brief Returns false: the editor opens no audio output device. */
    [[nodiscard]] bool plays_audio() const override;
    /** @brief Returns false: authored clips stay data. */
    [[nodiscard]] bool plays_animation() const override;

  private:
    /**
     * @brief Bundles the editor state into the context handed to panels.
     * @param scene Scene being displayed.
     */
    [[nodiscard]] EditorContext make_context(Scene& scene);
    /**
     * @brief Opens a project directory: loads its settings, assets and saved
     * documents, starts the attach session and records it as the last project;
     * logs and returns on failure.
     * @param root Project root directory.
     */
    void open_project(const std::filesystem::path& root);
    /** @brief Writes the user settings when they changed since the last write.
     */
    void persist_settings();
    /** @brief Writes the per-project state, including the open documents, when
     * it changed since the last write. */
    void persist_project_state();
    /**
     * @brief Draws the main menu bar and the Play or Stop button.
     * @param context Editor state.
     */
    void draw_menu_bar(EditorContext& context);
    /**
     * @brief Draws the status bar with document, tool, game, build and session
     * information.
     * @param context Editor state.
     */
    void draw_status_bar(EditorContext& context);
    /** @brief Positions the embedded game window over the Game panel, or hides
     * it when that panel is not showing. */
    void place_game_window();
    /**
     * @brief Starts building the project.
     * @return True when the build started.
     */
    bool build_project();
    /** @brief Advances a running build; after a successful one it reloads the
     * game schema and starts the game if Build and Play asked for it. */
    void poll_build();
    /**
     * @brief Loads the project's exported game schema and applies it to the
     * component registry.
     * @param quiet Suppress the warning for a missing schema and the success
     * message.
     */
    void refresh_schema(bool quiet);
    /** @brief Tells whether the loaded game schema was exported by the current
     * game executable. */
    [[nodiscard]] bool schema_matches_binary() const;
    /** @brief Returns the path of the project's game executable. */
    [[nodiscard]] std::filesystem::path game_binary() const;
    /** @brief Returns the directory where saves keep backups, or an empty path
     * when no project is open. */
    [[nodiscard]] std::filesystem::path backup_directory() const;
    /**
     * @brief Executes every action queued during the frame.
     * @param context Editor state.
     */
    void run_actions(EditorContext& context);
    /**
     * @brief Executes one editor action.
     * @param context Editor state.
     * @param request Action and payload to run.
     */
    void perform(EditorContext& context, const ActionRequest& request);
    /**
     * @brief Applies the document's environment and updates the previewed
     * scene: rebuilds it when the document switched or its structure changed,
     * otherwise syncs the changed node.
     * @param scene Scene being displayed.
     */
    void sync_preview(Scene& scene);
    /** @brief Updates the native window title from the project and current
     * document. */
    void refresh_window_title();
    /**
     * @brief Applies file system changes under the asset root: forgets changed
     * assets, reloads open documents and rescans the project when needed.
     * @param context Editor state.
     */
    void poll_project_changes(EditorContext& context);
    /**
     * @brief Reloads an open document whose file changed and reports the
     * outcome in the console.
     * @param context Editor state.
     * @param relative Document path relative to the asset root.
     */
    void reload_open_document(EditorContext& context,
                              const std::string& relative);
    /**
     * @brief Creates an entity of a component type, as a child of the selection
     * when asked, and starts renaming it.
     * @param context Editor state.
     * @param type Component type key, or empty for a plain entity.
     * @param as_child Whether to create under the selection.
     */
    void add_entity(EditorContext& context, std::string_view type,
                    bool as_child);
    /**
     * @brief Saves the selected nodes as a prefab file and rescans the project.
     * @param path Destination file.
     */
    void save_selection_as_prefab(const std::filesystem::path& path);
    /**
     * @brief Opens a document file, or switches to it when already open; logs
     * on failure.
     * @param path Document file.
     */
    void open_document(const std::filesystem::path& path);
    /**
     * @brief Saves a document to a path, refusing when the file changed on disk
     * since it was opened.
     * @param document Document to save.
     * @param path Destination file.
     * @return True when saved.
     */
    bool save_document(Document& document, const std::filesystem::path& path);
    /**
     * @brief Saves the current scene and every modified prefab or interface
     * document so the game sees them.
     * @return False when Play must be cancelled.
     */
    bool save_for_play();
    /** @brief Launches the project's game executable on the current scene,
     * embedding its window when possible; logs and returns when the game is not
     * runnable. */
    void start_game();

    std::filesystem::path project_root_;
    std::string layout_path_;
    std::unique_ptr<AssetLibrary> assets_;
    std::unique_ptr<Preview> preview_;
    ComponentRegistry* components_{};
    DocumentList documents_;
    ProjectTree project_tree_;
    ConsoleLog console_;
    UserSettings settings_;
    ProjectSettings project_;
    ProjectState project_state_;
    SubsystemRegistry subsystems_;
    PanelRegistry panels_;
    Viewport viewport_;
    GameLauncher launcher_;
    ProjectBuilder builder_;
    SessionServer session_;
    std::optional<GameSchema> schema_;
    bool schema_stale_{false};
    bool play_after_build_{false};
    ActionQueue actions_;
    EditTracker edits_;
    EntityDocument clipboard_;
    CameraHandle camera_{};
    std::size_t previewed_document_{DocumentList::not_found};
    std::string window_title_;
    std::string saved_settings_;
    std::string saved_project_state_;
    float scale_{1.0F};
    bool layout_built_{false};
    bool reset_layout_{false};
    bool was_focused_{true};
};
} // namespace voxel::editor
