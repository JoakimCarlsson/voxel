#pragma once

#include "drivers/vulkan/renderer_vulkan.hpp"

#include <SDL3/SDL_events.h>

struct SDL_Window;

namespace voxel {

/** Owns the Dear ImGui context and its SDL3 and Vulkan backends. */
class UiImgui final {
  public:
    /**
     * @brief Creates the context and initialises both backends.
     * @throws std::runtime_error When the context or a backend cannot be
     * created.
     */
    UiImgui(SDL_Window* window, const RendererVulkanInterop& renderer);
#ifdef VOXEL_IMGUI
    /** @brief Waits for the device to idle and shuts the backends and context
     * down. */
    ~UiImgui();
#else
    /** @brief Does nothing when Dear ImGui is not compiled in. */
    ~UiImgui() = default;
#endif

    UiImgui(const UiImgui&) = delete;
    UiImgui& operator=(const UiImgui&) = delete;

    /** @brief Forwards an SDL event to Dear ImGui. */
    void process_event(const SDL_Event& event) const noexcept;
    /** @brief Reports whether Dear ImGui wants to capture the mouse. */
    [[nodiscard]] bool wants_mouse() const noexcept;
    /** @brief Reports whether Dear ImGui wants to capture the keyboard. */
    [[nodiscard]] bool wants_keyboard() const noexcept;
    /** @brief Starts a Dear ImGui frame. */
    void begin_frame() const;
    /** @brief Finalises the frame and produces draw data. */
    void end_frame() const;
    /** @brief Records the frame's draw data into @p command_buffer. */
    void record(vk::CommandBuffer command_buffer) const;

  private:
    vk::Device device_{};
    bool sdl_initialized_{};
    bool vulkan_initialized_{};
};

} // namespace voxel
