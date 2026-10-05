#pragma once

#include "platform/window/window.hpp"

#include <chrono>
#include <cstdint>
#include <memory>

namespace voxel {

class Renderer;
struct UiImguiPlatform;

/**
 * Owns the Dear ImGui context, its platform side over the engine's Window and
 * its renderer side over the Rust Dear ImGui pass. Window events are fed into
 * ImGuiIO, the cursor and the clipboard go through voxel/desktop.hpp, and the
 * draw data is handed to the renderer once per frame.
 */
class UiImgui final {
  public:
    /**
     * @brief Creates the context and declares both backends.
     * @param window The window events come from; it must outlive this.
     * @param renderer The renderer that draws the frames; it must outlive
     * this.
     * @throws std::runtime_error When the context cannot be created.
     */
    UiImgui(const Window& window, Renderer& renderer);
    /** @brief Releases Dear ImGui's textures in the renderer and destroys the
     * context. */
    ~UiImgui();

    UiImgui(const UiImgui&) = delete;
    UiImgui& operator=(const UiImgui&) = delete;
    UiImgui(UiImgui&&) = delete;
    UiImgui& operator=(UiImgui&&) = delete;

    /** @brief Forwards a window event to Dear ImGui. */
    void process_event(const WindowEvent& event);
    /** @brief Reports whether Dear ImGui wants to capture the mouse. */
    [[nodiscard]] bool wants_mouse() const noexcept;
    /** @brief Reports whether Dear ImGui wants to capture the keyboard. */
    [[nodiscard]] bool wants_keyboard() const noexcept;
    /** @brief Reports whether a Dear ImGui widget wants text input. */
    [[nodiscard]] bool wants_text_input() const noexcept;
    /** @brief Updates the display size, frame time and cursor, and starts a
     * Dear ImGui frame. */
    void begin_frame();
    /** @brief Finalises the frame and produces draw data. */
    void end_frame() const;
    /**
     * @brief Hands the frame's draw data and texture requests to the
     * renderer, to draw over the next frame.
     * @param width Target width in pixels.
     * @param height Target height in pixels.
     */
    void submit(std::uint32_t width, std::uint32_t height) const;

  private:
    const Window* window_{};
    Renderer* renderer_{};
    std::chrono::steady_clock::time_point last_frame_{};
    std::unique_ptr<UiImguiPlatform> platform_;
    int cursor_{-1};
};

} // namespace voxel
