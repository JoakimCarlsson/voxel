#pragma once

#include "drivers/vulkan/renderer_vulkan.hpp"

#include <SDL3/SDL_events.h>

struct SDL_Window;

namespace voxel {

class App;
class FrameStats;
class Scene;

class UiImgui final {
  public:
    UiImgui(SDL_Window* window, const RendererVulkanInterop& renderer);
#ifdef VOXEL_IMGUI
    ~UiImgui();
#else
    ~UiImgui() = default;
#endif

    UiImgui(const UiImgui&) = delete;
    UiImgui& operator=(const UiImgui&) = delete;

    void process_event(const SDL_Event& event) const noexcept;
    [[nodiscard]] bool wants_mouse() const noexcept;
    [[nodiscard]] bool wants_keyboard() const noexcept;
    void begin_frame() const;
    void end_frame() const;
    void record(vk::CommandBuffer command_buffer) const;

    void draw_hud(const FrameStats& stats) const;

    void toggle_debug() noexcept;
    [[nodiscard]] bool debug_visible() const noexcept;
    void draw_debug(const FrameStats& stats, Scene& scene, App& app) const;

  private:
    vk::Device device_{};
    VmaAllocator_T* allocator_{};
    bool sdl_initialized_{};
    bool vulkan_initialized_{};
    bool debug_visible_{true};
};

} // namespace voxel
