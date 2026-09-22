#pragma once

#include "ui/font/font_atlas.hpp"

#include <cstdint>
#include <vector>
#include <voxel/ui_canvas.hpp>

namespace voxel::ui {

enum class DrawMode : std::uint8_t {
    Textured = 0,
    RoundedFill = 1,
    RoundedStroke = 2,
    Glyph = 3,
};

struct DrawVertex {
    Vec2 position{};
    Vec2 uv{};
    Vec2 rect_center{};
    Vec2 rect_half{};
    std::uint32_t color{};
    float radius{};
    float stroke{};
    std::uint32_t mode{};
};

struct DrawCommand {
    std::uint32_t first_index{};
    std::uint32_t index_count{};
    Rect2 clip{};
    TextureId texture{no_texture};
};

struct DrawData {
    std::vector<DrawVertex> vertices;
    std::vector<std::uint32_t> indices;
    std::vector<DrawCommand> commands;

    void clear();
    [[nodiscard]] bool empty() const noexcept;
};

struct QuadDesc {
    Rect2 rect{};
    Rect2 uv{};
    Color4 color{};
    DrawMode mode{DrawMode::Textured};
    float radius{};
    float stroke{};
};

class DrawCanvas : public Canvas {
  public:
    explicit DrawCanvas(FontAtlas& font);

    void begin(const Rect2& viewport);
    [[nodiscard]] const DrawData& data() const noexcept;
    [[nodiscard]] FontAtlas& font() noexcept;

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

  private:
    void use(TextureId texture);
    void quad(const QuadDesc& desc);
    [[nodiscard]] Rect2 clip() const noexcept;

    FontAtlas* font_{};
    DrawData data_;
    std::vector<Rect2> clips_;
    Rect2 viewport_{};
    TextureId texture_{no_texture};
};

} // namespace voxel::ui
