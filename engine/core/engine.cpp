#include "core/profiling.hpp"
#include "drivers/vulkan/renderer_vulkan.hpp"
#include "platform/sdl/window_sdl.hpp"
#include "ui/imgui/ui_imgui.hpp"

#include <SDL3/SDL.h>
#include <exception>
#include <stdexcept>
#include <voxel/engine.hpp>

namespace voxel {
namespace {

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

} // namespace

int run() {
    try {
        VOXEL_PROFILE_THREAD_NAME("main");
        WindowSdl window;
        RendererVulkan renderer{window.native_handle()};
        UiImgui ui{window.native_handle(), renderer.interop()};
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

            ui.begin_frame();
            ui.end_frame();

            renderer.draw(pixel_width, pixel_height,
                          [&ui](vk::CommandBuffer command_buffer) {
                              ui.record(command_buffer);
                          });
            VOXEL_PROFILE_FRAME_MARK;
        }

        return 0;
    } catch (const std::exception& error) {
        SDL_LogError(SDL_LOG_CATEGORY_APPLICATION, "%s", error.what());
        return 1;
    }
}

} // namespace voxel
