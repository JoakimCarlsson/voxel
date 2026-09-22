#include <algorithm>
#include <utility>
#include <voxel/ui.hpp>
#include <voxel/ui_popup.hpp>

namespace voxel::ui {
namespace {

constexpr std::size_t no_item = static_cast<std::size_t>(-1);
constexpr float separator_height = 9.0F;

} // namespace

Popup::Popup() {
    set_visible(false);
    set_mouse_filter(MouseFilter::Stop);
}

void Popup::collect_theme_types(std::vector<std::string_view>& out) const {
    out.emplace_back("Popup");
    Container::collect_theme_types(out);
}

bool Popup::top_level() const noexcept {
    return true;
}

Vec2 Popup::get_minimum_size() const {
    Vec2 content{};
    for (const Control* child : sortable_children()) {
        content = max(content, child->combined_minimum_size());
    }
    return content + theme_stylebox("panel").content_margins.size();
}

void Popup::draw(Canvas& canvas) const {
    theme_stylebox("panel").draw(canvas, Rect2{{}, size()},
                                 effective_modulate());
}

void Popup::sort_children() {
    const Rect2 slot = theme_stylebox("panel").content_rect(Rect2{{}, size()});
    for (Control* child : sortable_children()) {
        fit_child_in_rect(*child, slot);
    }
}

void Popup::popup_at(Vec2 position) {
    if (ui() != nullptr) {
        ui()->open_popup(*this, position);
    }
}

void Popup::close() {
    if (ui() != nullptr) {
        ui()->close_popup(*this);
    }
}

bool Popup::open() const noexcept {
    return open_;
}

void Popup::set_close_on_outside_click(bool close) {
    close_on_outside_ = close;
}

bool Popup::close_on_outside_click() const noexcept {
    return close_on_outside_;
}

PopupMenu::PopupMenu() = default;

void PopupMenu::collect_theme_types(std::vector<std::string_view>& out) const {
    out.emplace_back("PopupMenu");
    Popup::collect_theme_types(out);
}

void PopupMenu::add_item(std::string label, std::string shortcut) {
    items_.push_back(PopupItem{std::move(label), std::move(shortcut)});
    update_minimum_size();
}

void PopupMenu::add_check_item(std::string label, bool checked) {
    PopupItem item;
    item.label = std::move(label);
    item.checkable = true;
    item.checked = checked;
    items_.push_back(std::move(item));
    update_minimum_size();
}

void PopupMenu::add_separator() {
    PopupItem item;
    item.separator = true;
    items_.push_back(std::move(item));
    update_minimum_size();
}

void PopupMenu::clear_items() {
    items_.clear();
    hovered_item_ = no_item;
    update_minimum_size();
}

void PopupMenu::set_item_disabled(std::size_t index, bool disabled) {
    if (index < items_.size()) {
        items_[index].disabled = disabled;
    }
}

void PopupMenu::set_item_checked(std::size_t index, bool checked) {
    if (index < items_.size()) {
        items_[index].checked = checked;
    }
}

bool PopupMenu::item_checked(std::size_t index) const {
    return index < items_.size() && items_[index].checked;
}

std::size_t PopupMenu::item_count() const noexcept {
    return items_.size();
}

float PopupMenu::item_height(const PopupItem& item) const {
    if (item.separator) {
        return separator_height;
    }
    const float font_size = theme_font_size("font_size");
    return canvas().metrics(font_size).line_height +
           theme_constant("v_separation");
}

Vec2 PopupMenu::get_minimum_size() const {
    const float font_size = theme_font_size("font_size");
    const float separation = theme_constant("h_separation");
    const float padding = theme_constant("item_padding");
    const Canvas& target = canvas();

    Vec2 content{};
    for (const PopupItem& item : items_) {
        content.y += item_height(item);
        if (item.separator) {
            continue;
        }
        float width = target.measure_text(item.label, font_size).x;
        if (!item.shortcut.empty()) {
            width +=
                separation + target.measure_text(item.shortcut, font_size).x;
        }
        if (item.checkable) {
            width += separation;
        }
        content.x = std::max(content.x, width + padding * 2.0F);
    }
    return content + theme_stylebox("panel").content_margins.size();
}

std::size_t PopupMenu::item_at(Vec2 local) const {
    const Rect2 content =
        theme_stylebox("panel").content_rect(Rect2{{}, size()});
    float y = content.position.y;
    for (std::size_t index = 0; index < items_.size(); ++index) {
        const float height = item_height(items_[index]);
        if (local.y >= y && local.y < y + height) {
            return items_[index].separator ? no_item : index;
        }
        y += height;
    }
    return no_item;
}

void PopupMenu::draw(Canvas& canvas) const {
    Popup::draw(canvas);

    const Color4 tint = effective_modulate();
    const float font_size = theme_font_size("font_size");
    const float padding = theme_constant("item_padding");
    const Rect2 content =
        theme_stylebox("panel").content_rect(Rect2{{}, size()});

    float y = content.position.y;
    for (std::size_t index = 0; index < items_.size(); ++index) {
        const PopupItem& item = items_[index];
        const float height = item_height(item);
        const Rect2 row{{content.position.x, y}, {content.size.x, height}};

        if (item.separator) {
            const float middle = row.center().y;
            canvas.draw_line(Segment{{row.left() + padding, middle},
                                     {row.right() - padding, middle}},
                             modulated(theme_color("separator_color"), tint),
                             1.0F);
            y += height;
            continue;
        }

        if (index == hovered_item_ && !item.disabled) {
            theme_stylebox("hover").draw(canvas, row, tint);
        }

        const Color4 color = item.disabled ? theme_color("font_disabled_color")
                                           : theme_color("font_color");
        const Vec2 measured = canvas.measure_text(item.label, font_size);
        const float text_y = y + (height - measured.y) * 0.5F;
        canvas.draw_text({row.left() + padding, text_y}, item.label, font_size,
                         modulated(color, tint));

        if (item.checkable && item.checked) {
            const float box = measured.y * 0.5F;
            canvas.fill_rect(
                Rect2{{row.right() - padding - box, text_y + box * 0.5F},
                      {box, box}},
                modulated(theme_color("check_color"), tint), 2.0F);
        } else if (!item.shortcut.empty()) {
            const Vec2 shortcut = canvas.measure_text(item.shortcut, font_size);
            canvas.draw_text(
                {row.right() - padding - shortcut.x, text_y}, item.shortcut,
                font_size, modulated(theme_color("font_shortcut_color"), tint));
        }
        y += height;
    }
}

void PopupMenu::mouse_exited() {
    hovered_item_ = no_item;
}

bool PopupMenu::gui_input(const Event& event) {
    switch (event.kind) {
    case EventKind::MouseMotion:
        hovered_item_ = item_at(event.local);
        return true;
    case EventKind::MouseButton: {
        if (event.button != MouseButton::left) {
            return false;
        }
        if (event.pressed) {
            return true;
        }
        const std::size_t index = item_at(event.local);
        if (index == no_item || items_[index].disabled) {
            return true;
        }
        if (items_[index].checkable) {
            items_[index].checked = !items_[index].checked;
        }
        if (on_item_selected) {
            on_item_selected(index);
        }
        close();
        return true;
    }
    case EventKind::MouseWheel:
    case EventKind::Key:
    case EventKind::Text:
        return false;
    }
    return false;
}

} // namespace voxel::ui
