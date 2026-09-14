#include "core/frame_stats.hpp"
#include "core/profiling.hpp"
#include "drivers/vulkan/renderer_vulkan.hpp"
#include "platform/sdl/desktop_sdl.hpp"
#include "platform/sdl/input_sdl.hpp"
#include "platform/sdl/window_sdl.hpp"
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
#include <span>
#include <stdexcept>
#include <string>
#include <string_view>
#include <voxel/asset_library.hpp>
#include <voxel/document_file.hpp>
#include <voxel/engine.hpp>
#include <voxel/game_schema.hpp>
#include <voxel/scene_runtime.hpp>

namespace voxel {
namespace {

constexpr float max_delta_seconds = 0.25F;

bool is_close_event(const SDL_Event& event) {
    return event.type == SDL_EVENT_QUIT ||
           event.type == SDL_EVENT_WINDOW_CLOSE_REQUESTED;
}

bool is_resize_event(const SDL_Event& event) {
    return event.type == SDL_EVENT_WINDOW_PIXEL_SIZE_CHANGED ||
           event.type == SDL_EVENT_WINDOW_RESIZED ||
           event.type == SDL_EVENT_WINDOW_RESTORED;
}

bool is_suspend_event(const SDL_Event& event) {
    return event.type == SDL_EVENT_WINDOW_MINIMIZED ||
           event.type == SDL_EVENT_WINDOW_HIDDEN ||
           event.type == SDL_EVENT_WINDOW_OCCLUDED;
}

bool is_debug_toggle_event(const SDL_Event& event) {
    return event.type == SDL_EVENT_KEY_DOWN && !event.key.repeat &&
           event.key.scancode == SDL_SCANCODE_F3;
}

bool is_resume_event(const SDL_Event& event) {
    return event.type == SDL_EVENT_WINDOW_RESTORED ||
           event.type == SDL_EVENT_WINDOW_SHOWN ||
           event.type == SDL_EVENT_WINDOW_EXPOSED;
}

using Clock = std::chrono::steady_clock;

[[nodiscard]] double seconds_between(Clock::time_point from,
                                     Clock::time_point to) noexcept {
    return std::chrono::duration<double>(to - from).count();
}

[[nodiscard]] float milliseconds_between(Clock::time_point from,
                                         Clock::time_point to) noexcept {
    return std::chrono::duration<float, std::milli>(to - from).count();
}

[[nodiscard]] SceneCounts count_scene(const RenderFrame& frame) noexcept {
    SceneCounts counts{};
    counts.grids = frame.grids.size();
    counts.lights = frame.lights.size();
    counts.width = frame.extent.width;
    counts.height = frame.extent.height;
    counts.has_camera = frame.camera.has_value();
    for (const RenderGrid& entry : frame.grids) {
        if (entry.grid != nullptr) {
            const GridDims dims = entry.grid->dims();
            counts.voxel_cells +=
                static_cast<std::uint64_t>(dims.x) * dims.y * dims.z;
        }
    }
    return counts;
}

} // namespace

int run(App& app) {
    return run(app, WindowConfig{});
}

int run(App& app, const WindowConfig& window) {
    RunOptions options;
    options.window = window;
    return run(app, options);
}

RunOptions parse_run_options(int argc, char** argv) {
    RunOptions options;
    const std::span<char*> values{argv, static_cast<std::size_t>(argc)};
    for (std::size_t index = 1; index + 1 < values.size(); ++index) {
        const std::string_view name{values[index]};
        if (name == "--project") {
            options.project_root = values[index + 1];
        } else if (name == "--scene") {
            options.startup_scene = values[index + 1];
        } else if (name == "--wid") {
            options.window.embed_handle =
                std::strtoull(values[index + 1], nullptr, 10);
        }
    }
    return options;
}

ToolingRequest run_tooling(int argc, char** argv) {
    const std::span<char*> values{argv, static_cast<std::size_t>(argc)};
    const std::string executable =
        values.empty() ? std::string{} : std::string{values.front()};
    const std::string identity =
        executable_identity(std::filesystem::path{executable});
    for (std::size_t index = 1; index < values.size(); ++index) {
        const std::string_view name{values[index]};
        if (name == "--voxel-identity") {
            std::fprintf(stdout, "protocol %u build %s fingerprint %s\n",
                         schema_protocol_version, identity.c_str(),
                         component_registry().fingerprint().c_str());
            return ToolingRequest{true, 0};
        }
        if (name != "--voxel-export-schema" || index + 1 >= values.size()) {
            continue;
        }
        try {
            save_game_schema(export_game_schema(component_registry(), identity),
                             std::filesystem::path{values[index + 1]});
        } catch (const std::exception& error) {
            std::fprintf(stderr, "%s\n", error.what());
            return ToolingRequest{true, 1};
        }
        return ToolingRequest{true, 0};
    }
    return ToolingRequest{};
}

int run(App& app, const RunOptions& options) {
    const WindowConfig& window_config = options.window;
    try {
        VOXEL_PROFILE_THREAD_NAME("main");
        WindowSdl window{window_config};
        RendererVulkan renderer{window.native_handle()};
        VoxelRendererVulkan voxel_renderer{renderer.interop()};
        UiImgui ui{window.native_handle(), renderer.interop()};
        bind_desktop_window(window.native_handle());
        app.configure_ui();

        InputMap input_map;
        app.configure_input(input_map);
        Input input{input_map};
        Scene scene;
        AssetLibrary assets{options.project_root.empty()
                                ? std::filesystem::current_path()
                                : options.project_root};
        SceneRuntime runtime{scene, assets, component_registry()};
        const AppContext context{scene, runtime, assets};
        if (!options.startup_scene.empty()) {
            runtime.load(load_scene(assets.root() / options.startup_scene));
            if (!runtime.error().empty()) {
                throw std::runtime_error{runtime.error()};
            }
        }
        app.start(context);

        const Clock::time_point start = Clock::now();
        Clock::time_point previous = start;
        std::uint64_t frame_index = 0;
        bool running = true;
        bool suspended = false;

        FrameStats stats;
        float physics_accumulator = 0.0F;
        MouseMode applied_mouse_mode = MouseMode::Visible;
        auto handle_event = [&](const SDL_Event& event) {
            ui.process_event(event);
            const bool ui_owns_mouse =
                ui.wants_mouse() && input.mouse_mode() == MouseMode::Visible;
            InputAccess::process_event(input, event, ui_owns_mouse,
                                       ui.wants_keyboard());
            if (is_close_event(event)) {
                running = false;
            } else if (is_resize_event(event)) {
                renderer.request_resize();
            }
            if (is_suspend_event(event)) {
                suspended = true;
            } else if (is_resume_event(event)) {
                suspended = false;
            }
            if (is_debug_toggle_event(event)) {
                ui.toggle_debug();
            }
            if (event.type == SDL_EVENT_DROP_FILE &&
                event.drop.data != nullptr) {
                app.file_dropped(
                    FileDrop{std::filesystem::path{event.drop.data},
                             Vec2{event.drop.x, event.drop.y}});
            }
        };

        while (running) {
            VOXEL_PROFILE_ZONE("frame");
            const Clock::time_point frame_begin = Clock::now();
            InputAccess::begin_frame(input);
            SDL_Event event{};
            {
                VOXEL_PROFILE_ZONE("events");
                while (window.poll_event(event)) {
                    handle_event(event);
                }
            }
            pump_file_dialogs();
            const Clock::time_point events_end = Clock::now();

            if (!running) {
                break;
            }

            int pixel_width{};
            int pixel_height{};
            if (!window.drawable_size(pixel_width, pixel_height)) {
                throw std::runtime_error{SDL_GetError()};
            }

            if (suspended || pixel_width == 0 || pixel_height == 0) {
                if (window.wait_event(event, 100)) {
                    handle_event(event);
                }
                continue;
            }

            int window_width{};
            int window_height{};
            if (!window.size(window_width, window_height)) {
                throw std::runtime_error{SDL_GetError()};
            }
            InputAccess::set_viewport_size(
                input, Vec2{static_cast<float>(window_width),
                            static_cast<float>(window_height)});

            if (input.mouse_mode() != applied_mouse_mode) {
                applied_mouse_mode = input.mouse_mode();
                static_cast<void>(window.set_mouse_mode(applied_mouse_mode));
            }

            const Clock::time_point now = Clock::now();
            FrameInfo info{};
            info.elapsed_seconds = seconds_between(start, now);
            info.delta_seconds =
                std::min(static_cast<float>(seconds_between(previous, now)),
                         max_delta_seconds);
            info.frame_index = frame_index++;
            info.aspect_ratio = static_cast<float>(pixel_width) /
                                static_cast<float>(pixel_height);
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
                    FixedFrameInfo fixed{};
                    fixed.elapsed_seconds = info.elapsed_seconds;
                    fixed.step_seconds = step;
                    fixed.step_index = physics.step_index();
                    InputAccess::begin_step(input);
                    app.fixed_update(context, fixed);
                    runtime.fixed_update(fixed);
                    InputAccess::end_step(input);
                    scene.step_physics();
                    runtime.after_physics_step();
                }
                info.physics_steps = steps;
                physics_alpha =
                    (!simulating || debug.paused)
                        ? 1.0F
                        : std::clamp(physics_accumulator / step, 0.0F, 1.0F);
            }
            const Clock::time_point physics_end = Clock::now();

            {
                VOXEL_PROFILE_ZONE("ui begin");
                ui.begin_frame();
            }
            const Clock::time_point ui_begin_end = Clock::now();

            info.physics_alpha = physics_alpha;
            {
                VOXEL_PROFILE_ZONE("update");
                app.update(context, info);
                runtime.update(info);
            }
            const Clock::time_point update_end = Clock::now();

            {
                VOXEL_PROFILE_ZONE("ui");
                if (app.has_engine_hud()) {
                    ui.draw_hud(stats);
                }
                if (app.has_engine_debug_panel()) {
                    ui.draw_debug(stats, scene, app);
                }
                ui.end_frame();
            }
            const Clock::time_point ui_end = Clock::now();

            const std::size_t queued_entities =
                scene.queued_destroy_entities().size();
            const std::size_t recent_changes = scene.changes().size();
            runtime.structural_boundary();
            scene.resolve_transforms();
            scene.apply_transform_interpolation(physics_alpha);

            const RenderFrame frame = build_render_frame(
                scene, Extent{static_cast<std::uint32_t>(pixel_width),
                              static_cast<std::uint32_t>(pixel_height)});
            const Color background = frame.environment.background;
            SceneCounts counts = count_scene(frame);
            counts.entities = scene.entities().size();
            counts.inactive_entities =
                static_cast<std::size_t>(std::ranges::count_if(
                    scene.entities(), [&scene](EntityHandle entity) {
                        return !scene.is_entity_active_in_hierarchy(entity);
                    }));
            counts.groups = scene.group_names().size();
            counts.queued_entities = queued_entities;
            counts.recent_changes = recent_changes;
            counts.physics_steps = info.physics_steps;
            counts.awake_bodies = scene.physics().stats().awake_bodies;
            counts.sleeping_bodies = scene.physics().stats().sleeping_bodies;
            counts.inactive_bodies = scene.physics().stats().inactive_bodies;
            counts.contacts = scene.physics().stats().touching_contacts;
            const TransformStats& transforms = scene.transform_stats();
            counts.dirty_transforms = transforms.dirty;
            counts.invalidated_transforms = transforms.invalidated;
            counts.resolved_transforms = transforms.resolved;
            counts.synchronized_transforms = transforms.synchronized;
            counts.interpolated_bodies = transforms.interpolated;
            counts.interpolation = scene.transform_interpolation();
            stats.set_scene_counts(counts);
            const Clock::time_point build_end = Clock::now();

            FramePasses passes{};
            passes.record_offscreen =
                [&voxel_renderer, &frame](const OffscreenContext& context) {
                    voxel_renderer.record_offscreen(context, frame);
                };
            passes.record_scene =
                [&voxel_renderer](const RecordContext& context) {
                    voxel_renderer.record_composite(context);
                };
            passes.record_overlay = [&ui](vk::CommandBuffer command_buffer) {
                ui.record(command_buffer);
            };
            const DrawTimings draw_timings = renderer.draw(
                pixel_width, pixel_height,
                std::array{background.r, background.g, background.b, 1.0F},
                passes);

            const Clock::time_point frame_end = Clock::now();
            FrameSample sample{};
            sample.frame_ms = milliseconds_between(frame_begin, frame_end);
            sample.events_ms = milliseconds_between(frame_begin, events_end);
            sample.physics_ms = milliseconds_between(events_end, physics_end);
            sample.update_ms = milliseconds_between(ui_begin_end, update_end);
            sample.ui_ms = milliseconds_between(physics_end, ui_begin_end) +
                           milliseconds_between(update_end, ui_end);
            sample.build_ms = milliseconds_between(ui_end, build_end);
            sample.wait_ms = draw_timings.wait_ms;
            sample.record_ms = draw_timings.record_ms;
            sample.submit_ms = draw_timings.submit_ms;
            stats.push(sample);
            VOXEL_PROFILE_PLOT("frame ms", sample.frame_ms);
            VOXEL_PROFILE_PLOT("physics ms", sample.physics_ms);
            VOXEL_PROFILE_PLOT("update ms", sample.update_ms);
            VOXEL_PROFILE_PLOT("record ms", sample.record_ms);
            VOXEL_PROFILE_PLOT("present wait ms", sample.wait_ms);
            VOXEL_PROFILE_FRAME_MARK;
        }

        release_desktop_resources();
        return 0;
    } catch (const std::exception& error) {
        SDL_LogError(SDL_LOG_CATEGORY_APPLICATION, "%s", error.what());
        return 1;
    }
}

} // namespace voxel
