#include <algorithm>
#include <array>
#include <voxel/ui_theme.hpp>

namespace voxel::ui {
namespace {

constexpr Color4 surface{0.12F, 0.13F, 0.15F, 0.94F};
constexpr Color4 surface_raised{0.17F, 0.19F, 0.22F, 1.0F};
constexpr Color4 surface_hover{0.22F, 0.25F, 0.29F, 1.0F};
constexpr Color4 surface_pressed{0.10F, 0.11F, 0.13F, 1.0F};
constexpr Color4 surface_sunken{0.07F, 0.08F, 0.09F, 1.0F};
constexpr Color4 outline{0.30F, 0.33F, 0.38F, 1.0F};
constexpr Color4 accent{0.29F, 0.56F, 0.89F, 1.0F};
constexpr Color4 accent_dim{0.29F, 0.56F, 0.89F, 0.35F};
constexpr Color4 text{0.88F, 0.90F, 0.93F, 1.0F};
constexpr Color4 text_dim{0.58F, 0.61F, 0.66F, 1.0F};
constexpr Color4 text_disabled{0.40F, 0.42F, 0.45F, 1.0F};

constexpr float base_font_size = 16.0F;
constexpr float base_radius = 4.0F;

/** @brief Returns margins with the same @p amount on every side. */
Margins uniform(float amount) {
    return Margins{amount, amount, amount, amount};
}

/** @brief Returns margins with @p horizontal on the left and right and @p
 * vertical on top and bottom. */
Margins padded(float horizontal, float vertical) {
    return Margins{horizontal, vertical, horizontal, vertical};
}

/** @brief Draws a nine-patch texture style stretched to @p rect, tinted by the
 * style color and @p modulate. */
void draw_nine_patch(Canvas& canvas, const StyleBox& style, const Rect2& rect,
                     Color4 modulate) {
    const Rect2 region = style.texture_region.size == Vec2{}
                             ? Rect2{{0.0F, 0.0F}, {1.0F, 1.0F}}
                             : style.texture_region;
    const Margins& margin = style.texture_margins;
    const std::array<float, 4> columns{rect.left(), rect.left() + margin.left,
                                       rect.right() - margin.right,
                                       rect.right()};
    const std::array<float, 4> rows{rect.top(), rect.top() + margin.top,
                                    rect.bottom() - margin.bottom,
                                    rect.bottom()};
    const float width = std::max(rect.size.x, 1.0F);
    const float height = std::max(rect.size.y, 1.0F);
    const std::array<float, 4> uv_columns{
        region.left(), region.left() + region.size.x * margin.left / width,
        region.right() - region.size.x * margin.right / width, region.right()};
    const std::array<float, 4> uv_rows{
        region.top(), region.top() + region.size.y * margin.top / height,
        region.bottom() - region.size.y * margin.bottom / height,
        region.bottom()};

    const Color4 tint = modulated(style.color, modulate);
    for (std::size_t y = 0; y < 3; ++y) {
        for (std::size_t x = 0; x < 3; ++x) {
            const Rect2 piece{{columns.at(x), rows.at(y)},
                              {columns.at(x + 1) - columns.at(x),
                               rows.at(y + 1) - rows.at(y)}};
            if (piece.size.x <= 0.0F || piece.size.y <= 0.0F) {
                continue;
            }
            const Rect2 uv{{uv_columns.at(x), uv_rows.at(y)},
                           {uv_columns.at(x + 1) - uv_columns.at(x),
                            uv_rows.at(y + 1) - uv_rows.at(y)}};
            canvas.fill_texture_rect(piece, style.texture, uv, tint);
        }
    }
}

} // namespace

Vec2 StyleBox::minimum_size() const noexcept {
    Vec2 result = content_margins.size();
    if (kind == StyleBoxKind::Texture) {
        result = max(result, texture_margins.size());
    }
    if (kind == StyleBoxKind::Flat) {
        result = max(result, Vec2{border_width * 2.0F, border_width * 2.0F});
    }
    return result;
}

Rect2 StyleBox::content_rect(const Rect2& rect) const noexcept {
    return Rect2{rect.position +
                     Vec2{content_margins.left, content_margins.top},
                 max(rect.size - content_margins.size(), Vec2{})};
}

void StyleBox::draw(Canvas& canvas, const Rect2& rect, Color4 modulate) const {
    if (kind == StyleBoxKind::Empty) {
        return;
    }
    Rect2 target{rect.position - Vec2{expand_margins.left, expand_margins.top},
                 rect.size + expand_margins.size()};
    switch (kind) {
    case StyleBoxKind::Flat: {
        if (color.a > 0.0F) {
            canvas.fill_rect(target, modulated(color, modulate), corner_radius);
        }
        if (border_width > 0.0F && border_color.a > 0.0F) {
            canvas.stroke_rect(target, modulated(border_color, modulate),
                               Stroke{border_width, corner_radius});
        }
        break;
    }
    case StyleBoxKind::Texture: {
        if (texture == no_texture) {
            break;
        }
        draw_nine_patch(canvas, *this, target, modulate);
        break;
    }
    case StyleBoxKind::Line: {
        const Color4 tint = modulated(color, modulate);
        if (vertical) {
            const float x = target.center().x;
            canvas.draw_line(Segment{{x, target.top() - grow_begin},
                                     {x, target.bottom() + grow_end}},
                             tint, thickness);
        } else {
            const float y = target.center().y;
            canvas.draw_line(Segment{{target.left() - grow_begin, y},
                                     {target.right() + grow_end, y}},
                             tint, thickness);
        }
        break;
    }
    case StyleBoxKind::Empty:
        break;
    }
}

StyleBox flat_style(Color4 color, float corner_radius, Margins content) {
    StyleBox style;
    style.kind = StyleBoxKind::Flat;
    style.color = color;
    style.corner_radius = corner_radius;
    style.content_margins = content;
    return style;
}

StyleBox empty_style(Margins content) {
    StyleBox style;
    style.kind = StyleBoxKind::Empty;
    style.content_margins = content;
    return style;
}

Theme::TypeEntry& Theme::entry(std::string_view type) {
    const auto found = types_.find(type);
    if (found != types_.end()) {
        return found->second;
    }
    return types_.emplace(std::string{type}, TypeEntry{}).first->second;
}

const Theme::TypeEntry* Theme::find(std::string_view type) const {
    const auto found = types_.find(type);
    return found == types_.end() ? nullptr : &found->second;
}

void Theme::set_stylebox(ThemeKey key, StyleBox value) {
    entry(key.type).styleboxes.insert_or_assign(std::string{key.name}, value);
}

void Theme::set_color(ThemeKey key, Color4 value) {
    entry(key.type).colors.insert_or_assign(std::string{key.name}, value);
}

void Theme::set_constant(ThemeKey key, float value) {
    entry(key.type).constants.insert_or_assign(std::string{key.name}, value);
}

void Theme::set_font_size(ThemeKey key, float value) {
    entry(key.type).font_sizes.insert_or_assign(std::string{key.name}, value);
}

void Theme::set_type_base(ThemeKey inheritance) {
    entry(inheritance.type).base = std::string{inheritance.name};
}

const StyleBox* Theme::stylebox(ThemeKey key) const {
    const TypeEntry* found = find(key.type);
    if (found == nullptr) {
        return nullptr;
    }
    const auto item = found->styleboxes.find(key.name);
    return item == found->styleboxes.end() ? nullptr : &item->second;
}

const Color4* Theme::color(ThemeKey key) const {
    const TypeEntry* found = find(key.type);
    if (found == nullptr) {
        return nullptr;
    }
    const auto item = found->colors.find(key.name);
    return item == found->colors.end() ? nullptr : &item->second;
}

const float* Theme::constant(ThemeKey key) const {
    const TypeEntry* found = find(key.type);
    if (found == nullptr) {
        return nullptr;
    }
    const auto item = found->constants.find(key.name);
    return item == found->constants.end() ? nullptr : &item->second;
}

const float* Theme::font_size(ThemeKey key) const {
    const TypeEntry* found = find(key.type);
    if (found == nullptr) {
        return nullptr;
    }
    const auto item = found->font_sizes.find(key.name);
    return item == found->font_sizes.end() ? nullptr : &item->second;
}

std::string_view Theme::type_base(std::string_view type) const {
    const TypeEntry* found = find(type);
    return found == nullptr ? std::string_view{} : found->base;
}

bool Theme::has_type(std::string_view type) const {
    return find(type) != nullptr;
}

void Theme::clear() {
    types_.clear();
}

std::shared_ptr<Theme> default_theme() {
    auto theme = std::make_shared<Theme>();

    theme->set_font_size({"Control", "font_size"}, base_font_size);
    theme->set_color({"Control", "font_color"}, text);

    theme->set_stylebox({"Panel", "panel"},
                        flat_style(surface, base_radius, uniform(8.0F)));
    theme->set_stylebox({"PanelContainer", "panel"},
                        flat_style(surface, base_radius, uniform(8.0F)));

    theme->set_color({"Label", "font_color"}, text);
    theme->set_color({"Label", "font_shadow_color"}, {0.0F, 0.0F, 0.0F, 0.0F});
    theme->set_font_size({"Label", "font_size"}, base_font_size);
    theme->set_constant({"Label", "line_spacing"}, 2.0F);

    theme->set_constant({"BoxContainer", "separation"}, 6.0F);
    theme->set_constant({"GridContainer", "h_separation"}, 6.0F);
    theme->set_constant({"GridContainer", "v_separation"}, 6.0F);
    theme->set_constant({"MarginContainer", "margin_left"}, 0.0F);
    theme->set_constant({"MarginContainer", "margin_top"}, 0.0F);
    theme->set_constant({"MarginContainer", "margin_right"}, 0.0F);
    theme->set_constant({"MarginContainer", "margin_bottom"}, 0.0F);

    StyleBox button_normal =
        flat_style(surface_raised, base_radius, padded(12.0F, 6.0F));
    button_normal.border_width = 1.0F;
    button_normal.border_color = outline;
    StyleBox button_hover = button_normal;
    button_hover.color = surface_hover;
    StyleBox button_pressed = button_normal;
    button_pressed.color = surface_pressed;
    StyleBox button_disabled = button_normal;
    button_disabled.color = surface_sunken;
    button_disabled.border_color = with_alpha(outline, 0.4F);
    StyleBox button_focus = empty_style(padded(12.0F, 6.0F));
    button_focus.kind = StyleBoxKind::Flat;
    button_focus.color = {0.0F, 0.0F, 0.0F, 0.0F};
    button_focus.border_width = 1.0F;
    button_focus.border_color = accent;
    button_focus.corner_radius = base_radius;

    theme->set_stylebox({"Button", "normal"}, button_normal);
    theme->set_stylebox({"Button", "hover"}, button_hover);
    theme->set_stylebox({"Button", "pressed"}, button_pressed);
    theme->set_stylebox({"Button", "disabled"}, button_disabled);
    theme->set_stylebox({"Button", "focus"}, button_focus);
    theme->set_color({"Button", "font_color"}, text);
    theme->set_color({"Button", "font_hover_color"}, text);
    theme->set_color({"Button", "font_pressed_color"}, text);
    theme->set_color({"Button", "font_disabled_color"}, text_disabled);
    theme->set_font_size({"Button", "font_size"}, base_font_size);
    theme->set_constant({"Button", "h_separation"}, 6.0F);

    theme->set_stylebox({"CheckBox", "normal"},
                        empty_style(padded(4.0F, 4.0F)));
    theme->set_stylebox({"CheckBox", "focus"}, button_focus);
    theme->set_color({"CheckBox", "font_color"}, text);
    theme->set_color({"CheckBox", "font_disabled_color"}, text_disabled);
    theme->set_color({"CheckBox", "box_color"}, surface_sunken);
    theme->set_color({"CheckBox", "box_border_color"}, outline);
    theme->set_color({"CheckBox", "check_color"}, accent);
    theme->set_font_size({"CheckBox", "font_size"}, base_font_size);
    theme->set_constant({"CheckBox", "h_separation"}, 8.0F);
    theme->set_constant({"CheckBox", "box_size"}, 16.0F);

    theme->set_stylebox({"ProgressBar", "background"},
                        flat_style(surface_sunken, base_radius));
    theme->set_stylebox({"ProgressBar", "fill"},
                        flat_style(accent, base_radius));
    theme->set_color({"ProgressBar", "font_color"}, text);
    theme->set_font_size({"ProgressBar", "font_size"}, 13.0F);
    theme->set_constant({"ProgressBar", "minimum_height"}, 18.0F);

    theme->set_stylebox({"Slider", "slider"}, flat_style(surface_sunken, 3.0F));
    theme->set_stylebox({"Slider", "grabber_area"}, flat_style(accent, 3.0F));
    theme->set_color({"Slider", "grabber_color"}, text);
    theme->set_color({"Slider", "grabber_hover_color"}, accent);
    theme->set_constant({"Slider", "grabber_size"}, 14.0F);
    theme->set_constant({"Slider", "thickness"}, 6.0F);

    theme->set_stylebox({"ScrollBar", "scroll"},
                        flat_style(surface_sunken, 3.0F));
    theme->set_stylebox({"ScrollBar", "grabber"},
                        flat_style(with_alpha(text_dim, 0.5F), 3.0F));
    theme->set_stylebox({"ScrollBar", "grabber_hover"},
                        flat_style(with_alpha(text_dim, 0.8F), 3.0F));
    theme->set_constant({"ScrollBar", "thickness"}, 10.0F);
    theme->set_constant({"ScrollBar", "minimum_grabber"}, 24.0F);

    theme->set_constant({"ScrollContainer", "wheel_step"}, 48.0F);

    StyleBox edit_normal =
        flat_style(surface_sunken, base_radius, padded(8.0F, 5.0F));
    edit_normal.border_width = 1.0F;
    edit_normal.border_color = outline;
    StyleBox edit_focus = edit_normal;
    edit_focus.border_color = accent;
    StyleBox edit_read_only = edit_normal;
    edit_read_only.color = surface;
    theme->set_stylebox({"LineEdit", "normal"}, edit_normal);
    theme->set_stylebox({"LineEdit", "focus"}, edit_focus);
    theme->set_stylebox({"LineEdit", "read_only"}, edit_read_only);
    theme->set_color({"LineEdit", "font_color"}, text);
    theme->set_color({"LineEdit", "placeholder_color"}, text_disabled);
    theme->set_color({"LineEdit", "selection_color"}, accent_dim);
    theme->set_color({"LineEdit", "caret_color"}, text);
    theme->set_font_size({"LineEdit", "font_size"}, base_font_size);
    theme->set_constant({"LineEdit", "minimum_width"}, 80.0F);
    theme->set_constant({"LineEdit", "caret_width"}, 1.0F);

    theme->set_stylebox({"TabContainer", "panel"},
                        flat_style(surface, base_radius, uniform(8.0F)));
    theme->set_stylebox({"TabContainer", "tab_selected"},
                        flat_style(surface, base_radius, padded(12.0F, 6.0F)));
    theme->set_stylebox(
        {"TabContainer", "tab_unselected"},
        flat_style(surface_sunken, base_radius, padded(12.0F, 6.0F)));
    theme->set_stylebox(
        {"TabContainer", "tab_hovered"},
        flat_style(surface_hover, base_radius, padded(12.0F, 6.0F)));
    theme->set_color({"TabContainer", "font_selected_color"}, text);
    theme->set_color({"TabContainer", "font_unselected_color"}, text_dim);
    theme->set_font_size({"TabContainer", "font_size"}, base_font_size);
    theme->set_constant({"TabContainer", "h_separation"}, 2.0F);

    theme->set_stylebox({"PopupMenu", "panel"},
                        flat_style(surface_raised, base_radius, uniform(4.0F)));
    theme->set_stylebox({"PopupMenu", "hover"}, flat_style(accent, 3.0F));
    theme->set_color({"PopupMenu", "font_color"}, text);
    theme->set_color({"PopupMenu", "font_disabled_color"}, text_disabled);
    theme->set_color({"PopupMenu", "font_shortcut_color"}, text_dim);
    theme->set_color({"PopupMenu", "separator_color"}, outline);
    theme->set_color({"PopupMenu", "check_color"}, accent);
    theme->set_font_size({"PopupMenu", "font_size"}, base_font_size);
    theme->set_constant({"PopupMenu", "h_separation"}, 24.0F);
    theme->set_constant({"PopupMenu", "v_separation"}, 4.0F);
    theme->set_constant({"PopupMenu", "item_padding"}, 8.0F);

    theme->set_stylebox({"Popup", "panel"},
                        flat_style(surface_raised, base_radius, uniform(4.0F)));

    return theme;
}

} // namespace voxel::ui
