#include <algorithm>
#include <utility>
#include <voxel/ui_button.hpp>

namespace voxel::ui {

BaseButton::BaseButton() {
    set_focus_mode(FocusMode::All);
    set_mouse_filter(MouseFilter::Stop);
}

void BaseButton::collect_theme_types(std::vector<std::string_view>& out) const {
    out.emplace_back("BaseButton");
    Control::collect_theme_types(out);
}

void BaseButton::set_disabled(bool disabled) {
    disabled_ = disabled;
    if (disabled_) {
        held_ = false;
    }
}

bool BaseButton::disabled() const noexcept {
    return disabled_;
}

void BaseButton::set_toggle_mode(bool toggle) {
    toggle_mode_ = toggle;
}

bool BaseButton::toggle_mode() const noexcept {
    return toggle_mode_;
}

void BaseButton::set_pressed(bool pressed) {
    if (pressed_ == pressed) {
        return;
    }
    pressed_ = pressed;
    if (on_toggled) {
        on_toggled(pressed_);
    }
}

bool BaseButton::pressed() const noexcept {
    return pressed_;
}

bool BaseButton::held() const noexcept {
    return held_;
}

ButtonState BaseButton::state() const noexcept {
    if (disabled_) {
        return ButtonState::Disabled;
    }
    if (held_ || (toggle_mode_ && pressed_)) {
        return ButtonState::Pressed;
    }
    if (hovered()) {
        return ButtonState::Hover;
    }
    return ButtonState::Normal;
}

void BaseButton::emit() {
    if (toggle_mode_) {
        pressed_ = !pressed_;
        if (on_toggled) {
            on_toggled(pressed_);
        }
    }
    button_pressed();
    if (on_pressed) {
        on_pressed();
    }
}

void BaseButton::button_pressed() {}

bool BaseButton::gui_input(const Event& event) {
    if (disabled_) {
        return event.kind == EventKind::MouseButton;
    }
    switch (event.kind) {
    case EventKind::MouseButton: {
        if (event.button != MouseButton::left) {
            return false;
        }
        if (event.pressed) {
            held_ = true;
            grab_focus();
            return true;
        }
        const bool inside = has_point(event.local);
        held_ = false;
        if (inside) {
            emit();
        }
        return true;
    }
    case EventKind::Key: {
        if (!has_focus()) {
            return false;
        }
        if (event.key != Key::space && event.key != Key::enter) {
            return false;
        }
        if (event.pressed) {
            held_ = true;
        } else {
            held_ = false;
            emit();
        }
        return true;
    }
    case EventKind::MouseMotion:
    case EventKind::MouseWheel:
    case EventKind::Text:
        return false;
    }
    return false;
}

void BaseButton::mouse_exited() {
    held_ = false;
}

void BaseButton::focus_exited() {
    held_ = false;
}

Button::Button() = default;

Button::Button(std::string text) : text_{std::move(text)} {}

void Button::collect_theme_types(std::vector<std::string_view>& out) const {
    out.emplace_back("Button");
    BaseButton::collect_theme_types(out);
}

void Button::set_text(std::string text) {
    if (text_ == text) {
        return;
    }
    text_ = std::move(text);
    update_minimum_size();
}

const std::string& Button::text() const noexcept {
    return text_;
}

void Button::set_icon(TextureId icon, Vec2 size) {
    icon_ = icon;
    icon_size_ = size;
    update_minimum_size();
}

void Button::set_horizontal_alignment(HorizontalAlignment alignment) {
    horizontal_ = alignment;
}

std::string_view Button::style_name() const {
    switch (state()) {
    case ButtonState::Disabled:
        return "disabled";
    case ButtonState::Pressed:
        return "pressed";
    case ButtonState::Hover:
        return "hover";
    case ButtonState::Normal:
        return "normal";
    }
    return "normal";
}

std::string_view Button::color_name() const {
    switch (state()) {
    case ButtonState::Disabled:
        return "font_disabled_color";
    case ButtonState::Pressed:
        return "font_pressed_color";
    case ButtonState::Hover:
        return "font_hover_color";
    case ButtonState::Normal:
        return "font_color";
    }
    return "font_color";
}

Vec2 Button::get_minimum_size() const {
    const float font_size = theme_font_size("font_size");
    const Vec2 measured = canvas().measure_text(text_, font_size);
    Vec2 content = measured;
    if (icon_ != no_texture) {
        content.x += icon_size_.x;
        content.y = std::max(content.y, icon_size_.y);
        if (!text_.empty()) {
            content.x += theme_constant("h_separation");
        }
    }
    return content + theme_stylebox("normal").content_margins.size();
}

void Button::draw(Canvas& canvas) const {
    const Color4 tint = effective_modulate();
    const Rect2 area{{}, size()};
    theme_stylebox(style_name()).draw(canvas, area, tint);
    if (has_focus()) {
        theme_stylebox("focus").draw(canvas, area, tint);
    }

    const Rect2 content = theme_stylebox(style_name()).content_rect(area);
    const float font_size = theme_font_size("font_size");
    const Vec2 measured = canvas.measure_text(text_, font_size);
    const float separation = (icon_ != no_texture && !text_.empty())
                                 ? theme_constant("h_separation")
                                 : 0.0F;
    const float used =
        measured.x + separation + (icon_ != no_texture ? icon_size_.x : 0.0F);

    float x = content.position.x;
    switch (horizontal_) {
    case HorizontalAlignment::Left:
        break;
    case HorizontalAlignment::Center:
        x += (content.size.x - used) * 0.5F;
        break;
    case HorizontalAlignment::Right:
        x += content.size.x - used;
        break;
    }

    if (icon_ != no_texture) {
        const Rect2 icon_rect{
            {x, content.position.y + (content.size.y - icon_size_.y) * 0.5F},
            icon_size_};
        canvas.fill_texture_rect(icon_rect, icon_,
                                 Rect2{{0.0F, 0.0F}, {1.0F, 1.0F}}, tint);
        x += icon_size_.x + separation;
    }

    if (text_.empty()) {
        return;
    }
    const float y = content.position.y + (content.size.y - measured.y) * 0.5F;
    canvas.draw_text({x, y}, text_, font_size,
                     modulated(theme_color(color_name()), tint));
}

CheckBox::CheckBox() {
    set_toggle_mode(true);
}

CheckBox::CheckBox(std::string text) : text_{std::move(text)} {
    set_toggle_mode(true);
}

void CheckBox::collect_theme_types(std::vector<std::string_view>& out) const {
    out.emplace_back("CheckBox");
    BaseButton::collect_theme_types(out);
}

void CheckBox::set_text(std::string text) {
    if (text_ == text) {
        return;
    }
    text_ = std::move(text);
    update_minimum_size();
}

const std::string& CheckBox::text() const noexcept {
    return text_;
}

Vec2 CheckBox::get_minimum_size() const {
    const float font_size = theme_font_size("font_size");
    const float box = theme_constant("box_size");
    const Vec2 measured = canvas().measure_text(text_, font_size);
    Vec2 content{box, std::max(box, measured.y)};
    if (!text_.empty()) {
        content.x += theme_constant("h_separation") + measured.x;
    }
    return content + theme_stylebox("normal").content_margins.size();
}

void CheckBox::draw(Canvas& canvas) const {
    const Color4 tint = effective_modulate();
    const Rect2 area{{}, size()};
    const StyleBox& normal = theme_stylebox("normal");
    normal.draw(canvas, area, tint);
    if (has_focus()) {
        theme_stylebox("focus").draw(canvas, area, tint);
    }

    const Rect2 content = normal.content_rect(area);
    const float box = theme_constant("box_size");
    const Rect2 box_rect{{content.position.x,
                          content.position.y + (content.size.y - box) * 0.5F},
                         {box, box}};
    canvas.fill_rect(box_rect, modulated(theme_color("box_color"), tint), 3.0F);
    canvas.stroke_rect(box_rect,
                       modulated(theme_color("box_border_color"), tint),
                       Stroke{1.0F, 3.0F});
    if (pressed()) {
        const Rect2 mark = grow(box_rect, -box * 0.25F);
        canvas.fill_rect(mark, modulated(theme_color("check_color"), tint),
                         2.0F);
    }

    if (text_.empty()) {
        return;
    }
    const float font_size = theme_font_size("font_size");
    const Vec2 measured = canvas.measure_text(text_, font_size);
    const std::string_view color_key =
        disabled() ? "font_disabled_color" : "font_color";
    canvas.draw_text(
        {box_rect.right() + theme_constant("h_separation"),
         content.position.y + (content.size.y - measured.y) * 0.5F},
        text_, font_size, modulated(theme_color(color_key), tint));
}

} // namespace voxel::ui
