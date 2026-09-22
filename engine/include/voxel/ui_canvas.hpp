#pragma once

#include <cstdint>
#include <string_view>
#include <vector>
#include <voxel/image.hpp>
#include <voxel/math.hpp>

namespace voxel::ui {

struct Color4 {
    float r{1.0F};
    float g{1.0F};
    float b{1.0F};
    float a{1.0F};

    [[nodiscard]] constexpr bool
    operator==(const Color4&) const noexcept = default;
};

[[nodiscard]] constexpr Color4 with_alpha(Color4 color, float alpha) noexcept {
    return {color.r, color.g, color.b, alpha};
}

[[nodiscard]] constexpr Color4 modulated(Color4 color, Color4 by) noexcept {
    return {color.r * by.r, color.g * by.g, color.b * by.b, color.a * by.a};
}

using TextureId = std::uint64_t;

inline constexpr TextureId no_texture = 0;

struct Stroke {
    float width{1.0F};
    float corner_radius{};
};

struct Segment {
    Vec2 from{};
    Vec2 to{};
};

struct FontMetrics {
    float ascent{};
    float descent{};
    float line_height{};
};

class Canvas {
  public:
    Canvas() = default;
    virtual ~Canvas() = default;

    Canvas(const Canvas&) = delete;
    Canvas& operator=(const Canvas&) = delete;

    void push_offset(Vec2 delta);
    void pop_offset();
    [[nodiscard]] Vec2 offset() const noexcept;

    virtual void push_clip(const Rect2& rect) = 0;
    virtual void pop_clip() = 0;

    virtual void fill_rect(const Rect2& rect, Color4 color,
                           float corner_radius = 0.0F) = 0;
    virtual void stroke_rect(const Rect2& rect, Color4 color,
                             Stroke stroke) = 0;
    virtual void fill_texture_rect(const Rect2& rect, TextureId texture,
                                   const Rect2& uv, Color4 modulate) = 0;
    virtual void draw_line(Segment segment, Color4 color, float width) = 0;
    virtual void draw_text(Vec2 position, std::string_view text,
                           float font_size, Color4 color) = 0;

    [[nodiscard]] virtual Vec2 measure_text(std::string_view text,
                                            float font_size) const = 0;
    [[nodiscard]] virtual FontMetrics metrics(float font_size) const = 0;

    [[nodiscard]] virtual TextureId create_texture(const Image& image) = 0;
    virtual void destroy_texture(TextureId texture) = 0;

  private:
    std::vector<Vec2> offsets_;
    Vec2 offset_{};
};

class NullCanvas final : public Canvas {
  public:
    void push_clip(const Rect2& rect) override;
    void pop_clip() override;

    void fill_rect(const Rect2& rect, Color4 color,
                   float corner_radius) override;
    void stroke_rect(const Rect2& rect, Color4 color, Stroke stroke) override;
    void fill_texture_rect(const Rect2& rect, TextureId texture,
                           const Rect2& uv, Color4 modulate) override;
    void draw_line(Segment segment, Color4 color, float width) override;
    void draw_text(Vec2 position, std::string_view text, float font_size,
                   Color4 color) override;

    [[nodiscard]] Vec2 measure_text(std::string_view text,
                                    float font_size) const override;
    [[nodiscard]] FontMetrics metrics(float font_size) const override;

    [[nodiscard]] TextureId create_texture(const Image& image) override;
    void destroy_texture(TextureId texture) override;

  private:
    TextureId next_texture_{1};
};

} // namespace voxel::ui
