#include "ui/draw_list.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <string>

namespace voxel::ui {
namespace {

/** @brief Packs a color into 8-bit RGBA, red in the lowest byte, clamping each
 * channel to [0, 1]. */
[[nodiscard]] std::uint32_t packed(Color4 color) {
    const auto channel = [](float value) {
        return static_cast<std::uint32_t>(
            std::lround(std::clamp(value, 0.0F, 1.0F) * 255.0F));
    };
    return channel(color.r) | (channel(color.g) << 8U) |
           (channel(color.b) << 16U) | (channel(color.a) << 24U);
}

constexpr float sdf_bleed = 1.5F;

} // namespace

void DrawData::clear() {
    vertices.clear();
    indices.clear();
    commands.clear();
}

bool DrawData::empty() const noexcept {
    return indices.empty();
}

DrawCanvas::DrawCanvas(FontAtlas& font) : font_{&font} {}

void DrawCanvas::begin(const Rect2& viewport) {
    data_.clear();
    clips_.clear();
    viewport_ = viewport;
    texture_ = no_texture;
}

const DrawData& DrawCanvas::data() const noexcept {
    return data_;
}

FontAtlas& DrawCanvas::font() noexcept {
    return *font_;
}

Rect2 DrawCanvas::clip() const noexcept {
    return clips_.empty() ? viewport_ : clips_.back();
}

void DrawCanvas::push_clip(const Rect2& rect) {
    clips_.push_back(intersection(clip(), rect));
}

void DrawCanvas::pop_clip() {
    if (!clips_.empty()) {
        clips_.pop_back();
    }
}

void DrawCanvas::use(TextureId texture) {
    const Rect2 area = clip();
    if (!data_.commands.empty()) {
        DrawCommand& last = data_.commands.back();
        if (last.texture == texture && last.clip == area) {
            return;
        }
        if (last.index_count == 0) {
            last.texture = texture;
            last.clip = area;
            return;
        }
    }
    DrawCommand next;
    next.first_index = static_cast<std::uint32_t>(data_.indices.size());
    next.texture = texture;
    next.clip = area;
    data_.commands.push_back(next);
}

void DrawCanvas::quad(const QuadDesc& desc) {
    if (desc.rect.size.x <= 0.0F || desc.rect.size.y <= 0.0F ||
        desc.color.a <= 0.0F) {
        return;
    }
    const Rect2 area = clip();
    const Rect2 visible = intersection(area, desc.rect);
    if (visible.size.x <= 0.0F || visible.size.y <= 0.0F) {
        return;
    }
    use(texture_);

    Rect2 target = desc.rect;
    const Rect2 coords = desc.uv;
    if (desc.mode == DrawMode::RoundedFill ||
        desc.mode == DrawMode::RoundedStroke) {
        target = grow(desc.rect, sdf_bleed);
    }

    const auto base = static_cast<std::uint32_t>(data_.vertices.size());
    const std::uint32_t tint = packed(desc.color);
    const Vec2 centre = desc.rect.center();
    const Vec2 half = desc.rect.size * 0.5F;
    const auto kind = static_cast<std::uint32_t>(desc.mode);

    const std::array<Vec2, 4> corners{
        target.position, Vec2{target.right(), target.top()}, target.end(),
        Vec2{target.left(), target.bottom()}};
    const std::array<Vec2, 4> texels{
        coords.position, Vec2{coords.right(), coords.top()}, coords.end(),
        Vec2{coords.left(), coords.bottom()}};
    for (std::size_t index = 0; index < 4; ++index) {
        DrawVertex vertex;
        vertex.position = corners.at(index);
        vertex.uv = texels.at(index);
        vertex.rect_center = centre;
        vertex.rect_half = half;
        vertex.color = tint;
        vertex.radius = desc.radius;
        vertex.stroke = desc.stroke;
        vertex.mode = kind;
        data_.vertices.push_back(vertex);
    }
    for (const std::uint32_t offset : {0U, 1U, 2U, 0U, 2U, 3U}) {
        data_.indices.push_back(base + offset);
    }
    data_.commands.back().index_count += 6;
}

void DrawCanvas::fill_rect(const Rect2& rect, Color4 color,
                           float corner_radius) {
    const Rect2 target{offset() + rect.position, rect.size};
    texture_ = no_texture;
    QuadDesc desc;
    desc.rect = target;
    desc.uv = font_->white_pixel();
    desc.color = color;
    desc.mode =
        corner_radius <= 0.0F ? DrawMode::Textured : DrawMode::RoundedFill;
    desc.radius = corner_radius;
    quad(desc);
}

void DrawCanvas::stroke_rect(const Rect2& rect, Color4 color, Stroke stroke) {
    const Rect2 target{offset() + rect.position, rect.size};
    texture_ = no_texture;
    QuadDesc desc;
    desc.rect = target;
    desc.uv = font_->white_pixel();
    desc.color = color;
    desc.mode = DrawMode::RoundedStroke;
    desc.radius = stroke.corner_radius;
    desc.stroke = std::max(stroke.width, 1.0F);
    quad(desc);
}

void DrawCanvas::fill_texture_rect(const Rect2& rect, TextureId texture,
                                   const Rect2& uv, Color4 modulate) {
    if (texture == no_texture) {
        return;
    }
    texture_ = texture;
    QuadDesc desc;
    desc.rect = Rect2{offset() + rect.position, rect.size};
    desc.uv = uv;
    desc.color = modulate;
    quad(desc);
    texture_ = no_texture;
}

void DrawCanvas::draw_line(Segment segment, Color4 color, float width) {
    const Vec2 from = offset() + segment.from;
    const Vec2 to = offset() + segment.to;
    const Vec2 along = to - from;
    const float span = std::sqrt(along.x * along.x + along.y * along.y);
    if (span <= 0.0001F) {
        return;
    }
    const float half = std::max(width, 1.0F) * 0.5F;
    const Vec2 normal{-along.y / span * half, along.x / span * half};

    texture_ = no_texture;
    use(no_texture);
    const auto base = static_cast<std::uint32_t>(data_.vertices.size());
    const std::uint32_t tint = packed(color);
    const Rect2 white = font_->white_pixel();
    const std::array<Vec2, 4> corners{from - normal, to - normal, to + normal,
                                      from + normal};
    for (const Vec2 corner : corners) {
        DrawVertex vertex;
        vertex.position = corner;
        vertex.uv = white.position;
        vertex.color = tint;
        vertex.mode = static_cast<std::uint32_t>(DrawMode::Textured);
        data_.vertices.push_back(vertex);
    }
    for (const std::uint32_t index : {0U, 1U, 2U, 0U, 2U, 3U}) {
        data_.indices.push_back(base + index);
    }
    data_.commands.back().index_count += 6;
}

void DrawCanvas::draw_text(Vec2 position, std::string_view text,
                           float font_size, Color4 color) {
    if (text.empty() || color.a <= 0.0F) {
        return;
    }
    const FontFace metrics = font_->face(font_size);
    const std::u32string codes = decode_utf8(text);
    Vec2 pen = offset() + position;
    pen.y += metrics.ascent;

    texture_ = no_texture;
    for (const char32_t code : codes) {
        const Glyph* entry = font_->glyph(code, font_size);
        if (entry == nullptr) {
            continue;
        }
        if (entry->size.x > 0.0F && entry->size.y > 0.0F) {
            QuadDesc desc;
            desc.rect = Rect2{pen + entry->offset, entry->size};
            desc.uv = entry->uv;
            desc.color = color;
            desc.mode = DrawMode::Glyph;
            quad(desc);
        }
        pen.x += entry->advance;
    }
}

Vec2 DrawCanvas::measure_text(std::string_view text, float font_size) const {
    return font_->measure(text, font_size);
}

FontMetrics DrawCanvas::metrics(float font_size) const {
    const FontFace face = font_->face(font_size);
    return FontMetrics{face.ascent, face.descent, face.line_height};
}

} // namespace voxel::ui
