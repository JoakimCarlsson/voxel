#include "core/profiling.hpp"
#include "drivers/vulkan/renderer_vulkan.hpp"
#include "platform/sdl/window_sdl.hpp"
#include "renderer/voxel_renderer_vulkan.hpp"
#include "scene/render_frame.hpp"
#include "ui/imgui/ui_imgui.hpp"

#include <SDL3/SDL.h>
#include <algorithm>
#include <array>
#include <chrono>
#include <exception>
#include <stdexcept>
#include <voxel/engine.hpp>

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

} // namespace

int run(App& app) {
    return run(app, WindowConfig{});
}

int run(App& app, const WindowConfig& window_config) {
    try {
        VOXEL_PROFILE_THREAD_NAME("main");
        WindowSdl window{window_config};
        RendererVulkan renderer{window.native_handle()};
        VoxelRendererVulkan voxel_renderer{renderer.interop()};
        UiImgui ui{window.native_handle(), renderer.interop()};

        Scene scene;
        app.start(scene);

        const Clock::time_point start = Clock::now();
        Clock::time_point previous = start;
        std::uint64_t frame_index = 0;
        bool running = true;
        bool suspended = false;

        while (running) {
            VOXEL_PROFILE_ZONE("frame");
            SDL_Event event{};
            while (window.poll_event(event)) {
                ui.process_event(event);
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
            }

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
                    ui.process_event(event);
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
                }
                continue;
            }

            const Clock::time_point now = Clock::now();
            FrameInfo info{};
            info.elapsed_seconds = seconds_between(start, now);
            info.delta_seconds =
                std::min(static_cast<float>(seconds_between(previous, now)),
                         max_delta_seconds);
            info.frame_index = frame_index++;
            previous = now;

            app.update(scene, info);

            const RenderFrame frame = build_render_frame(
                scene, Extent{static_cast<std::uint32_t>(pixel_width),
                              static_cast<std::uint32_t>(pixel_height)});
            const Color background = frame.environment.background;

            ui.begin_frame();
            ui.end_frame();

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
            renderer.draw(
                pixel_width, pixel_height,
                std::array{background.r, background.g, background.b, 1.0F},
                passes);
            VOXEL_PROFILE_FRAME_MARK;
        }

        return 0;
    } catch (const std::exception& error) {
        SDL_LogError(SDL_LOG_CATEGORY_APPLICATION, "%s", error.what());
        return 1;
    }
}

} // namespace voxel
