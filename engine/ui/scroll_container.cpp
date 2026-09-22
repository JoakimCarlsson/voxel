#include <algorithm>
#include <voxel/ui_scroll_container.hpp>

namespace voxel::ui {

ScrollContainer::ScrollContainer() {
    set_clip_contents(true);
    set_mouse_filter(MouseFilter::Stop);
    horizontal_ = &add<ScrollBar>(false);
    vertical_ = &add<ScrollBar>(true);
    horizontal_->set_name("horizontal_scroll");
    vertical_->set_name("vertical_scroll");
    horizontal_->on_value_changed = [this](double) { queue_layout(); };
    vertical_->on_value_changed = [this](double) { queue_layout(); };
}

void ScrollContainer::collect_theme_types(
    std::vector<std::string_view>& out) const {
    out.emplace_back("ScrollContainer");
    Container::collect_theme_types(out);
}

Control* ScrollContainer::content() const {
    for (const std::unique_ptr<Control>& child : children()) {
        if (child.get() == horizontal_ || child.get() == vertical_) {
            continue;
        }
        if (child->visible() && !child->top_level()) {
            return child.get();
        }
    }
    return nullptr;
}

void ScrollContainer::set_horizontal_scroll_enabled(bool enabled) {
    horizontal_enabled_ = enabled;
    queue_layout();
}

void ScrollContainer::set_vertical_scroll_enabled(bool enabled) {
    vertical_enabled_ = enabled;
    queue_layout();
}

bool ScrollContainer::horizontal_scroll_enabled() const noexcept {
    return horizontal_enabled_;
}

bool ScrollContainer::vertical_scroll_enabled() const noexcept {
    return vertical_enabled_;
}

void ScrollContainer::set_scroll(Vec2 scroll) {
    horizontal_->set_value(scroll.x);
    vertical_->set_value(scroll.y);
    queue_layout();
}

Vec2 ScrollContainer::scroll() const noexcept {
    return {static_cast<float>(horizontal_->value()),
            static_cast<float>(vertical_->value())};
}

ScrollBar& ScrollContainer::horizontal_bar() noexcept {
    return *horizontal_;
}

ScrollBar& ScrollContainer::vertical_bar() noexcept {
    return *vertical_;
}

Vec2 ScrollContainer::get_minimum_size() const {
    const Control* child = content();
    if (child == nullptr) {
        return {};
    }
    const Vec2 minimum = child->combined_minimum_size();
    return {horizontal_enabled_ ? 0.0F : minimum.x,
            vertical_enabled_ ? 0.0F : minimum.y};
}

void ScrollContainer::sort_children() {
    Control* child = content();
    const float thickness = vertical_->combined_minimum_size().x;

    if (child == nullptr) {
        horizontal_->set_visible(false);
        vertical_->set_visible(false);
        return;
    }

    const Vec2 minimum = child->combined_minimum_size();
    Vec2 viewport = size();

    const bool needs_vertical =
        vertical_enabled_ && minimum.y > viewport.y - 0.5F;
    if (needs_vertical) {
        viewport.x -= thickness;
    }
    const bool needs_horizontal =
        horizontal_enabled_ && minimum.x > viewport.x - 0.5F;
    if (needs_horizontal) {
        viewport.y -= thickness;
    }

    viewport = max(viewport, Vec2{});

    vertical_->set_visible(needs_vertical);
    horizontal_->set_visible(needs_horizontal);

    vertical_->set_minimum(0.0);
    vertical_->set_maximum(std::max(minimum.y, viewport.y));
    vertical_->set_page(viewport.y);
    horizontal_->set_minimum(0.0);
    horizontal_->set_maximum(std::max(minimum.x, viewport.x));
    horizontal_->set_page(viewport.x);

    if (needs_vertical) {
        vertical_->set_rect(Rect2{{viewport.x, 0.0F}, {thickness, viewport.y}});
    }
    if (needs_horizontal) {
        horizontal_->set_rect(
            Rect2{{0.0F, viewport.y}, {viewport.x, thickness}});
    }

    const Vec2 offset = scroll();
    const Vec2 extent{
        horizontal_enabled_ ? std::max(minimum.x, viewport.x) : viewport.x,
        vertical_enabled_ ? std::max(minimum.y, viewport.y) : viewport.y};
    child->set_rect(Rect2{{-offset.x, -offset.y}, extent});
}

void ScrollContainer::draw(Canvas& canvas) const {
    static_cast<void>(canvas);
}

bool ScrollContainer::gui_input(const Event& event) {
    if (event.kind != EventKind::MouseWheel) {
        return false;
    }
    const float step = std::max(theme_constant("wheel_step"), 1.0F);
    bool handled = false;
    if (vertical_->visible() && event.wheel.y != 0.0F) {
        vertical_->set_value(vertical_->value() -
                             static_cast<double>(event.wheel.y * step));
        handled = true;
    }
    if (horizontal_->visible() && event.wheel.x != 0.0F) {
        horizontal_->set_value(horizontal_->value() -
                               static_cast<double>(event.wheel.x * step));
        handled = true;
    }
    if (handled) {
        queue_layout();
    }
    return handled;
}

} // namespace voxel::ui
