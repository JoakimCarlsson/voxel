#pragma once

#include "drivers/vulkan/renderer_vulkan.hpp"

#include <SDL3/SDL_events.h>
#include <vector>
#include <voxel/handle.hpp>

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
    float spawn_origin_{3.2F};
    int spawn_count_{10};
    std::vector<RigidBodyHandle> spawned_;
};

} // namespace voxel
