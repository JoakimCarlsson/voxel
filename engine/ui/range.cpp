#include <algorithm>
#include <cmath>
#include <string>
#include <voxel/ui_range.hpp>

namespace voxel::ui {

Range::Range() {
    set_mouse_filter(MouseFilter::Stop);
}

void Range::collect_theme_types(std::vector<std::string_view>& out) const {
    out.emplace_back("Range");
    Control::collect_theme_types(out);
}

double Range::clamp_value(double value) const {
    const double upper = std::max(minimum_, maximum_ - page_);
    double result = std::clamp(value, minimum_, upper);
    if (step_ > 0.0) {
        result = minimum_ + std::round((result - minimum_) / step_) * step_;
        result = std::clamp(result, minimum_, upper);
    }
    return result;
}

void Range::set_minimum(double value) {
    minimum_ = value;
    maximum_ = std::max(maximum_, minimum_);
    set_value(value_);
}

void Range::set_maximum(double value) {
    maximum_ = std::max(value, minimum_);
    set_value(value_);
}

void Range::set_step(double value) {
    step_ = std::max(value, 0.0);
    set_value(value_);
}

void Range::set_page(double value) {
    page_ = std::max(value, 0.0);
    set_value(value_);
}

void Range::set_value(double value) {
    const double target = clamp_value(value);
    if (value_ == target) {
        return;
    }
    value_ = target;
    value_changed(value_);
    if (on_value_changed) {
        on_value_changed(value_);
    }
}

void Range::set_ratio(double ratio) {
    const double span = std::max(maximum_ - page_ - minimum_, 0.0);
    set_value(minimum_ + std::clamp(ratio, 0.0, 1.0) * span);
}

double Range::minimum() const noexcept {
    return minimum_;
}

double Range::maximum() const noexcept {
    return maximum_;
}

double Range::step() const noexcept {
    return step_;
}

double Range::page() const noexcept {
    return page_;
}

double Range::value() const noexcept {
    return value_;
}

double Range::ratio() const noexcept {
    const double span = maximum_ - page_ - minimum_;
    if (span <= 0.0) {
        return 0.0;
    }
    return std::clamp((value_ - minimum_) / span, 0.0, 1.0);
}

void Range::value_changed(double value) {
    static_cast<void>(value);
}

ProgressBar::ProgressBar() {
    set_mouse_filter(MouseFilter::Ignore);
    set_step(1.0);
}

void ProgressBar::collect_theme_types(
    std::vector<std::string_view>& out) const {
    out.emplace_back("ProgressBar");
    Range::collect_theme_types(out);
}

Vec2 ProgressBar::get_minimum_size() const {
    Vec2 result = theme_stylebox("background").minimum_size();
    result.y = std::max(result.y, theme_constant("minimum_height"));
    if (show_percentage_) {
        const float font_size = theme_font_size("font_size");
        result.y = std::max(result.y, canvas().metrics(font_size).line_height);
    }
    return result;
}

void ProgressBar::set_fill_mode(FillMode mode) {
    fill_ = mode;
}

FillMode ProgressBar::fill_mode() const noexcept {
    return fill_;
}

void ProgressBar::set_show_percentage(bool show) {
    show_percentage_ = show;
    update_minimum_size();
}

bool ProgressBar::show_percentage() const noexcept {
    return show_percentage_;
}

void ProgressBar::draw(Canvas& canvas) const {
    const Color4 tint = effective_modulate();
    const Rect2 area{{}, size()};
    theme_stylebox("background").draw(canvas, area, tint);

    const auto amount = static_cast<float>(ratio());
    if (amount > 0.0F) {
        Rect2 filled = area;
        switch (fill_) {
        case FillMode::BeginToEnd:
            filled.size.x = area.size.x * amount;
            break;
        case FillMode::EndToBegin:
            filled.size.x = area.size.x * amount;
            filled.position.x = area.size.x - filled.size.x;
            break;
        case FillMode::TopToBottom:
            filled.size.y = area.size.y * amount;
            break;
        case FillMode::BottomToTop:
            filled.size.y = area.size.y * amount;
            filled.position.y = area.size.y - filled.size.y;
            break;
        }
        theme_stylebox("fill").draw(canvas, filled, tint);
    }

    if (!show_percentage_) {
        return;
    }
    const float font_size = theme_font_size("font_size");
    const std::string text =
        std::to_string(static_cast<int>(std::round(ratio() * 100.0))) + "%";
    const Vec2 measured = canvas.measure_text(text, font_size);
    const Vec2 position{(size().x - measured.x) * 0.5F,
                        (size().y - measured.y) * 0.5F};
    canvas.draw_text(position, text, font_size,
                     modulated(theme_color("font_color"), tint));
}

Slider::Slider(bool vertical) : vertical_{vertical} {
    set_focus_mode(FocusMode::All);
    set_mouse_filter(MouseFilter::Stop);
    set_step(1.0);
}

void Slider::collect_theme_types(std::vector<std::string_view>& out) const {
    out.emplace_back("Slider");
    Range::collect_theme_types(out);
}

void Slider::set_vertical(bool vertical) {
    vertical_ = vertical;
    update_minimum_size();
}

bool Slider::vertical() const noexcept {
    return vertical_;
}

float Slider::grabber_size() const {
    return theme_constant("grabber_size");
}

Vec2 Slider::get_minimum_size() const {
    const float grabber = grabber_size();
    return vertical_ ? Vec2{grabber, grabber * 2.0F}
                     : Vec2{grabber * 2.0F, grabber};
}

Rect2 Slider::grabber_rect() const {
    const float grabber = grabber_size();
    const auto amount = static_cast<float>(ratio());
    if (vertical_) {
        const float travel = std::max(size().y - grabber, 0.0F);
        const float y = travel * (1.0F - amount);
        return Rect2{{(size().x - grabber) * 0.5F, y}, {grabber, grabber}};
    }
    const float travel = std::max(size().x - grabber, 0.0F);
    return Rect2{{travel * amount, (size().y - grabber) * 0.5F},
                 {grabber, grabber}};
}

void Slider::draw(Canvas& canvas) const {
    const Color4 tint = effective_modulate();
    const float thickness = theme_constant("thickness");
    const float grabber = grabber_size();
    Rect2 track;
    if (vertical_) {
        track = Rect2{{(size().x - thickness) * 0.5F, grabber * 0.5F},
                      {thickness, std::max(size().y - grabber, 0.0F)}};
    } else {
        track = Rect2{{grabber * 0.5F, (size().y - thickness) * 0.5F},
                      {std::max(size().x - grabber, 0.0F), thickness}};
    }
    theme_stylebox("slider").draw(canvas, track, tint);

    Rect2 filled = track;
    const auto amount = static_cast<float>(ratio());
    if (vertical_) {
        filled.size.y = track.size.y * amount;
        filled.position.y = track.position.y + track.size.y - filled.size.y;
    } else {
        filled.size.x = track.size.x * amount;
    }
    theme_stylebox("grabber_area").draw(canvas, filled, tint);

    const Color4 knob = hovered() || grabbing_
                            ? theme_color("grabber_hover_color")
                            : theme_color("grabber_color");
    const Rect2 knob_rect = grabber_rect();
    canvas.fill_rect(knob_rect, modulated(knob, tint), knob_rect.size.x * 0.5F);
}

void Slider::set_from_position(Vec2 local) {
    const float grabber = grabber_size();
    if (vertical_) {
        const float travel = std::max(size().y - grabber, 1.0F);
        const float position =
            std::clamp(local.y - grabber * 0.5F, 0.0F, travel);
        set_ratio(1.0 - static_cast<double>(position / travel));
        return;
    }
    const float travel = std::max(size().x - grabber, 1.0F);
    const float position = std::clamp(local.x - grabber * 0.5F, 0.0F, travel);
    set_ratio(static_cast<double>(position / travel));
}

bool Slider::gui_input(const Event& event) {
    switch (event.kind) {
    case EventKind::MouseButton:
        if (event.button != MouseButton::left) {
            return false;
        }
        if (event.pressed) {
            grabbing_ = true;
            grab_focus();
            set_from_position(event.local);
        } else {
            grabbing_ = false;
        }
        return true;
    case EventKind::MouseMotion:
        if (!grabbing_) {
            return false;
        }
        set_from_position(event.local);
        return true;
    case EventKind::MouseWheel: {
        const double amount = step() > 0.0 ? step() : 1.0;
        set_value(value() + static_cast<double>(event.wheel.y) * amount);
        return true;
    }
    case EventKind::Key: {
        if (!event.pressed) {
            return false;
        }
        const double amount = step() > 0.0 ? step() : 1.0;
        const bool decrease =
            vertical_ ? event.key == Key::down : event.key == Key::left;
        const bool increase =
            vertical_ ? event.key == Key::up : event.key == Key::right;
        if (decrease) {
            set_value(value() - amount);
            return true;
        }
        if (increase) {
            set_value(value() + amount);
            return true;
        }
        return false;
    }
    case EventKind::Text:
        return false;
    }
    return false;
}

ScrollBar::ScrollBar(bool vertical) : vertical_{vertical} {
    set_mouse_filter(MouseFilter::Stop);
    set_step(1.0);
}

void ScrollBar::collect_theme_types(std::vector<std::string_view>& out) const {
    out.emplace_back("ScrollBar");
    Range::collect_theme_types(out);
}

bool ScrollBar::vertical() const noexcept {
    return vertical_;
}

Vec2 ScrollBar::get_minimum_size() const {
    const float thickness = theme_constant("thickness");
    return vertical_ ? Vec2{thickness, thickness * 2.0F}
                     : Vec2{thickness * 2.0F, thickness};
}

Rect2 ScrollBar::grabber_rect() const {
    const float extent = vertical_ ? size().y : size().x;
    const double span = maximum() - minimum();
    const double visible = page() > 0.0 ? page() : span;
    const float proportion =
        span > 0.0 ? static_cast<float>(std::clamp(visible / span, 0.0, 1.0))
                   : 1.0F;
    const float minimum_grabber =
        std::min(theme_constant("minimum_grabber"), extent);
    const float length = std::max(extent * proportion, minimum_grabber);
    const float travel = std::max(extent - length, 0.0F);
    const auto amount = static_cast<float>(ratio());
    const float offset = travel * amount;
    return vertical_ ? Rect2{{0.0F, offset}, {size().x, length}}
                     : Rect2{{offset, 0.0F}, {length, size().y}};
}

void ScrollBar::draw(Canvas& canvas) const {
    const Color4 tint = effective_modulate();
    theme_stylebox("scroll").draw(canvas, Rect2{{}, size()}, tint);
    const std::string_view style =
        hovered() || grabbing_ ? "grabber_hover" : "grabber";
    theme_stylebox(style).draw(canvas, grabber_rect(), tint);
}

void ScrollBar::set_from_position(Vec2 local) {
    const Rect2 grabber = grabber_rect();
    const float extent = vertical_ ? size().y : size().x;
    const float length = vertical_ ? grabber.size.y : grabber.size.x;
    const float travel = std::max(extent - length, 1.0F);
    const float cursor = vertical_ ? local.y : local.x;
    set_ratio(static_cast<double>(
        std::clamp((cursor - grab_offset_) / travel, 0.0F, 1.0F)));
}

bool ScrollBar::gui_input(const Event& event) {
    switch (event.kind) {
    case EventKind::MouseButton: {
        if (event.button != MouseButton::left) {
            return false;
        }
        if (!event.pressed) {
            grabbing_ = false;
            return true;
        }
        const Rect2 grabber = grabber_rect();
        if (grabber.contains(event.local)) {
            grab_offset_ = vertical_ ? event.local.y - grabber.position.y
                                     : event.local.x - grabber.position.x;
        } else {
            grab_offset_ =
                vertical_ ? grabber.size.y * 0.5F : grabber.size.x * 0.5F;
            set_from_position(event.local);
        }
        grabbing_ = true;
        return true;
    }
    case EventKind::MouseMotion:
        if (!grabbing_) {
            return false;
        }
        set_from_position(event.local);
        return true;
    case EventKind::MouseWheel:
    case EventKind::Key:
    case EventKind::Text:
        return false;
    }
    return false;
}

} // namespace voxel::ui
