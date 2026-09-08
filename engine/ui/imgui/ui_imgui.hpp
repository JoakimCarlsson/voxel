#pragma once

#include "drivers/vulkan/renderer_vulkan.hpp"

#include <SDL3/SDL_events.h>

struct SDL_Window;

namespace voxel {

class FrameStats;
class Scene;

class UiImgui final {
  public:
    UiImgui(SDL_Window* window, const RendererVulkanInterop& renderer);
    ~UiImgui();

    UiImgui(const UiImgui&) = delete;
    UiImgui& operator=(const UiImgui&) = delete;

    void process_event(const SDL_Event& event) const noexcept;
    [[nodiscard]] bool wants_mouse() const noexcept;
    [[nodiscard]] bool wants_keyboard() const noexcept;
    void begin_frame() const;
    void end_frame() const;
    void record(vk::CommandBuffer command_buffer) const;

    void toggle_stats() noexcept;
    [[nodiscard]] bool stats_visible() const noexcept;
    void draw_stats(const FrameStats& stats) const;

    void toggle_physics() noexcept;
    [[nodiscard]] bool physics_visible() const noexcept;
    void draw_physics(Scene& scene);

  private:
    vk::Device device_{};
    bool sdl_initialized_{};
    bool vulkan_initialized_{};
    bool stats_visible_{true};
    bool physics_visible_{true};
    float spawn_half_extent_{0.15F};
    float spawn_height_{4.0F};
    float spawn_origin_{};
    int spawn_count_{10};
    int spawn_band_{5};
};

} // namespace voxel
