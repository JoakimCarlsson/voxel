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

class EditorApp final : public App {
  public:
    explicit EditorApp(std::filesystem::path project_root);
    ~EditorApp() override;

    void configure_ui() override;
    void configure_input(InputMap& input_map) override;
    void start(const AppContext& context) override;
    void update(const AppContext& app, const FrameInfo& frame) override;
    void file_dropped(const FileDrop& drop) override;

    [[nodiscard]] bool simulates_physics() const override;
    [[nodiscard]] bool plays_audio() const override;
    [[nodiscard]] bool plays_animation() const override;
    [[nodiscard]] bool has_engine_hud() const override;
    [[nodiscard]] bool has_engine_debug_panel() const override;

  private:
    [[nodiscard]] EditorContext make_context(Scene& scene);
    void open_project(const std::filesystem::path& root);
    void persist_settings();
    void persist_project_state();
    void draw_menu_bar(EditorContext& context);
    void draw_status_bar(EditorContext& context);
    void place_game_window();
    bool build_project();
    void poll_build();
    void refresh_schema(bool quiet);
    [[nodiscard]] bool schema_matches_binary() const;
    [[nodiscard]] std::filesystem::path game_binary() const;
    [[nodiscard]] std::filesystem::path backup_directory() const;
    void run_actions(EditorContext& context);
    void perform(EditorContext& context, const ActionRequest& request);
    void sync_preview(Scene& scene);
    void refresh_window_title();
    void poll_project_changes(EditorContext& context);
    void reload_open_document(EditorContext& context,
                              const std::string& relative);
    void add_entity(EditorContext& context, std::string_view type,
                    bool as_child);
    void save_selection_as_prefab(const std::filesystem::path& path);
    void open_document(const std::filesystem::path& path);
    bool save_document(Document& document, const std::filesystem::path& path);
    bool save_for_play();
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
