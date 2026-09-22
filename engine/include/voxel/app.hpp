#pragma once

#include <cstdint>
#include <voxel/desktop.hpp>
#include <voxel/input.hpp>
#include <voxel/scene.hpp>
#include <voxel/scene_runtime.hpp>
#include <voxel/ui.hpp>

namespace voxel {

class AssetLibrary;

struct AppContext {
    Scene& scene;
    SceneRuntime& runtime;
    AssetLibrary& assets;
    ui::Ui& ui;
};

struct FrameInfo {
    double elapsed_seconds{};
    float delta_seconds{};
    std::uint64_t frame_index{};
    std::uint32_t physics_steps{};
    float physics_alpha{1.0F};
    float aspect_ratio{1.0F};
};

struct FixedFrameInfo {
    double elapsed_seconds{};
    float step_seconds{};
    std::uint64_t step_index{};
};

class App {
  public:
    App() = default;
    virtual ~App() = default;

    App(const App&) = delete;
    App& operator=(const App&) = delete;

    virtual void configure_input(InputMap& input_map);
    virtual void configure_ui();
    virtual void start(const AppContext& context) = 0;
    virtual void fixed_update(const AppContext& context,
                              const FixedFrameInfo& frame);
    virtual void update(const AppContext& context, const FrameInfo& frame) = 0;

    virtual void file_dropped(const FileDrop& drop);

    [[nodiscard]] virtual bool simulates_physics() const;
    [[nodiscard]] virtual bool plays_audio() const;
    [[nodiscard]] virtual bool plays_animation() const;

    [[nodiscard]] virtual bool has_engine_hud() const;
    [[nodiscard]] virtual bool has_engine_debug_panel() const;
    [[nodiscard]] virtual bool has_debug_ui() const;
    virtual void debug_ui(Scene& scene);
};

} // namespace voxel
