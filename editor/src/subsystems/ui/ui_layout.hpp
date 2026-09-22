#pragma once

#include <array>
#include <cstddef>
#include <cstdint>
#include <span>
#include <string_view>
#include <vector>
#include <voxel/entity_document.hpp>
#include <voxel/math.hpp>
#include <voxel/ui_control.hpp>

namespace voxel::editor {

inline constexpr std::size_t side_count = 4;
inline constexpr std::size_t side_left = 0;
inline constexpr std::size_t side_top = 1;
inline constexpr std::size_t side_right = 2;
inline constexpr std::size_t side_bottom = 3;

struct ControlLayout {
    std::array<float, side_count> anchors{};
    std::array<float, side_count> offsets{};

    [[nodiscard]] bool
    operator==(const ControlLayout&) const noexcept = default;
};

[[nodiscard]] Rect2 letterboxed_rect(Vec2 panel_position, Vec2 panel_size,
                                     Vec2 reference) noexcept;

inline constexpr std::string_view custom_preset = "custom";

[[nodiscard]] ControlLayout layout_of(const ComponentRecord& record);
void write_layout(ComponentRecord& record, const ControlLayout& layout,
                  std::string_view preset = custom_preset);

[[nodiscard]] Rect2 rect_of(const ControlLayout& layout,
                            Vec2 parent_size) noexcept;
struct OffsetDrag {
    Vec2 amount{};
    bool left{false};
    bool top{false};
    bool right{false};
    bool bottom{false};
};

[[nodiscard]] ControlLayout offset_dragged(const ControlLayout& layout,
                                           const OffsetDrag& drag) noexcept;
[[nodiscard]] ControlLayout anchor_dragged(const ControlLayout& layout,
                                           ui::Side side, float value,
                                           Vec2 parent_size) noexcept;
[[nodiscard]] ControlLayout preset_layout(ui::LayoutPreset preset, Vec2 size,
                                          float margin = 0.0F) noexcept;

struct PresetChoice {
    ui::LayoutPreset preset{};
    std::string_view key;
    std::string_view label;
};

[[nodiscard]] std::span<const PresetChoice> preset_choices() noexcept;

struct SnapSettings {
    bool grid{false};
    float step{8.0F};
    bool guides{true};
    float threshold{6.0F};
};

struct SnapResult {
    float delta{};
    float line{};
    bool guided{false};
};

struct SnapInput {
    std::span<const float> edges;
    std::span<const float> candidates;
};

[[nodiscard]] SnapResult snap_axis(const SnapInput& input,
                                   const SnapSettings& settings) noexcept;

void gather_edges(const Rect2& rect, std::vector<float>& horizontal,
                  std::vector<float>& vertical);

struct PointerTarget {
    bool movable{false};
    bool on_handle{false};
    bool on_edge{false};
    bool over_descendant{false};
};

[[nodiscard]] bool begins_drag(const PointerTarget& target) noexcept;

} // namespace voxel::editor
