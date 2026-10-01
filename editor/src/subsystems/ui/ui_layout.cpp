#include "subsystems/ui/ui_layout.hpp"

#include <algorithm>
#include <cmath>
#include <limits>

namespace voxel::editor {
namespace {

constexpr std::array<PresetChoice, 16> presets{
    PresetChoice{ui::LayoutPreset::TopLeft, "top_left", "Top left"},
    PresetChoice{ui::LayoutPreset::CenterTop, "center_top", "Centre top"},
    PresetChoice{ui::LayoutPreset::TopRight, "top_right", "Top right"},
    PresetChoice{ui::LayoutPreset::CenterLeft, "center_left", "Centre left"},
    PresetChoice{ui::LayoutPreset::Center, "center", "Centre"},
    PresetChoice{ui::LayoutPreset::CenterRight, "center_right", "Centre right"},
    PresetChoice{ui::LayoutPreset::BottomLeft, "bottom_left", "Bottom left"},
    PresetChoice{ui::LayoutPreset::CenterBottom, "center_bottom",
                 "Centre bottom"},
    PresetChoice{ui::LayoutPreset::BottomRight, "bottom_right", "Bottom right"},
    PresetChoice{ui::LayoutPreset::LeftWide, "left_wide", "Left wide"},
    PresetChoice{ui::LayoutPreset::TopWide, "top_wide", "Top wide"},
    PresetChoice{ui::LayoutPreset::RightWide, "right_wide", "Right wide"},
    PresetChoice{ui::LayoutPreset::BottomWide, "bottom_wide", "Bottom wide"},
    PresetChoice{ui::LayoutPreset::VCenterWide, "vcenter_wide", "Centre wide"},
    PresetChoice{ui::LayoutPreset::HCenterWide, "hcenter_wide", "Middle wide"},
    PresetChoice{ui::LayoutPreset::FullRect, "full_rect", "Full rect"},
};

constexpr std::array<std::string_view, side_count> anchor_keys{
    "anchor_left", "anchor_top", "anchor_right", "anchor_bottom"};
constexpr std::array<std::string_view, side_count> offset_keys{
    "offset_left", "offset_top", "offset_right", "offset_bottom"};

/**
 * @brief Picks the parent extent that a side's anchor scales.
 * @param parent_size Size of the parent.
 * @param side Side index; left and right use the width, top and bottom the
 * height.
 * @return The extent along that side's axis.
 */
[[nodiscard]] float axis_size(Vec2 parent_size, std::size_t side) noexcept {
    return side % 2 == 0 ? parent_size.x : parent_size.y;
}

} // namespace

std::span<const PresetChoice> preset_choices() noexcept {
    return presets;
}

Rect2 letterboxed_rect(Vec2 panel_position, Vec2 panel_size,
                       Vec2 reference) noexcept {
    if (reference.x <= 0.0F || reference.y <= 0.0F) {
        return Rect2{panel_position, panel_size};
    }
    const float scale =
        std::min(panel_size.x / reference.x, panel_size.y / reference.y);
    const Vec2 size = reference * scale;
    return Rect2{panel_position + ((panel_size - size) * 0.5F), size};
}

ControlLayout layout_of(const ComponentRecord& record) {
    ControlLayout layout;
    const std::string key =
        property_string(record, "preset", std::string{custom_preset});
    const auto found =
        std::ranges::find_if(presets, [&key](const PresetChoice& choice) {
            return choice.key == key;
        });
    if (found != presets.end()) {
        const ui::PresetAnchors anchors = ui::preset_anchors(found->preset);
        layout.anchors = {anchors.left, anchors.top, anchors.right,
                          anchors.bottom};
    } else {
        for (std::size_t side = 0; side < side_count; ++side) {
            layout.anchors.at(side) =
                property_float(record, anchor_keys.at(side));
        }
    }
    for (std::size_t side = 0; side < side_count; ++side) {
        layout.offsets.at(side) = property_float(record, offset_keys.at(side));
    }
    return layout;
}

void write_layout(ComponentRecord& record, const ControlLayout& layout,
                  std::string_view preset) {
    record.set("preset", make_enum(std::string{preset}));
    for (std::size_t side = 0; side < side_count; ++side) {
        record.set(anchor_keys.at(side), make_float(layout.anchors.at(side)));
        record.set(offset_keys.at(side), make_float(layout.offsets.at(side)));
    }
}

Rect2 rect_of(const ControlLayout& layout, Vec2 parent_size) noexcept {
    std::array<float, side_count> edges{};
    for (std::size_t side = 0; side < side_count; ++side) {
        edges.at(side) =
            layout.offsets.at(side) +
            (layout.anchors.at(side) * axis_size(parent_size, side));
    }
    return Rect2{Vec2{edges.at(side_left), edges.at(side_top)},
                 Vec2{edges.at(side_right) - edges.at(side_left),
                      edges.at(side_bottom) - edges.at(side_top)}};
}

ControlLayout offset_dragged(const ControlLayout& layout,
                             const OffsetDrag& drag) noexcept {
    ControlLayout result = layout;
    if (drag.left) {
        result.offsets.at(side_left) += drag.amount.x;
    }
    if (drag.right) {
        result.offsets.at(side_right) += drag.amount.x;
    }
    if (drag.top) {
        result.offsets.at(side_top) += drag.amount.y;
    }
    if (drag.bottom) {
        result.offsets.at(side_bottom) += drag.amount.y;
    }
    return result;
}

ControlLayout anchor_dragged(const ControlLayout& layout, ui::Side side,
                             float value, Vec2 parent_size) noexcept {
    const auto index = static_cast<std::size_t>(side);
    ControlLayout result = layout;
    const float clamped = std::clamp(value, 0.0F, 1.0F);
    result.anchors.at(index) = clamped;
    result.offsets.at(index) +=
        (layout.anchors.at(index) - clamped) * axis_size(parent_size, index);
    return result;
}

ControlLayout preset_layout(ui::LayoutPreset preset, Vec2 size,
                            float margin) noexcept {
    const ui::PresetAnchors anchors = ui::preset_anchors(preset);
    ControlLayout layout;
    layout.anchors = {anchors.left, anchors.top, anchors.right, anchors.bottom};

    const std::array<float, 2> extent{size.x, size.y};
    for (std::size_t axis = 0; axis < 2; ++axis) {
        const float begin = layout.anchors.at(axis);
        const float end = layout.anchors.at(axis + 2);
        const float length = extent.at(axis);
        if (begin != end) {
            layout.offsets.at(axis) = margin;
            layout.offsets.at(axis + 2) = -margin;
        } else if (begin == 0.0F) {
            layout.offsets.at(axis) = margin;
            layout.offsets.at(axis + 2) = margin + length;
        } else if (begin == 1.0F) {
            layout.offsets.at(axis) = -margin - length;
            layout.offsets.at(axis + 2) = -margin;
        } else {
            layout.offsets.at(axis) = -length * 0.5F;
            layout.offsets.at(axis + 2) = length * 0.5F;
        }
    }
    return layout;
}

SnapResult snap_axis(const SnapInput& input,
                     const SnapSettings& settings) noexcept {
    SnapResult best;
    if (settings.guides) {
        float distance = settings.threshold;
        for (const float edge : input.edges) {
            for (const float candidate : input.candidates) {
                const float delta = candidate - edge;
                if (std::fabs(delta) < distance) {
                    distance = std::fabs(delta);
                    best = SnapResult{delta, candidate, true};
                }
            }
        }
    }
    if (best.guided || !settings.grid || settings.step <= 0.0F) {
        return best;
    }
    float distance = std::numeric_limits<float>::max();
    for (const float edge : input.edges) {
        const float target = std::round(edge / settings.step) * settings.step;
        const float delta = target - edge;
        if (std::fabs(delta) < distance) {
            distance = std::fabs(delta);
            best = SnapResult{delta, target, false};
        }
    }
    return best;
}

void gather_edges(const Rect2& rect, std::vector<float>& horizontal,
                  std::vector<float>& vertical) {
    horizontal.push_back(rect.left());
    horizontal.push_back(rect.center().x);
    horizontal.push_back(rect.right());
    vertical.push_back(rect.top());
    vertical.push_back(rect.center().y);
    vertical.push_back(rect.bottom());
}

bool begins_drag(const PointerTarget& target) noexcept {
    if (!target.movable || !target.on_handle) {
        return false;
    }
    return target.on_edge || !target.over_descendant;
}

} // namespace voxel::editor
