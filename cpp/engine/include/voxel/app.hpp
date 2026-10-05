#pragma once

#include <cstdint>
#include <voxel/desktop.hpp>
#include <voxel/input.hpp>
#include <voxel/scene.hpp>
#include <voxel/scene_runtime.hpp>
#include <voxel/ui.hpp>

namespace voxel {

class AssetLibrary;

/** @brief The scene, runtime, assets and interface handed to application
 * callbacks. */
struct AppContext {
    Scene& scene;
    SceneRuntime& runtime;
    AssetLibrary& assets;
    ui::Ui& ui;
};

/** @brief Timing and view information for a rendered frame. */
struct FrameInfo {
    double elapsed_seconds{};
    float delta_seconds{};
    std::uint64_t frame_index{};
    std::uint32_t physics_steps{};
    float physics_alpha{1.0F};
    float aspect_ratio{1.0F};
};

/** @brief Timing information for a fixed physics step. */
struct FixedFrameInfo {
    double elapsed_seconds{};
    float step_seconds{};
    std::uint64_t step_index{};
};

/** @brief Base class for a game or tool driven by the engine loop. */
class App {
  public:
    /** @brief Creates an app. */
    App() = default;
    /** @brief Destroys the app. */
    virtual ~App() = default;

    App(const App&) = delete;
    App& operator=(const App&) = delete;

    /**
     * @brief Registers input actions and bindings.
     * @param input_map Map to configure.
     */
    virtual void configure_input(InputMap& input_map);
    /** @brief Configures the engine's user interface context. */
    virtual void configure_ui();
    /**
     * @brief Called once after startup.
     * @param context Engine services.
     */
    virtual void start(const AppContext& context) = 0;
    /**
     * @brief Called once per fixed physics step.
     * @param context Engine services.
     * @param frame Fixed step timing.
     */
    virtual void fixed_update(const AppContext& context,
                              const FixedFrameInfo& frame);
    /**
     * @brief Called once per rendered frame.
     * @param context Engine services.
     * @param frame Frame timing.
     */
    virtual void update(const AppContext& context, const FrameInfo& frame) = 0;

    /**
     * @brief Called when a file is dropped on the window.
     * @param drop Dropped path and position.
     */
    virtual void file_dropped(const FileDrop& drop);

    /**
     * @brief Tells whether the engine steps physics.
     * @return True when physics runs.
     */
    [[nodiscard]] virtual bool simulates_physics() const;
    /**
     * @brief Tells whether the engine plays audio.
     * @return True when audio plays.
     */
    [[nodiscard]] virtual bool plays_audio() const;
    /**
     * @brief Tells whether the engine plays animation.
     * @return True when animation plays.
     */
    [[nodiscard]] virtual bool plays_animation() const;
    /**
     * @brief Tells whether the engine simulates particles.
     * @return True when particles run.
     */
    [[nodiscard]] virtual bool plays_particles() const;
    /**
     * @brief Tells whether the app asks the loop to exit.
     * @return True to exit.
     */
    [[nodiscard]] virtual bool wants_exit() const;
};

} // namespace voxel
