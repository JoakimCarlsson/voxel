#include "core/allocation_counter.hpp"
#include "core/profiler.hpp"
#include "core/profiling.hpp"
#include "drivers/vulkan/renderer_vulkan.hpp"
#include "platform/process_memory.hpp"
#include "platform/sdl/desktop_sdl.hpp"
#include "platform/sdl/input_sdl.hpp"
#include "platform/sdl/ui_events_sdl.hpp"
#include "platform/sdl/window_sdl.hpp"
#include "renderer/ui_renderer_vulkan.hpp"
#include "renderer/voxel_renderer_vulkan.hpp"
#include "scene/render_frame.hpp"
#include "ui/imgui/ui_imgui.hpp"

#include <SDL3/SDL.h>
#include <algorithm>
#include <array>
#include <chrono>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <exception>
#include <filesystem>
#include <optional>
#include <stdexcept>
#include <string>
#include <string_view>
#include <voxel/asset_library.hpp>
#include <voxel/component_type.hpp>
#include <voxel/document_file.hpp>
#include <voxel/engine.hpp>
#include <voxel/image.hpp>
#include <voxel/scene_audio.hpp>
#include <voxel/scene_runtime.hpp>

namespace voxel {
namespace {

constexpr float max_delta_seconds = 0.25F;
constexpr float headless_step_seconds = 1.0F / 60.0F;

/**
 * @brief Tests for a request to quit.
 * @param event Event to test.
 * @return True for a quit or window close request.
 */
bool is_close_event(const SDL_Event& event) {
    return event.type == SDL_EVENT_QUIT ||
           event.type == SDL_EVENT_WINDOW_CLOSE_REQUESTED;
}

/**
 * @brief Tests for an event that changes the drawable size.
 * @param event Event to test.
 * @return True for a resize, pixel size change or restore.
 */
bool is_resize_event(const SDL_Event& event) {
    return event.type == SDL_EVENT_WINDOW_PIXEL_SIZE_CHANGED ||
           event.type == SDL_EVENT_WINDOW_RESIZED ||
           event.type == SDL_EVENT_WINDOW_RESTORED;
}

/**
 * @brief Tests for an event that stops the window being visible.
 * @param event Event to test.
 * @return True for minimize, hide or occlude.
 */
bool is_suspend_event(const SDL_Event& event) {
    return event.type == SDL_EVENT_WINDOW_MINIMIZED ||
           event.type == SDL_EVENT_WINDOW_HIDDEN ||
           event.type == SDL_EVENT_WINDOW_OCCLUDED;
}

/**
 * @brief Tests for an event that makes the window visible again.
 * @param event Event to test.
 * @return True for restore, show or expose.
 */
bool is_resume_event(const SDL_Event& event) {
    return event.type == SDL_EVENT_WINDOW_RESTORED ||
           event.type == SDL_EVENT_WINDOW_SHOWN ||
           event.type == SDL_EVENT_WINDOW_EXPOSED;
}

using Clock = std::chrono::steady_clock;

/**
 * @brief Measures the span between two time points.
 * @param from Start time.
 * @param to End time.
 * @return Seconds from start to end.
 */
[[nodiscard]] double seconds_between(Clock::time_point from,
                                     Clock::time_point to) noexcept {
    return std::chrono::duration<double>(to - from).count();
}

constexpr double bytes_per_megabyte = 1024.0 * 1024.0;

/** Per-frame values the counters need that the scene does not hold. */
struct FrameCounts {
    std::size_t queued_entities{};
    std::size_t recent_changes{};
    std::uint32_t physics_steps{};
    const ui::DrawData* ui_draw{};
};

/**
 * @brief Counts a control and all its descendants.
 * @param control Subtree root.
 * @return Number of controls in the subtree.
 */
[[nodiscard]] std::size_t count_controls(const ui::Control& control) {
    std::size_t count = 1;
    for (const std::unique_ptr<ui::Control>& child : control.children()) {
        count += count_controls(*child);
    }
    return count;
}

/**
 * @brief Records audio statistics as profile counters.
 * @param scene Scene whose audio world is read.
 */
void record_audio_counters(Scene& scene) {
    const AudioStats& audio = scene.audio().stats();
    profile_counter("audio/sources", static_cast<double>(audio.sources));
    profile_counter("audio/voices", static_cast<double>(audio.voices));
    profile_counter("audio/audible voices",
                    static_cast<double>(audio.audible_voices));
    profile_counter("audio/virtual voices",
                    static_cast<double>(audio.virtual_voices));
    profile_counter("audio/stolen voices",
                    static_cast<double>(audio.stolen_voices));
    profile_counter("audio/obstruction queries",
                    static_cast<double>(audio.obstruction_queries));
}

/**
 * @brief Records animation player counts as profile counters.
 * @param scene Scene whose animation world is read.
 */
void record_animation_counters(Scene& scene) {
    AnimationWorld& animations = scene.animations();
    const std::span<const AnimationPlayerHandle> players = animations.players();
    const auto playing = std::ranges::count_if(
        players, [&animations](AnimationPlayerHandle handle) {
            return animations.player(handle).playing();
        });
    profile_counter("animation/players", static_cast<double>(players.size()));
    profile_counter("animation/playing", static_cast<double>(playing));
}

/**
 * @brief Records particle statistics as profile counters.
 * @param scene Scene whose particle world is read.
 */
void record_particle_counters(Scene& scene) {
    const ParticleStats& particles = scene.particles().stats();
    profile_counter("particles/emitters",
                    static_cast<double>(particles.emitters));
    profile_counter("particles/alive", static_cast<double>(particles.alive));
    profile_counter("particles/collisions",
                    static_cast<double>(particles.collisions));
}

/**
 * @brief Records control and draw statistics as profile counters.
 * @param scene Scene whose control tree is counted.
 * @param draw Draw data of the frame, or null to skip draw counters.
 */
void record_ui_counters(Scene& scene, const ui::DrawData* draw) {
    profile_counter("ui/controls",
                    static_cast<double>(count_controls(scene.ui().root())));
    if (draw != nullptr) {
        profile_counter("ui/draw commands",
                        static_cast<double>(draw->commands.size()));
        profile_counter("ui/vertices",
                        static_cast<double>(draw->vertices.size()));
    }
}

/**
 * @brief Records resident memory and allocation deltas as profile counters.
 * @param previous Allocation totals at the last call; updated to the current
 * totals.
 */
void record_memory_counters(AllocationTotals& previous) {
    const std::uint64_t resident = resident_memory_bytes();
    if (resident != 0) {
        profile_counter("memory/resident MB",
                        static_cast<double>(resident) / bytes_per_megabyte);
    }
    if (!counting_allocations()) {
        return;
    }
    const AllocationTotals totals = allocation_totals();
    profile_counter(
        "memory/allocations",
        static_cast<double>(totals.allocations - previous.allocations));
    profile_counter("memory/allocated MB",
                    static_cast<double>(totals.bytes - previous.bytes) /
                        bytes_per_megabyte);
    previous = totals;
}

/**
 * @brief Records every per-frame profile counter when a profile is recording.
 * @param scene Scene the counters describe.
 * @param frame Render frame built for this frame.
 * @param counts Queued destroys, recent changes, physics steps and UI draw
 * data.
 * @param allocations Allocation totals at the last call; updated even when not
 * recording.
 */
void record_frame_counters(Scene& scene, const RenderFrame& frame,
                           const FrameCounts& counts,
                           AllocationTotals& allocations) {
    if (!profiling()) {
        allocations = allocation_totals();
        return;
    }
    VOXEL_PROFILE_ZONE("counters");
    record_audio_counters(scene);
    record_animation_counters(scene);
    record_particle_counters(scene);
    record_ui_counters(scene, counts.ui_draw);
    record_memory_counters(allocations);
    double voxel_cells = 0.0;
    for (const RenderGrid& entry : frame.grids) {
        if (entry.grid != nullptr) {
            const GridDims dims = entry.grid->dims();
            voxel_cells += static_cast<double>(dims.x) * dims.y * dims.z;
        }
    }
    const auto inactive =
        std::ranges::count_if(scene.entities(), [&scene](EntityHandle entity) {
            return !scene.is_entity_active_in_hierarchy(entity);
        });
    profile_counter("scene/entities",
                    static_cast<double>(scene.entities().size()));
    profile_counter("scene/inactive entities", static_cast<double>(inactive));
    profile_counter("scene/groups",
                    static_cast<double>(scene.group_names().size()));
    profile_counter("scene/queued destroys",
                    static_cast<double>(counts.queued_entities));
    profile_counter("scene/changes",
                    static_cast<double>(counts.recent_changes));
    profile_counter("render/grids", static_cast<double>(frame.grids.size()));
    profile_counter("render/lights", static_cast<double>(frame.lights.size()));
    profile_counter("render/voxel cells", voxel_cells);
    profile_counter("render/pixels", static_cast<double>(frame.extent.width) *
                                         frame.extent.height);
    const PhysicsStats& physics = scene.physics().stats();
    profile_counter("physics/steps", counts.physics_steps);
    profile_counter("physics/awake bodies", physics.awake_bodies);
    profile_counter("physics/sleeping bodies", physics.sleeping_bodies);
    profile_counter("physics/inactive bodies", physics.inactive_bodies);
    profile_counter("physics/static bodies", physics.static_bodies);
    profile_counter("physics/broad phase pairs", physics.broad_phase_pairs);
    profile_counter("physics/contacts", physics.touching_contacts);
    profile_counter("physics/contact points", physics.contact_points);
    profile_counter("physics/islands", physics.islands);
    profile_counter("physics/contact colors", physics.contact_colors);
    profile_counter("physics/overflow contacts", physics.overflow_contacts);
    const TransformStats& transforms = scene.transform_stats();
    profile_counter("transforms/dirty", static_cast<double>(transforms.dirty));
    profile_counter("transforms/invalidated",
                    static_cast<double>(transforms.invalidated));
    profile_counter("transforms/resolved",
                    static_cast<double>(transforms.resolved));
    profile_counter("transforms/synchronized",
                    static_cast<double>(transforms.synchronized));
    profile_counter("transforms/interpolated",
                    static_cast<double>(transforms.interpolated));
}

/** Owns an optional frame profiler and binds it as the active one. */
class ProfilerSession final {
  public:
    /**
     * @brief Starts a capture when a path is given.
     * @param output Capture path; empty disables profiling.
     */
    explicit ProfilerSession(const std::filesystem::path& output) {
        if (!output.empty()) {
            profiler_.emplace(output);
            set_active_profiler(&*profiler_);
        }
    }
    /** @brief Unbinds the active profiler. */
    ~ProfilerSession() {
        set_active_profiler(nullptr);
    }

    ProfilerSession(const ProfilerSession&) = delete;
    ProfilerSession& operator=(const ProfilerSession&) = delete;
    ProfilerSession(ProfilerSession&&) = delete;
    ProfilerSession& operator=(ProfilerSession&&) = delete;

    /** @brief Opens the startup frame when profiling. */
    void begin_startup() {
        if (profiler_.has_value()) {
            profiler_->begin_startup();
        }
    }
    /**
     * @brief Opens a frame when profiling.
     * @param index Frame number.
     * @param warmup_frames Frames below this index are flagged as warmup.
     */
    void begin_frame(std::uint64_t index, std::uint64_t warmup_frames) {
        if (profiler_.has_value()) {
            profiler_->begin_frame(index, index < warmup_frames);
        }
    }
    /** @brief Closes the open frame when profiling. */
    void end_frame() {
        if (profiler_.has_value()) {
            profiler_->end_frame();
        }
    }
    /**
     * @brief Collects pending GPU results and closes the capture when
     * profiling.
     * @param renderer Renderer holding the outstanding GPU profile data.
     */
    void finish(RendererVulkan& renderer) {
        if (profiler_.has_value()) {
            renderer.finish_profile();
            profiler_->finish();
        }
    }

  private:
    std::optional<FrameProfiler> profiler_;
};

} // namespace

int run(App& app) {
    return run(app, WindowConfig{});
}

/**
 * @brief Finds the value following a flag.
 * @param arguments Command line, whose first entry is the program name.
 * @param name Flag to look for.
 * @return The next argument, or empty when the flag is absent or last.
 */
[[nodiscard]] std::string_view argument(std::span<char* const> arguments,
                                        std::string_view name) {
    for (std::size_t index = 1; index + 1 < arguments.size(); ++index) {
        if (std::string_view{arguments[index]} == name) {
            return arguments[index + 1];
        }
    }
    return {};
}

/**
 * @brief Tests whether a flag is present.
 * @param arguments Command line, whose first entry is the program name.
 * @param name Flag to look for.
 * @return True when any argument equals the flag.
 */
[[nodiscard]] bool has_argument(std::span<char* const> arguments,
                                std::string_view name) {
    for (std::size_t index = 1; index < arguments.size(); ++index) {
        if (std::string_view{arguments[index]} == name) {
            return true;
        }
    }
    return false;
}

/**
 * @brief Reads an unsigned decimal value following a flag.
 * @param arguments Command line, whose first entry is the program name.
 * @param name Flag to look for.
 * @param fallback Value returned when the flag has no value.
 * @return The parsed value, or the fallback.
 */
[[nodiscard]] std::uint64_t number(std::span<char* const> arguments,
                                   std::string_view name,
                                   std::uint64_t fallback) {
    const std::string_view text = argument(arguments, name);
    if (text.empty()) {
        return fallback;
    }
    return std::strtoull(std::string{text}.c_str(), nullptr, 10);
}

RunOptions parse_run_options(int argc, char** argv) {
    const std::span<char* const> arguments{argv,
                                           static_cast<std::size_t>(argc)};
    RunOptions options;
    options.project_root = argument(arguments, "--project");
    options.startup_scene = argument(arguments, "--scene");
    options.screenshot = argument(arguments, "--screenshot");
    options.screenshot_frame = number(arguments, "--after", 0);
    options.max_frames = number(arguments, "--frames", 0);
    options.profile = argument(arguments, "--profile");
    options.profile_warmup = number(arguments, "--profile-warmup", 0);
    options.headless = has_argument(arguments, "--headless");
    options.vsync = !has_argument(arguments, "--no-vsync");
    options.fixed_frame_time = has_argument(arguments, "--fixed-frame-time");
    options.window.embed_handle =
        static_cast<std::uintptr_t>(number(arguments, "--wid", 0));
    options.window.width = static_cast<int>(number(arguments, "--width", 1280));
    options.window.height =
        static_cast<int>(number(arguments, "--height", 720));
    return options;
}

int run(App& app, const WindowConfig& window) {
    RunOptions options;
    options.window = window;
    return run(app, options);
}

int run(App& app, const RunOptions& options) {
    const WindowConfig& window_config = options.window;
    try {
        VOXEL_PROFILE_THREAD_NAME("main");
        ProfilerSession profiler{options.profile};
        profiler.begin_startup();
        const bool headless = options.headless;
        std::optional<WindowSdl> window;
        std::optional<RendererVulkan> renderer;
        std::optional<UiImgui> ui;
        ui::FontAtlas ui_font;
        {
            VOXEL_PROFILE_ZONE("font");
            if (const std::filesystem::path face = ui::find_system_font();
                !face.empty()) {
                static_cast<void>(ui_font.load(face));
            }
        }
        std::optional<UiRendererVulkan> ui_renderer;
        std::optional<UiCanvasVulkan> ui_canvas;
        if (headless) {
            VOXEL_PROFILE_ZONE("renderer");
            renderer.emplace(static_cast<std::uint32_t>(window_config.width),
                             static_cast<std::uint32_t>(window_config.height));
        } else {
            {
                VOXEL_PROFILE_ZONE("window");
                window.emplace(window_config);
            }
            VOXEL_PROFILE_ZONE("renderer");
            renderer.emplace(window->native_handle());
            renderer->set_vsync(options.vsync);
        }
        std::optional<VoxelRendererVulkan> voxel_renderer_storage;
        {
            VOXEL_PROFILE_ZONE("voxel pipelines");
            voxel_renderer_storage.emplace(renderer->interop());
        }
        VoxelRendererVulkan& voxel_renderer = *voxel_renderer_storage;
        if (!headless) {
            VOXEL_PROFILE_ZONE("user interface");
            ui.emplace(window->native_handle(), renderer->interop());
            ui_renderer.emplace(renderer->interop());
            ui_canvas.emplace(ui_font, *ui_renderer);
            bind_desktop_window(window->native_handle());
            app.configure_ui();
        }

        InputMap input_map;
        app.configure_input(input_map);
        Input input{input_map};
        Scene scene;
        ui::Ui& ui_system = scene.ui();
        if (ui_canvas.has_value()) {
            ui_system.set_canvas(&*ui_canvas);
        }
        AssetLibrary assets = [&options] {
            VOXEL_PROFILE_ZONE("asset library");
            return AssetLibrary{options.project_root.empty()
                                    ? std::filesystem::current_path()
                                    : options.project_root};
        }();
        const bool audible = app.plays_audio();
        if (!headless && audible) {
            VOXEL_PROFILE_ZONE("audio device");
            AudioWorldConfig audio_config;
            audio_config.backend = AudioBackendKind::Device;
            scene.configure_audio(audio_config);
            if (scene.audio().backend() != AudioBackendKind::Device) {
                std::fprintf(stderr, "voxel: audio is silent: %s\n",
                             scene.audio().diagnostic().c_str());
            }
        }
        if (!audible) {
            scene.audio().set_suspended(true);
        }
        SceneRuntime runtime{scene, assets, component_registry()};
        runtime.set_animating(app.plays_animation());
        runtime.set_playing_particles(app.plays_particles());
        const AppContext context{scene, runtime, assets, ui_system};
        if (!options.startup_scene.empty()) {
            VOXEL_PROFILE_ZONE("startup scene");
            SceneAsset startup = [&assets, &options] {
                VOXEL_PROFILE_ZONE("read scene");
                return load_scene(assets.root() / options.startup_scene);
            }();
            {
                VOXEL_PROFILE_ZONE("realize scene");
                runtime.load(startup);
            }
            if (!runtime.error().empty()) {
                throw std::runtime_error{runtime.error()};
            }
        }
        {
            VOXEL_PROFILE_ZONE("game start");
            app.start(context);
        }
        profiler.end_frame();

        const Clock::time_point start = Clock::now();
        Clock::time_point previous = start;
        std::uint64_t frame_index = 0;
        bool running = true;
        bool suspended = false;

        float physics_accumulator = 0.0F;
        AllocationTotals allocations = allocation_totals();
        MouseMode applied_mouse_mode = MouseMode::Visible;
        bool text_input_enabled = false;
        auto handle_event = [&](const SDL_Event& event) {
            ui->process_event(event);
            const bool imgui_owns_mouse = ui->wants_mouse();
            const bool imgui_owns_keyboard = ui->wants_keyboard();
            if (!imgui_owns_mouse && !imgui_owns_keyboard) {
                if (ui::Event translated;
                    translate_ui_event(event, translated)) {
                    ui_system.push_event(std::move(translated));
                }
            }
            const bool ui_owns_mouse =
                (imgui_owns_mouse || ui_system.wants_mouse()) &&
                input.mouse_mode() == MouseMode::Visible;
            InputAccess::process_event(input, event, ui_owns_mouse,
                                       imgui_owns_keyboard ||
                                           ui_system.wants_keyboard());
            if (is_close_event(event)) {
                running = false;
            } else if (is_resize_event(event)) {
                renderer->request_resize();
            }
            if (is_suspend_event(event)) {
                suspended = true;
            } else if (is_resume_event(event)) {
                suspended = false;
            }
            if (event.type == SDL_EVENT_DROP_FILE &&
                event.drop.data != nullptr) {
                app.file_dropped(
                    FileDrop{std::filesystem::path{event.drop.data},
                             Vec2{event.drop.x, event.drop.y}});
            }
        };

        while (running) {
            profiler.begin_frame(frame_index, options.profile_warmup);
            InputAccess::begin_frame(input);
            SDL_Event event{};
            if (!headless) {
                VOXEL_PROFILE_ZONE("events");
                while (window->poll_event(event)) {
                    handle_event(event);
                }
                pump_file_dialogs();
            }

            if (!running) {
                break;
            }

            int pixel_width = window_config.width;
            int pixel_height = window_config.height;
            if (!headless) {
                if (!window->drawable_size(pixel_width, pixel_height)) {
                    throw std::runtime_error{SDL_GetError()};
                }

                if (suspended || pixel_width == 0 || pixel_height == 0) {
                    if (window->wait_event(event, 100)) {
                        handle_event(event);
                    }
                    continue;
                }

                int window_width{};
                int window_height{};
                if (!window->size(window_width, window_height)) {
                    throw std::runtime_error{SDL_GetError()};
                }
                InputAccess::set_viewport_size(
                    input, Vec2{static_cast<float>(window_width),
                                static_cast<float>(window_height)});
                ui_system.set_viewport_size(
                    Vec2{static_cast<float>(window_width),
                         static_cast<float>(window_height)});

                if (input.mouse_mode() != applied_mouse_mode) {
                    applied_mouse_mode = input.mouse_mode();
                    static_cast<void>(
                        window->set_mouse_mode(applied_mouse_mode));
                }
            } else {
                InputAccess::set_viewport_size(
                    input, Vec2{static_cast<float>(pixel_width),
                                static_cast<float>(pixel_height)});
                ui_system.set_viewport_size(
                    Vec2{static_cast<float>(pixel_width),
                         static_cast<float>(pixel_height)});
            }
            ui_system.process_events();
            if (!headless && ui_system.wants_keyboard() != text_input_enabled) {
                text_input_enabled = ui_system.wants_keyboard();
                window->set_text_input(text_input_enabled);
            }

            int render_width = pixel_width;
            int render_height = pixel_height;
            if (!headless) {
                const DisplaySize requested = render_resolution();
                if (requested.width > 0 && requested.height > 0) {
                    render_width = requested.width;
                    render_height = requested.height;
                }
            }

            const Clock::time_point now = Clock::now();
            FrameInfo info{};
            if (headless || options.fixed_frame_time) {
                info.delta_seconds = headless_step_seconds;
                info.elapsed_seconds =
                    static_cast<double>(frame_index) * headless_step_seconds;
            } else {
                info.elapsed_seconds = seconds_between(start, now);
                info.delta_seconds =
                    std::min(static_cast<float>(seconds_between(previous, now)),
                             max_delta_seconds);
            }
            info.frame_index = frame_index++;
            info.aspect_ratio = static_cast<float>(render_width) /
                                static_cast<float>(render_height);
            previous = now;

            float physics_alpha = 1.0F;
            {
                VOXEL_PROFILE_ZONE("physics");
                PhysicsWorld& physics = scene.physics();
                PhysicsDebug& debug = physics.debug();
                const PhysicsSettings& settings = physics.settings();
                const float step = settings.fixed_step_seconds;
                const bool simulating = app.simulates_physics();
                std::uint32_t steps = 0;
                if (!simulating) {
                    physics_accumulator = 0.0F;
                } else if (debug.paused) {
                    physics_accumulator = 0.0F;
                    steps = std::min(debug.single_steps,
                                     settings.max_steps_per_frame);
                    debug.single_steps -= steps;
                } else {
                    physics_accumulator += info.delta_seconds;
                    const auto pending = static_cast<std::uint32_t>(
                        std::floor(physics_accumulator / step));
                    steps = std::min(pending, settings.max_steps_per_frame);
                    physics_accumulator = std::min(
                        physics_accumulator - static_cast<float>(steps) * step,
                        step);
                }
                for (std::uint32_t i = 0; i < steps; ++i) {
                    VOXEL_PROFILE_ZONE("fixed step");
                    FixedFrameInfo fixed{};
                    fixed.elapsed_seconds = info.elapsed_seconds;
                    fixed.step_seconds = step;
                    fixed.step_index = physics.step_index();
                    InputAccess::begin_step(input);
                    {
                        VOXEL_PROFILE_ZONE("game fixed update");
                        app.fixed_update(context, fixed);
                    }
                    runtime.fixed_update(fixed);
                    InputAccess::end_step(input);
                    {
                        VOXEL_PROFILE_ZONE("physics step");
                        scene.step_physics();
                    }
                    {
                        VOXEL_PROFILE_ZONE("physics events");
                        runtime.after_physics_step();
                    }
                }
                info.physics_steps = steps;
                physics_alpha =
                    (!simulating || debug.paused)
                        ? 1.0F
                        : std::clamp(physics_accumulator / step, 0.0F, 1.0F);
            }

            if (!headless) {
                VOXEL_PROFILE_ZONE("ui begin");
                ui->begin_frame();
            }

            info.physics_alpha = physics_alpha;
            {
                VOXEL_PROFILE_ZONE("update");
                {
                    VOXEL_PROFILE_ZONE("game update");
                    app.update(context, info);
                }
                runtime.update(info);
                {
                    VOXEL_PROFILE_ZONE("ui layout");
                    scene.resolve_ui_hierarchy();
                    ui_system.update();
                }
            }

            if (!headless) {
                VOXEL_PROFILE_ZONE("ui");
                ui_canvas->begin(ui_system.viewport_rect());
                ui_system.draw();
                ui->end_frame();
            }

            FrameCounts counts{};
            counts.queued_entities = scene.queued_destroy_entities().size();
            counts.recent_changes = scene.changes().size();
            counts.physics_steps = info.physics_steps;
            {
                VOXEL_PROFILE_ZONE("structural boundary");
                runtime.structural_boundary();
            }
            scene.resolve_transforms();
            scene.apply_transform_interpolation(physics_alpha);
            if (audible) {
                VOXEL_PROFILE_ZONE("audio");
                submit_scene_audio(scene, info.delta_seconds);
            }

            const RenderFrame frame = [&scene, &info, render_width,
                                       render_height] {
                VOXEL_PROFILE_ZONE("build render frame");
                RenderFrame built = build_render_frame(
                    scene, Extent{static_cast<std::uint32_t>(render_width),
                                  static_cast<std::uint32_t>(render_height)});
                built.delta_seconds = info.delta_seconds;
                return built;
            }();
            const Color background = frame.environment.background;
            counts.ui_draw =
                ui_canvas.has_value() ? &ui_canvas->data() : nullptr;
            record_frame_counters(scene, frame, counts, allocations);

            FramePasses passes{};
            passes.record_offscreen =
                [&voxel_renderer, &frame](const OffscreenContext& context) {
                    voxel_renderer.record_offscreen(context, frame);
                };
            passes.record_scene =
                [&voxel_renderer](const RecordContext& context) {
                    voxel_renderer.record_composite(context);
                };
            if (!headless) {
                const vk::Extent2D overlay_extent{
                    static_cast<std::uint32_t>(pixel_width),
                    static_cast<std::uint32_t>(pixel_height)};
                passes.record_overlay =
                    [&ui, &ui_renderer, &ui_canvas, &ui_font,
                     overlay_extent](vk::CommandBuffer command_buffer) {
                        ui_renderer->record(command_buffer, overlay_extent,
                                            ui_canvas->data(), ui_font);
                        ui->record(command_buffer);
                    };
            }
            const bool wants_capture = !options.screenshot.empty() &&
                                       frame_index > options.screenshot_frame;
            if (wants_capture && !renderer->capture_pending()) {
                renderer->request_capture();
            }
            renderer->set_render_extent(
                vk::Extent2D{static_cast<std::uint32_t>(render_width),
                             static_cast<std::uint32_t>(render_height)});
            renderer->draw(
                pixel_width, pixel_height,
                std::array{background.r, background.g, background.b, 1.0F},
                passes);
            if (Image captured; renderer->take_capture(captured)) {
                VOXEL_PROFILE_ZONE("save screenshot");
                try {
                    save_png(captured, options.screenshot);
                    std::fprintf(stdout, "wrote %s (%ux%u)\n",
                                 options.screenshot.string().c_str(),
                                 captured.width, captured.height);
                    std::fflush(stdout);
                } catch (const std::exception& problem) {
                    std::fprintf(stderr, "%s\n", problem.what());
                }
                if (options.quit_after_screenshot) {
                    running = false;
                }
            }

            profiler.end_frame();
            VOXEL_PROFILE_FRAME_MARK;
            if (options.max_frames != 0 && frame_index >= options.max_frames) {
                running = false;
            }
            if (app.wants_exit()) {
                running = false;
            }
        }

        profiler.finish(*renderer);
        release_desktop_resources();
        return 0;
    } catch (const std::exception& error) {
        SDL_LogError(SDL_LOG_CATEGORY_APPLICATION, "%s", error.what());
        return 1;
    }
}

} // namespace voxel
