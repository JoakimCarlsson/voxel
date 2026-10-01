#pragma once

#include "ui/font/font_atlas.hpp"

#include <cstdint>
#include <vector>
#include <voxel/ui_canvas.hpp>

namespace voxel::ui {

/** How the UI shader interprets a vertex: textured quad, rounded SDF fill,
 * rounded SDF outline or glyph coverage. */
enum class DrawMode : std::uint8_t {
    Textured = 0,
    RoundedFill = 1,
    RoundedStroke = 2,
    Glyph = 3,
};

/** One UI vertex carrying position, atlas UV, the SDF rectangle and a packed
 * RGBA color. */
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

/** A run of indices drawn with one texture under one clip rectangle. */
struct DrawCommand {
    std::uint32_t first_index{};
    std::uint32_t index_count{};
    Rect2 clip{};
    TextureId texture{no_texture};
};

/** The vertices, indices and commands a DrawCanvas emits for one frame. */
struct DrawData {
    std::vector<DrawVertex> vertices;
    std::vector<std::uint32_t> indices;
    std::vector<DrawCommand> commands;

    /** @brief Empties vertices, indices and commands. */
    void clear();
    /**
     * @brief Reports whether nothing would be drawn.
     * @return True when there are no indices.
     */
    [[nodiscard]] bool empty() const noexcept;
};

/** Parameters of one axis-aligned quad passed to DrawCanvas::quad. */
struct QuadDesc {
    Rect2 rect{};
    Rect2 uv{};
    Color4 color{};
    DrawMode mode{DrawMode::Textured};
    float radius{};
    float stroke{};
};

/** Canvas implementation that records DrawData using a FontAtlas. */
class DrawCanvas : public Canvas {
  public:
    /** @brief Creates a canvas that rasterises text through @p font, which must
     * outlive it. */
    explicit DrawCanvas(FontAtlas& font);

    /** @brief Discards the previous frame's data and starts recording against
     * @p viewport. */
    void begin(const Rect2& viewport);
    /** @brief Returns the data recorded since the last begin. */
    [[nodiscard]] const DrawData& data() const noexcept;
    /** @brief Returns the font atlas used for text. */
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
    /** @brief Ensures the last command matches the current clip and @p texture,
     * starting a new command when it does not. */
    void use(TextureId texture);
    /** @brief Appends one quad described by @p desc, skipping it when empty,
     * transparent or fully clipped. */
    void quad(const QuadDesc& desc);
    /** @brief Returns the innermost clip rectangle, or the viewport when none
     * is pushed. */
    [[nodiscard]] Rect2 clip() const noexcept;

    FontAtlas* font_{};
    DrawData data_;
    std::vector<Rect2> clips_;
    Rect2 viewport_{};
    TextureId texture_{no_texture};
};

} // namespace voxel::ui
