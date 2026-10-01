#pragma once

#include <cstdint>
#include <string_view>
#include <vector>
#include <voxel/image.hpp>
#include <voxel/math.hpp>

namespace voxel::ui {

/** @brief An RGBA color with float components. */
struct Color4 {
    float r{1.0F};
    float g{1.0F};
    float b{1.0F};
    float a{1.0F};

    /** @brief Compares all four components. */
    [[nodiscard]] constexpr bool
    operator==(const Color4&) const noexcept = default;
};

/** @brief Returns the color with its alpha replaced. */
[[nodiscard]] constexpr Color4 with_alpha(Color4 color, float alpha) noexcept {
    return {color.r, color.g, color.b, alpha};
}

/** @brief Returns the component-wise product of two colors. */
[[nodiscard]] constexpr Color4 modulated(Color4 color, Color4 by) noexcept {
    return {color.r * by.r, color.g * by.g, color.b * by.b, color.a * by.a};
}

using TextureId = std::uint64_t;

inline constexpr TextureId no_texture = 0;

/** @brief Width and corner radius of an outline. */
struct Stroke {
    float width{1.0F};
    float corner_radius{};
};

/** @brief A line segment between two points. */
struct Segment {
    Vec2 from{};
    Vec2 to{};
};

/** @brief Vertical font measurements for one size. */
struct FontMetrics {
    float ascent{};
    float descent{};
    float line_height{};
};

/** @brief Abstract 2D drawing target with an offset stack. */
class Canvas {
  public:
    /** @brief Creates a canvas with an empty offset stack. */
    Canvas() = default;
    /** @brief Destroys the canvas. */
    virtual ~Canvas() = default;

    /** @brief Canvases are not copyable. */
    Canvas(const Canvas&) = delete;
    /** @brief Canvases are not copyable. */
    Canvas& operator=(const Canvas&) = delete;

    /**
     * @brief Translates subsequent drawing by a delta, accumulating on the
     * stack.
     * @param delta Translation added to the current offset.
     */
    void push_offset(Vec2 delta);
    /**
     * @brief Restores the offset before the last push, or zero when the stack
     * is empty.
     */
    void pop_offset();
    /** @brief Returns the accumulated offset. */
    [[nodiscard]] Vec2 offset() const noexcept;

    /**
     * @brief Intersects drawing with a rectangle until the matching pop.
     * @param rect Clip rectangle.
     */
    virtual void push_clip(const Rect2& rect) = 0;
    /** @brief Removes the most recent clip rectangle. */
    virtual void pop_clip() = 0;

    /**
     * @brief Fills a rectangle.
     * @param rect Area to fill.
     * @param color Fill color.
     * @param corner_radius Corner rounding in pixels.
     */
    virtual void fill_rect(const Rect2& rect, Color4 color,
                           float corner_radius = 0.0F) = 0;
    /**
     * @brief Outlines a rectangle.
     * @param rect Area to outline.
     * @param color Outline color.
     * @param stroke Outline width and corner radius.
     */
    virtual void stroke_rect(const Rect2& rect, Color4 color,
                             Stroke stroke) = 0;
    /**
     * @brief Draws a texture region into a rectangle.
     * @param rect Destination area.
     * @param texture Texture to sample.
     * @param uv Normalized source region.
     * @param modulate Tint multiplied with the texels.
     */
    virtual void fill_texture_rect(const Rect2& rect, TextureId texture,
                                   const Rect2& uv, Color4 modulate) = 0;
    /**
     * @brief Draws a line segment.
     * @param segment Endpoints.
     * @param color Line color.
     * @param width Line width in pixels.
     */
    virtual void draw_line(Segment segment, Color4 color, float width) = 0;
    /**
     * @brief Draws a line of text.
     * @param position Top-left of the text.
     * @param text UTF-8 text.
     * @param font_size Font size in pixels.
     * @param color Text color.
     */
    virtual void draw_text(Vec2 position, std::string_view text,
                           float font_size, Color4 color) = 0;

    /**
     * @brief Measures a line of text.
     * @param text UTF-8 text.
     * @param font_size Font size in pixels.
     * @return Width and height in pixels.
     */
    [[nodiscard]] virtual Vec2 measure_text(std::string_view text,
                                            float font_size) const = 0;
    /**
     * @brief Returns the font metrics for a size.
     * @param font_size Font size in pixels.
     */
    [[nodiscard]] virtual FontMetrics metrics(float font_size) const = 0;

    /**
     * @brief Uploads an image as a texture.
     * @param image Source pixels.
     * @return A texture handle.
     */
    [[nodiscard]] virtual TextureId create_texture(const Image& image) = 0;
    /**
     * @brief Releases a texture.
     * @param texture Handle from create_texture.
     */
    virtual void destroy_texture(TextureId texture) = 0;

  private:
    std::vector<Vec2> offsets_;
    Vec2 offset_{};
};

/** @brief A canvas that draws nothing and measures text with fixed ratios. */
class NullCanvas final : public Canvas {
  public:
    /** @brief Ignores the clip. */
    void push_clip(const Rect2& rect) override;
    /** @brief Ignores the pop. */
    void pop_clip() override;

    /** @brief Draws nothing. */
    void fill_rect(const Rect2& rect, Color4 color,
                   float corner_radius) override;
    /** @brief Draws nothing. */
    void stroke_rect(const Rect2& rect, Color4 color, Stroke stroke) override;
    /** @brief Draws nothing. */
    void fill_texture_rect(const Rect2& rect, TextureId texture,
                           const Rect2& uv, Color4 modulate) override;
    /** @brief Draws nothing. */
    void draw_line(Segment segment, Color4 color, float width) override;
    /** @brief Draws nothing. */
    void draw_text(Vec2 position, std::string_view text, float font_size,
                   Color4 color) override;

    /**
     * @brief Estimates the size from half the font size per byte and 1.25 lines
     * of height.
     */
    [[nodiscard]] Vec2 measure_text(std::string_view text,
                                    float font_size) const override;
    /**
     * @brief Returns ascent equal to the font size, a quarter descent and
     * a 1.25 line height.
     */
    [[nodiscard]] FontMetrics metrics(float font_size) const override;

    /** @brief Returns a fresh sequential handle without storing the image. */
    [[nodiscard]] TextureId create_texture(const Image& image) override;
    /** @brief Ignores the handle. */
    void destroy_texture(TextureId texture) override;

  private:
    TextureId next_texture_{1};
};

} // namespace voxel::ui
