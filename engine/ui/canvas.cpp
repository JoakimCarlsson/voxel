#include <voxel/ui_canvas.hpp>

namespace voxel::ui {
namespace {

constexpr float null_advance_ratio = 0.5F;
constexpr float null_line_ratio = 1.25F;
constexpr float null_descent_ratio = 0.25F;

} // namespace

void Canvas::push_offset(Vec2 delta) {
    offsets_.push_back(offset_);
    offset_ = offset_ + delta;
}

void Canvas::pop_offset() {
    if (offsets_.empty()) {
        offset_ = Vec2{};
        return;
    }
    offset_ = offsets_.back();
    offsets_.pop_back();
}

Vec2 Canvas::offset() const noexcept {
    return offset_;
}

void NullCanvas::push_clip(const Rect2& rect) {
    static_cast<void>(rect);
}

void NullCanvas::pop_clip() {}

void NullCanvas::fill_rect(const Rect2& rect, Color4 color,
                           float corner_radius) {
    static_cast<void>(rect);
    static_cast<void>(color);
    static_cast<void>(corner_radius);
}

void NullCanvas::stroke_rect(const Rect2& rect, Color4 color, Stroke stroke) {
    static_cast<void>(rect);
    static_cast<void>(color);
    static_cast<void>(stroke);
}

void NullCanvas::fill_texture_rect(const Rect2& rect, TextureId texture,
                                   const Rect2& uv, Color4 modulate) {
    static_cast<void>(rect);
    static_cast<void>(texture);
    static_cast<void>(uv);
    static_cast<void>(modulate);
}

void NullCanvas::draw_line(Segment segment, Color4 color, float width) {
    static_cast<void>(segment);
    static_cast<void>(color);
    static_cast<void>(width);
}

void NullCanvas::draw_text(Vec2 position, std::string_view text,
                           float font_size, Color4 color) {
    static_cast<void>(position);
    static_cast<void>(text);
    static_cast<void>(font_size);
    static_cast<void>(color);
}

Vec2 NullCanvas::measure_text(std::string_view text, float font_size) const {
    const auto characters = static_cast<float>(text.size());
    return {characters * font_size * null_advance_ratio,
            font_size * null_line_ratio};
}

FontMetrics NullCanvas::metrics(float font_size) const {
    return {font_size, font_size * null_descent_ratio,
            font_size * null_line_ratio};
}

TextureId NullCanvas::create_texture(const Image& image) {
    static_cast<void>(image);
    return next_texture_++;
}

void NullCanvas::destroy_texture(TextureId texture) {
    static_cast<void>(texture);
}

} // namespace voxel::ui
