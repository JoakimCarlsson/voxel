#include <algorithm>
#include <utility>
#include <voxel/ui_widgets.hpp>

namespace voxel::ui {
namespace {

/** @brief Returns the offset that places @p used within @p available for a
 * horizontal alignment. */
float aligned_offset(HorizontalAlignment alignment, float available,
                     float used) {
    switch (alignment) {
    case HorizontalAlignment::Left:
        return 0.0F;
    case HorizontalAlignment::Center:
        return (available - used) * 0.5F;
    case HorizontalAlignment::Right:
        return available - used;
    }
    return 0.0F;
}

/** @brief Returns the offset that places @p used within @p available for a
 * vertical alignment. */
float aligned_offset(VerticalAlignment alignment, float available, float used) {
    switch (alignment) {
    case VerticalAlignment::Top:
        return 0.0F;
    case VerticalAlignment::Center:
        return (available - used) * 0.5F;
    case VerticalAlignment::Bottom:
        return available - used;
    }
    return 0.0F;
}

} // namespace

Panel::Panel() = default;

void Panel::collect_theme_types(std::vector<std::string_view>& out) const {
    out.emplace_back("Panel");
    Control::collect_theme_types(out);
}

void Panel::draw(Canvas& canvas) const {
    theme_stylebox("panel").draw(canvas, Rect2{{}, size()},
                                 effective_modulate());
}

Label::Label() {
    set_mouse_filter(MouseFilter::Ignore);
}

Label::Label(std::string text) : text_{std::move(text)} {
    set_mouse_filter(MouseFilter::Ignore);
}

void Label::collect_theme_types(std::vector<std::string_view>& out) const {
    out.emplace_back("Label");
    Control::collect_theme_types(out);
}

std::vector<std::string_view> Label::lines() const {
    std::vector<std::string_view> result;
    std::string_view remaining{text_};
    while (true) {
        const std::size_t position = remaining.find('\n');
        if (position == std::string_view::npos) {
            result.push_back(remaining);
            break;
        }
        result.push_back(remaining.substr(0, position));
        remaining = remaining.substr(position + 1);
    }
    return result;
}

Vec2 Label::get_minimum_size() const {
    const float font_size = theme_font_size("font_size");
    const float spacing = theme_constant("line_spacing");
    const Canvas& target = canvas();
    Vec2 result{};
    const std::vector<std::string_view> entries = lines();
    for (std::size_t index = 0; index < entries.size(); ++index) {
        const Vec2 measured = target.measure_text(entries[index], font_size);
        result.x = std::max(result.x, measured.x);
        result.y += measured.y;
        if (index + 1 < entries.size()) {
            result.y += spacing;
        }
    }
    return result;
}

void Label::draw(Canvas& canvas) const {
    if (text_.empty()) {
        return;
    }
    const float font_size = theme_font_size("font_size");
    const float spacing = theme_constant("line_spacing");
    const Color4 color =
        modulated(theme_color("font_color"), effective_modulate());
    const std::vector<std::string_view> entries = lines();
    const float line_height = canvas.metrics(font_size).line_height;
    const float total = line_height * static_cast<float>(entries.size()) +
                        spacing * static_cast<float>(entries.size() - 1);
    float y = aligned_offset(vertical_, size().y, total);
    for (const std::string_view line : entries) {
        const Vec2 measured = canvas.measure_text(line, font_size);
        const float x = aligned_offset(horizontal_, size().x, measured.x);
        canvas.draw_text({x, y}, line, font_size, color);
        y += line_height + spacing;
    }
}

void Label::set_text(std::string text) {
    if (text_ == text) {
        return;
    }
    text_ = std::move(text);
    update_minimum_size();
}

const std::string& Label::text() const noexcept {
    return text_;
}

void Label::set_horizontal_alignment(HorizontalAlignment alignment) {
    horizontal_ = alignment;
}

void Label::set_vertical_alignment(VerticalAlignment alignment) {
    vertical_ = alignment;
}

HorizontalAlignment Label::horizontal_alignment() const noexcept {
    return horizontal_;
}

VerticalAlignment Label::vertical_alignment() const noexcept {
    return vertical_;
}

TextureRect::TextureRect() {
    set_mouse_filter(MouseFilter::Ignore);
}

void TextureRect::collect_theme_types(
    std::vector<std::string_view>& out) const {
    out.emplace_back("TextureRect");
    Control::collect_theme_types(out);
}

void TextureRect::set_texture(TextureId texture, Vec2 size) {
    texture_ = texture;
    texture_size_ = size;
    update_minimum_size();
}

TextureId TextureRect::texture() const noexcept {
    return texture_;
}

Vec2 TextureRect::texture_size() const noexcept {
    return texture_size_;
}

void TextureRect::set_stretch_mode(StretchMode mode) {
    stretch_ = mode;
    update_minimum_size();
}

StretchMode TextureRect::stretch_mode() const noexcept {
    return stretch_;
}

void TextureRect::set_flip_h(bool flip) {
    flip_h_ = flip;
}

void TextureRect::set_flip_v(bool flip) {
    flip_v_ = flip;
}

Vec2 TextureRect::get_minimum_size() const {
    switch (stretch_) {
    case StretchMode::Keep:
    case StretchMode::KeepCentered:
        return texture_size_;
    case StretchMode::Scale:
    case StretchMode::KeepAspect:
    case StretchMode::KeepAspectCentered:
    case StretchMode::Tile:
        return {};
    }
    return {};
}

Rect2 TextureRect::draw_rect() const {
    const Vec2 area = size();
    switch (stretch_) {
    case StretchMode::Scale:
    case StretchMode::Tile:
        return Rect2{{}, area};
    case StretchMode::Keep:
        return Rect2{{}, texture_size_};
    case StretchMode::KeepCentered:
        return Rect2{(area - texture_size_) * 0.5F, texture_size_};
    case StretchMode::KeepAspect:
    case StretchMode::KeepAspectCentered: {
        if (texture_size_.x <= 0.0F || texture_size_.y <= 0.0F) {
            return Rect2{{}, area};
        }
        const float scale =
            std::min(area.x / texture_size_.x, area.y / texture_size_.y);
        const Vec2 scaled = texture_size_ * scale;
        const Vec2 position = stretch_ == StretchMode::KeepAspectCentered
                                  ? (area - scaled) * 0.5F
                                  : Vec2{};
        return Rect2{position, scaled};
    }
    }
    return Rect2{{}, area};
}

void TextureRect::draw(Canvas& canvas) const {
    if (texture_ == no_texture) {
        return;
    }
    Rect2 uv{{0.0F, 0.0F}, {1.0F, 1.0F}};
    if (stretch_ == StretchMode::Tile && texture_size_.x > 0.0F &&
        texture_size_.y > 0.0F) {
        uv.size = {size().x / texture_size_.x, size().y / texture_size_.y};
    }
    if (flip_h_) {
        uv.position.x += uv.size.x;
        uv.size.x = -uv.size.x;
    }
    if (flip_v_) {
        uv.position.y += uv.size.y;
        uv.size.y = -uv.size.y;
    }
    canvas.fill_texture_rect(draw_rect(), texture_, uv, effective_modulate());
}

} // namespace voxel::ui
