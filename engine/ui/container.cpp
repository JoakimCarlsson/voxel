#include <algorithm>
#include <voxel/ui_container.hpp>

namespace voxel::ui {

Container::Container() {
    set_mouse_filter(MouseFilter::Pass);
}

void Container::collect_theme_types(std::vector<std::string_view>& out) const {
    out.emplace_back("Container");
    Control::collect_theme_types(out);
}

std::vector<Control*> Container::sortable_children() const {
    std::vector<Control*> result;
    result.reserve(children().size());
    for (const std::unique_ptr<Control>& child : children()) {
        if (child->visible() && !child->top_level()) {
            result.push_back(child.get());
        }
    }
    return result;
}

void Container::layout_children() {
    sort_children();
}

void Container::fit_child_in_rect(Control& child, const Rect2& rect) const {
    const Vec2 minimum = child.combined_minimum_size();
    Rect2 target = rect;

    if (!has_flag(child.h_size_flags(), SizeFlags::Fill)) {
        const float width = std::min(std::max(minimum.x, 0.0F), rect.size.x);
        target.size.x = std::max(width, minimum.x);
        if (has_flag(child.h_size_flags(), SizeFlags::ShrinkEnd)) {
            target.position.x += rect.size.x - target.size.x;
        } else if (has_flag(child.h_size_flags(), SizeFlags::ShrinkCenter)) {
            target.position.x += (rect.size.x - target.size.x) * 0.5F;
        }
    }

    if (!has_flag(child.v_size_flags(), SizeFlags::Fill)) {
        const float height = std::min(std::max(minimum.y, 0.0F), rect.size.y);
        target.size.y = std::max(height, minimum.y);
        if (has_flag(child.v_size_flags(), SizeFlags::ShrinkEnd)) {
            target.position.y += rect.size.y - target.size.y;
        } else if (has_flag(child.v_size_flags(), SizeFlags::ShrinkCenter)) {
            target.position.y += (rect.size.y - target.size.y) * 0.5F;
        }
    }

    child.set_rect(target);
}

BoxContainer::BoxContainer(bool vertical) : vertical_{vertical} {}

void BoxContainer::collect_theme_types(
    std::vector<std::string_view>& out) const {
    out.emplace_back("BoxContainer");
    Container::collect_theme_types(out);
}

void BoxContainer::set_vertical(bool vertical) {
    if (vertical_ == vertical) {
        return;
    }
    vertical_ = vertical;
    update_minimum_size();
}

bool BoxContainer::vertical() const noexcept {
    return vertical_;
}

Vec2 BoxContainer::get_minimum_size() const {
    const std::vector<Control*> entries = sortable_children();
    const float separation = theme_constant("separation");
    Vec2 result{};
    for (std::size_t index = 0; index < entries.size(); ++index) {
        const Vec2 minimum = entries[index]->combined_minimum_size();
        if (vertical_) {
            result.x = std::max(result.x, minimum.x);
            result.y += minimum.y;
            if (index + 1 < entries.size()) {
                result.y += separation;
            }
        } else {
            result.y = std::max(result.y, minimum.y);
            result.x += minimum.x;
            if (index + 1 < entries.size()) {
                result.x += separation;
            }
        }
    }
    return result;
}

void BoxContainer::sort_children() {
    const std::vector<Control*> entries = sortable_children();
    if (entries.empty()) {
        return;
    }
    const float separation = theme_constant("separation");
    const float extent = vertical_ ? size().y : size().x;
    const float cross = vertical_ ? size().x : size().y;

    float used = separation * static_cast<float>(entries.size() - 1);
    float total_ratio = 0.0F;
    for (const Control* child : entries) {
        const Vec2 minimum = child->combined_minimum_size();
        used += vertical_ ? minimum.y : minimum.x;
        const SizeFlags flags =
            vertical_ ? child->v_size_flags() : child->h_size_flags();
        if (has_flag(flags, SizeFlags::Expand)) {
            total_ratio += child->stretch_ratio();
        }
    }

    const float remaining = std::max(extent - used, 0.0F);
    float cursor = 0.0F;
    for (std::size_t index = 0; index < entries.size(); ++index) {
        Control* child = entries[index];
        const Vec2 minimum = child->combined_minimum_size();
        float length = vertical_ ? minimum.y : minimum.x;
        const SizeFlags flags =
            vertical_ ? child->v_size_flags() : child->h_size_flags();
        if (has_flag(flags, SizeFlags::Expand) && total_ratio > 0.0F) {
            length += remaining * (child->stretch_ratio() / total_ratio);
        }
        const Rect2 slot = vertical_ ? Rect2{{0.0F, cursor}, {cross, length}}
                                     : Rect2{{cursor, 0.0F}, {length, cross}};
        fit_child_in_rect(*child, slot);
        cursor += length;
        if (index + 1 < entries.size()) {
            cursor += separation;
        }
    }
}

VBoxContainer::VBoxContainer() : BoxContainer{true} {}

void VBoxContainer::collect_theme_types(
    std::vector<std::string_view>& out) const {
    out.emplace_back("VBoxContainer");
    BoxContainer::collect_theme_types(out);
}

HBoxContainer::HBoxContainer() : BoxContainer{false} {}

void HBoxContainer::collect_theme_types(
    std::vector<std::string_view>& out) const {
    out.emplace_back("HBoxContainer");
    BoxContainer::collect_theme_types(out);
}

MarginContainer::MarginContainer() = default;

void MarginContainer::collect_theme_types(
    std::vector<std::string_view>& out) const {
    out.emplace_back("MarginContainer");
    Container::collect_theme_types(out);
}

Margins MarginContainer::margins() const {
    return Margins{theme_constant("margin_left"), theme_constant("margin_top"),
                   theme_constant("margin_right"),
                   theme_constant("margin_bottom")};
}

Vec2 MarginContainer::get_minimum_size() const {
    Vec2 result{};
    for (const Control* child : sortable_children()) {
        result = max(result, child->combined_minimum_size());
    }
    return result + margins().size();
}

void MarginContainer::sort_children() {
    const Margins margin = margins();
    const Rect2 slot{{margin.left, margin.top},
                     max(size() - margin.size(), Vec2{})};
    for (Control* child : sortable_children()) {
        fit_child_in_rect(*child, slot);
    }
}

CenterContainer::CenterContainer() = default;

void CenterContainer::collect_theme_types(
    std::vector<std::string_view>& out) const {
    out.emplace_back("CenterContainer");
    Container::collect_theme_types(out);
}

Vec2 CenterContainer::get_minimum_size() const {
    Vec2 result{};
    for (const Control* child : sortable_children()) {
        result = max(result, child->combined_minimum_size());
    }
    return result;
}

void CenterContainer::sort_children() {
    for (Control* child : sortable_children()) {
        const Vec2 minimum = child->combined_minimum_size();
        const Vec2 position = (size() - minimum) * 0.5F;
        child->set_rect(Rect2{position, minimum});
    }
}

PanelContainer::PanelContainer() = default;

void PanelContainer::collect_theme_types(
    std::vector<std::string_view>& out) const {
    out.emplace_back("PanelContainer");
    Container::collect_theme_types(out);
}

Vec2 PanelContainer::get_minimum_size() const {
    Vec2 result{};
    for (const Control* child : sortable_children()) {
        result = max(result, child->combined_minimum_size());
    }
    return result + theme_stylebox("panel").content_margins.size();
}

void PanelContainer::draw(Canvas& canvas) const {
    theme_stylebox("panel").draw(canvas, Rect2{{}, size()},
                                 effective_modulate());
}

void PanelContainer::sort_children() {
    const Rect2 slot = theme_stylebox("panel").content_rect(Rect2{{}, size()});
    for (Control* child : sortable_children()) {
        fit_child_in_rect(*child, slot);
    }
}

GridContainer::GridContainer() = default;

void GridContainer::collect_theme_types(
    std::vector<std::string_view>& out) const {
    out.emplace_back("GridContainer");
    Container::collect_theme_types(out);
}

void GridContainer::set_columns(std::uint32_t columns) {
    const std::uint32_t target = std::max(columns, 1U);
    if (columns_ == target) {
        return;
    }
    columns_ = target;
    update_minimum_size();
}

std::uint32_t GridContainer::columns() const noexcept {
    return columns_;
}

GridMetrics GridContainer::measure() const {
    const std::vector<Control*> entries = sortable_children();
    GridMetrics metrics;
    metrics.columns.assign(columns_, 0.0F);
    for (std::size_t index = 0; index < entries.size(); ++index) {
        const std::size_t column = index % columns_;
        const std::size_t row = index / columns_;
        if (metrics.rows.size() <= row) {
            metrics.rows.push_back(0.0F);
        }
        const Vec2 minimum = entries[index]->combined_minimum_size();
        metrics.columns[column] = std::max(metrics.columns[column], minimum.x);
        metrics.rows[row] = std::max(metrics.rows[row], minimum.y);
    }
    return metrics;
}

Vec2 GridContainer::get_minimum_size() const {
    const GridMetrics metrics = measure();
    const std::vector<float>& column_widths = metrics.columns;
    const std::vector<float>& row_heights = metrics.rows;
    const float horizontal = theme_constant("h_separation");
    const float vertical = theme_constant("v_separation");

    Vec2 result{};
    for (const float width : column_widths) {
        result.x += width;
    }
    for (const float height : row_heights) {
        result.y += height;
    }
    if (!column_widths.empty()) {
        result.x += horizontal * static_cast<float>(column_widths.size() - 1);
    }
    if (!row_heights.empty()) {
        result.y += vertical * static_cast<float>(row_heights.size() - 1);
    }
    return result;
}

void GridContainer::sort_children() {
    const std::vector<Control*> entries = sortable_children();
    if (entries.empty()) {
        return;
    }
    GridMetrics metrics = measure();
    std::vector<float>& column_widths = metrics.columns;
    std::vector<float>& row_heights = metrics.rows;
    const float horizontal = theme_constant("h_separation");
    const float vertical = theme_constant("v_separation");

    const Vec2 minimum = get_minimum_size();
    const Vec2 extra = max(size() - minimum, Vec2{});
    if (!column_widths.empty() && extra.x > 0.0F) {
        const float share = extra.x / static_cast<float>(column_widths.size());
        for (float& width : column_widths) {
            width += share;
        }
    }
    if (!row_heights.empty() && extra.y > 0.0F) {
        const float share = extra.y / static_cast<float>(row_heights.size());
        for (float& height : row_heights) {
            height += share;
        }
    }

    for (std::size_t index = 0; index < entries.size(); ++index) {
        const std::size_t column = index % columns_;
        const std::size_t row = index / columns_;
        float x = 0.0F;
        for (std::size_t i = 0; i < column; ++i) {
            x += column_widths[i] + horizontal;
        }
        float y = 0.0F;
        for (std::size_t i = 0; i < row; ++i) {
            y += row_heights[i] + vertical;
        }
        fit_child_in_rect(
            *entries[index],
            Rect2{{x, y}, {column_widths[column], row_heights[row]}});
    }
}

} // namespace voxel::ui
