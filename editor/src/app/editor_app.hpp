#pragma once

#include "app/actions.hpp"
#include "app/asset_watch.hpp"
#include "app/console_log.hpp"
#include "app/editor_context.hpp"
#include "app/panel_registry.hpp"
#include "app/settings.hpp"
#include "app/subsystem.hpp"
#include "panels/property_table.hpp"
#include "preview/preview.hpp"
#include "run/game_launcher.hpp"
#include "run/project_builder.hpp"
#include "viewport/viewport.hpp"

#include <filesystem>
#include <memory>
#include <optional>
#include <string>
#include <voxel/app.hpp>
#include <voxel/asset_library.hpp>
#include <voxel/project.hpp>

namespace voxel::editor {

class EditorApp final : public App {
  public:
    explicit EditorApp(std::filesystem::path project_root);
    ~EditorApp() override;

    void configure_ui() override;
    void configure_input(InputMap& input_map) override;
    void start(Scene& scene) override;
    void update(Scene& scene, const FrameInfo& frame) override;
    void file_dropped(const FileDrop& drop) override;

    [[nodiscard]] bool simulates_physics() const override;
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
    [[nodiscard]] std::filesystem::path game_binary() const;
    void run_actions(EditorContext& context);
    void perform(EditorContext& context, const ActionRequest& request);
    void sync_preview(Scene& scene);
    void refresh_window_title();
    void poll_focus(EditorContext& context);
    void add_node(EditorContext& context, PrefabNodeKind kind);
    void open_document(const std::filesystem::path& path);
    bool save_document(Document& document, const std::filesystem::path& path);

    std::filesystem::path project_root_;
    std::string layout_path_;
    std::unique_ptr<AssetLibrary> assets_;
    std::unique_ptr<Preview> preview_;
    DocumentList documents_;
    AssetWatch asset_watch_;
    ConsoleLog console_;
    UserSettings settings_;
    ProjectSettings project_;
    ProjectState project_state_;
    SubsystemRegistry subsystems_;
    PanelRegistry panels_;
    Viewport viewport_;
    GameLauncher launcher_;
    ProjectBuilder builder_;
    // Set when Play had to build first: the launch it deferred, fired once the
    // build reports success.
    std::optional<LaunchRequest> pending_launch_;
    ActionQueue actions_;
    EditTracker edits_;
    Prefab clipboard_;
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
