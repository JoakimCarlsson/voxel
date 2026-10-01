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

/** The anchors and pixel offsets of a control's four sides, indexed by the
 * `side_*` constants. */
struct ControlLayout {
    std::array<float, side_count> anchors{};
    std::array<float, side_count> offsets{};

    [[nodiscard]] bool
    /** @brief Tells whether two layouts have identical anchors and offsets. */
    operator==(const ControlLayout&) const noexcept = default;
};

/**
 * @brief Fits a reference-sized area inside a panel, centred and preserving
 * aspect ratio.
 * @param panel_position Top-left corner of the panel.
 * @param panel_size Size of the panel.
 * @param reference Size whose aspect ratio is preserved; a non-positive axis
 * returns the whole panel.
 * @return The letterboxed rectangle.
 */
[[nodiscard]] Rect2 letterboxed_rect(Vec2 panel_position, Vec2 panel_size,
                                     Vec2 reference) noexcept;

inline constexpr std::string_view custom_preset = "custom";

/**
 * @brief Reads the layout of a UI component record.
 * @param record Component holding `preset`, `anchor_*` and `offset_*`
 * properties.
 * @return The layout; anchors come from the preset when it names a known one.
 */
[[nodiscard]] ControlLayout layout_of(const ComponentRecord& record);
/**
 * @brief Writes a layout into a UI component record.
 * @param record Component receiving `preset`, `anchor_*` and `offset_*`.
 * @param layout Layout to store.
 * @param preset Preset key to record, `custom` by default.
 */
void write_layout(ComponentRecord& record, const ControlLayout& layout,
                  std::string_view preset = custom_preset);

/**
 * @brief Resolves a layout to a rectangle inside its parent.
 * @param layout Anchors and offsets.
 * @param parent_size Size of the parent rectangle.
 * @return The rectangle relative to the parent origin.
 */
[[nodiscard]] Rect2 rect_of(const ControlLayout& layout,
                            Vec2 parent_size) noexcept;
/** A pointer movement in pixels and which sides it moves. */
struct OffsetDrag {
    Vec2 amount{};
    bool left{false};
    bool top{false};
    bool right{false};
    bool bottom{false};
};

/**
 * @brief Moves the selected sides of a layout by changing their offsets.
 * @param layout Starting layout.
 * @param drag Movement and the sides it applies to.
 * @return The adjusted layout.
 */
[[nodiscard]] ControlLayout offset_dragged(const ControlLayout& layout,
                                           const OffsetDrag& drag) noexcept;
/**
 * @brief Moves one anchor while keeping the control where it is.
 * @param layout Starting layout.
 * @param side Side whose anchor moves.
 * @param value New anchor, clamped to 0 to 1.
 * @param parent_size Size of the parent, used to compensate the offset.
 * @return The adjusted layout.
 */
[[nodiscard]] ControlLayout anchor_dragged(const ControlLayout& layout,
                                           ui::Side side, float value,
                                           Vec2 parent_size) noexcept;
/**
 * @brief Builds the layout of a preset for a control of a given size.
 * @param preset Anchor preset.
 * @param size Control size used on axes where the preset does not stretch.
 * @param margin Distance kept from the parent edges.
 * @return The layout.
 */
[[nodiscard]] ControlLayout preset_layout(ui::LayoutPreset preset, Vec2 size,
                                          float margin = 0.0F) noexcept;

/** A layout preset with its stored key and display label. */
struct PresetChoice {
    ui::LayoutPreset preset{};
    std::string_view key;
    std::string_view label;
};

/** @brief Lists every layout preset in menu order. */
[[nodiscard]] std::span<const PresetChoice> preset_choices() noexcept;

/** Whether and how strongly dragged edges snap to a grid or to guides. */
struct SnapSettings {
    bool grid{false};
    float step{8.0F};
    bool guides{true};
    float threshold{6.0F};
};

/** The correction to apply to a dragged edge and the line it snapped to. */
struct SnapResult {
    float delta{};
    float line{};
    bool guided{false};
};

/** The dragged edges and the guide positions they may snap to along one axis.
 */
struct SnapInput {
    std::span<const float> edges;
    std::span<const float> candidates;
};

/**
 * @brief Finds the smallest correction snapping an edge to a guide, or else to
 * the grid.
 * @param input Dragged edges and guide candidates.
 * @param settings Snap switches, grid step and guide threshold.
 * @return The correction; `guided` is true for a guide, and a zero delta when
 * nothing snaps.
 */
[[nodiscard]] SnapResult snap_axis(const SnapInput& input,
                                   const SnapSettings& settings) noexcept;

/**
 * @brief Appends the start, centre and end positions of a rectangle on each
 * axis.
 * @param rect Rectangle read.
 * @param horizontal Receives left, centre x and right.
 * @param vertical Receives top, centre y and bottom.
 */
void gather_edges(const Rect2& rect, std::vector<float>& horizontal,
                  std::vector<float>& vertical);

/** What lies under the pointer when a press begins. */
struct PointerTarget {
    bool movable{false};
    bool on_handle{false};
    bool on_edge{false};
    bool over_descendant{false};
};

/**
 * @brief Decides whether a press starts moving the control.
 * @param target What the pointer is over.
 * @return True for a movable control pressed on its handle, at its edge or with
 * no descendant above it.
 */
[[nodiscard]] bool begins_drag(const PointerTarget& target) noexcept;

} // namespace voxel::editor
