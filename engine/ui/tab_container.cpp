#include <algorithm>
#include <utility>
#include <voxel/ui_tab_container.hpp>

namespace voxel::ui {

TabContainer::TabContainer() {
    set_mouse_filter(MouseFilter::Stop);
}

void TabContainer::collect_theme_types(
    std::vector<std::string_view>& out) const {
    out.emplace_back("TabContainer");
    Container::collect_theme_types(out);
}

std::size_t TabContainer::tab_count() const noexcept {
    std::size_t count = 0;
    for (const std::unique_ptr<Control>& child : children()) {
        if (!child->top_level()) {
            ++count;
        }
    }
    return count;
}

void TabContainer::set_tab_title(std::size_t index, std::string title) {
    if (titles_.size() <= index) {
        titles_.resize(index + 1);
    }
    titles_[index] = std::move(title);
    update_minimum_size();
}

const std::string& TabContainer::tab_title(std::size_t index) const {
    static const std::string empty;
    return index < titles_.size() ? titles_[index] : empty;
}

void TabContainer::set_current_tab(std::size_t index) {
    const std::size_t count = tab_count();
    if (count == 0) {
        current_ = 0;
        return;
    }
    const std::size_t target = std::min(index, count - 1);
    if (current_ == target) {
        return;
    }
    current_ = target;
    if (on_tab_changed) {
        on_tab_changed(current_);
    }
    queue_layout();
}

std::size_t TabContainer::current_tab() const noexcept {
    return current_;
}

float TabContainer::tab_bar_height() const {
    const float font_size = theme_font_size("font_size");
    const Margins content = theme_stylebox("tab_selected").content_margins;
    return canvas().metrics(font_size).line_height + content.size().y;
}

std::vector<Rect2> TabContainer::tab_rects() const {
    const float font_size = theme_font_size("font_size");
    const float separation = theme_constant("h_separation");
    const Margins content = theme_stylebox("tab_selected").content_margins;
    const float height = tab_bar_height();
    const Canvas& target = canvas();

    std::vector<Rect2> result;
    float x = 0.0F;
    const std::size_t count = tab_count();
    for (std::size_t index = 0; index < count; ++index) {
        const float width = target.measure_text(tab_title(index), font_size).x +
                            content.size().x;
        result.push_back(Rect2{{x, 0.0F}, {width, height}});
        x += width + separation;
    }
    return result;
}

Vec2 TabContainer::get_minimum_size() const {
    Vec2 content{};
    for (const Control* child : sortable_children()) {
        content = max(content, child->combined_minimum_size());
    }
    const Margins panel = theme_stylebox("panel").content_margins;
    content = content + panel.size();

    float bar_width = 0.0F;
    for (const Rect2& tab : tab_rects()) {
        bar_width = std::max(bar_width, tab.right());
    }
    return {std::max(content.x, bar_width), content.y + tab_bar_height()};
}

void TabContainer::sync_visibility() {
    std::size_t index = 0;
    for (const std::unique_ptr<Control>& child : children()) {
        if (child->top_level()) {
            continue;
        }
        child->set_visible(index == current_);
        ++index;
    }
}

void TabContainer::sort_children() {
    const std::size_t count = tab_count();
    if (count == 0) {
        return;
    }
    current_ = std::min(current_, count - 1);
    sync_visibility();

    const float bar = tab_bar_height();
    const Rect2 body{{0.0F, bar}, {size().x, std::max(size().y - bar, 0.0F)}};
    const Rect2 slot = theme_stylebox("panel").content_rect(body);

    std::size_t index = 0;
    for (const std::unique_ptr<Control>& child : children()) {
        if (child->top_level()) {
            continue;
        }
        if (index == current_) {
            fit_child_in_rect(*child, slot);
        }
        ++index;
    }
}

void TabContainer::draw(Canvas& canvas) const {
    const Color4 tint = effective_modulate();
    const float bar = tab_bar_height();
    const Rect2 body{{0.0F, bar}, {size().x, std::max(size().y - bar, 0.0F)}};
    theme_stylebox("panel").draw(canvas, body, tint);

    const float font_size = theme_font_size("font_size");
    const std::vector<Rect2> tabs = tab_rects();
    for (std::size_t index = 0; index < tabs.size(); ++index) {
        const bool selected = index == current_;
        const std::string_view style =
            selected ? "tab_selected" : "tab_unselected";
        theme_stylebox(style).draw(canvas, tabs[index], tint);

        const Color4 color = selected ? theme_color("font_selected_color")
                                      : theme_color("font_unselected_color");
        const Rect2 content = theme_stylebox(style).content_rect(tabs[index]);
        const Vec2 measured = canvas.measure_text(tab_title(index), font_size);
        canvas.draw_text(
            {content.position.x,
             content.position.y + (content.size.y - measured.y) * 0.5F},
            tab_title(index), font_size, modulated(color, tint));
    }
}

bool TabContainer::gui_input(const Event& event) {
    if (event.kind != EventKind::MouseButton || !event.pressed ||
        event.button != MouseButton::left) {
        return false;
    }
    const std::vector<Rect2> tabs = tab_rects();
    for (std::size_t index = 0; index < tabs.size(); ++index) {
        if (tabs[index].contains(event.local)) {
            set_current_tab(index);
            return true;
        }
    }
    return false;
}

} // namespace voxel::ui
