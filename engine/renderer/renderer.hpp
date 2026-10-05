#pragma once

#include "renderer/render_frame.hpp"
#include "renderer/render_frame_bridge.hpp"
#include "ui/draw_list.hpp"

#include <array>
#include <cstdint>
#include <voxel/image.hpp>

namespace voxel {

class Window;

/**
 * The renderer: the Rust wgpu device, the swapchain of a window or an
 * offscreen image when headless, and the world, interface and Dear ImGui
 * passes, drawn one frame at a time. It owns the Rust renderer its token
 * names and destroys it on destruction.
 */
class Renderer final {
  public:
    /**
     * @brief Creates the device and swapchain for a window.
     * @param window The window; it must outlive the renderer.
     * @throws std::runtime_error If the device or swapchain cannot be created,
     * with the Rust side's reason.
     */
    explicit Renderer(const Window& window);
    /**
     * @brief Creates a headless renderer drawing into an offscreen image.
     * @param width Image width in pixels.
     * @param height Image height in pixels.
     * @throws std::runtime_error If no device can be created, with the Rust
     * side's reason.
     */
    Renderer(std::uint32_t width, std::uint32_t height);
    /** @brief Waits for the GPU and releases the Rust renderer. */
    ~Renderer();

    Renderer(const Renderer&) = delete;
    Renderer& operator=(const Renderer&) = delete;
    Renderer(Renderer&&) = delete;
    Renderer& operator=(Renderer&&) = delete;

    /** @brief Returns the token the Rust renderer is known by, which the
     * interface and Dear ImGui bridges take. */
    [[nodiscard]] std::uint64_t token() const noexcept;
    /** @brief Selects vsync for the swapchain. Ignored when headless. */
    void set_vsync(bool enabled) const noexcept;
    /** @brief Sets the internal render resolution; a zero extent follows the
     * swapchain. Ignored when headless. */
    void set_render_extent(Extent extent) const noexcept;
    /** @brief Configures the swapchain again on the next draw. */
    void request_resize() const noexcept;
    /** @brief Asks for the next drawn frame to be read back. */
    void request_capture() const noexcept;
    /** @brief Reports whether a capture was requested and not yet read back. */
    [[nodiscard]] bool capture_pending() const noexcept;
    /**
     * @brief Moves out the captured frame.
     * @param out Receives the image; empty when the frame could not be read
     * back.
     * @return False if no capture is ready.
     */
    [[nodiscard]] bool take_capture(Image& out) const;
    /**
     * @brief Uploads the interface draw data, and the font atlas when it
     * changed, for the next draw to show over the world.
     * @param data Draw data of the control tree.
     * @param font Atlas the draw data's glyphs sample.
     * @param width Target width in pixels.
     * @param height Target height in pixels.
     */
    void submit_ui(const ui::DrawData& data, ui::FontAtlas& font,
                   std::uint32_t width, std::uint32_t height) const;
    /**
     * @brief Draws, captures when asked and presents one frame, and files the
     * GPU zones of profiled frames that have come back with the profiler.
     * @param pixel_width Drawable width in pixels.
     * @param pixel_height Drawable height in pixels.
     * @param clear_color RGBA colour that clears the target.
     * @param frame The world to draw; it must stay valid during the call.
     * @throws std::runtime_error If the frame cannot be read or the renderer
     * failed.
     */
    void draw(int pixel_width, int pixel_height,
              std::array<float, 4> clear_color, const RenderFrame& frame);
    /** @brief Waits for the profiled frames in flight and files their GPU
     * zones with the profiler. */
    void finish_profile();

  private:
    /** @brief Records the device's memory use as profile counters. */
    void record_memory_counters() const;
    /** @brief Hands every profile read back to the active profiler. */
    void collect_profiles() const;

    std::uint64_t token_{};
    RenderFrameWire wire_;
};

/** A draw canvas whose textures live in a Renderer's interface pass. */
class UiCanvas final : public ui::DrawCanvas {
  public:
    /** @brief Creates a canvas drawing with the font atlas and backed by the
     * renderer, which must outlive it. */
    UiCanvas(ui::FontAtlas& font, Renderer& renderer);

    /** @brief Uploads the image as an interface texture of the renderer. */
    [[nodiscard]] ui::TextureId create_texture(const Image& image) override;
    /** @brief Releases an interface texture of the renderer. */
    void destroy_texture(ui::TextureId texture) override;

  private:
    Renderer* renderer_{};
};

} // namespace voxel
