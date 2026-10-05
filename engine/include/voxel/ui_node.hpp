#pragma once

#include <cstddef>
#include <cstdint>
#include <functional>
#include <memory>
#include <string>
#include <string_view>
#include <vector>
#include <voxel/input.hpp>
#include <voxel/ui_theme.hpp>
#include <voxel/ui_types.hpp>

namespace voxel::ui {

/** @brief A side of a rectangle. */
enum class Side : std::uint8_t { Left, Top, Right, Bottom };

inline constexpr float anchor_begin = 0.0F;
inline constexpr float anchor_end = 1.0F;

/** @brief Named anchor layouts such as corners, edges and full rect. */
enum class LayoutPreset : std::uint8_t {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
    CenterLeft,
    CenterTop,
    CenterRight,
    CenterBottom,
    Center,
    LeftWide,
    TopWide,
    RightWide,
    BottomWide,
    VCenterWide,
    HCenterWide,
    FullRect
};

/** @brief The four anchor values of a layout preset. */
struct PresetAnchors {
    float left{};
    float top{};
    float right{};
    float bottom{};
};

/** @brief Returns the anchors that a layout preset places on each side. */
[[nodiscard]] PresetAnchors preset_anchors(LayoutPreset preset) noexcept;

/** @brief Which way a control grows when its minimum size exceeds its rect. */
enum class GrowDirection : std::uint8_t { Begin, End, Both };

/** @brief How a container sizes and places a child on one axis. */
enum class SizeFlags : std::uint8_t {
    None = 0,
    Fill = 1,
    Expand = 2,
    ShrinkCenter = 4,
    ShrinkEnd = 8,
    ExpandFill = Fill | Expand
};

/** @brief Combines two size flag sets. */
[[nodiscard]] constexpr SizeFlags operator|(SizeFlags a, SizeFlags b) noexcept {
    return static_cast<SizeFlags>(static_cast<std::uint8_t>(a) |
                                  static_cast<std::uint8_t>(b));
}

/** @brief Reports whether any bit of a flag is set in a value. */
[[nodiscard]] constexpr bool has_flag(SizeFlags value,
                                      SizeFlags flag) noexcept {
    return (static_cast<std::uint8_t>(value) &
            static_cast<std::uint8_t>(flag)) != 0;
}

/** @brief How a control takes part in mouse routing. */
enum class MouseFilter : std::uint8_t { Stop, Pass, Ignore };

/** @brief How a control can receive keyboard focus. */
enum class FocusMode : std::uint8_t { None, Click, All };

/** @brief The kind of an input event. */
enum class EventKind : std::uint8_t {
    MouseMotion,
    MouseButton,
    MouseWheel,
    Key,
    Text
};

/** @brief An input event with positions in viewport and control space. */
struct Event {
    EventKind kind{};
    Vec2 position{};
    Vec2 local{};
    Vec2 relative{};
    Vec2 wheel{};
    MouseButton button{};
    Key key{};
    bool pressed{};
    bool repeat{};
    bool shift{};
    bool control{};
    bool alt{};
    std::string text;
};

/** @brief The kinds of control a tree is made of. */
enum class Kind : std::uint8_t {
    Control,
    Panel,
    Label,
    TextureRect,
    Button,
    CheckBox,
    ProgressBar,
    Slider,
    LineEdit,
    BoxContainer,
    VBoxContainer,
    HBoxContainer,
    MarginContainer,
    CenterContainer,
    PanelContainer,
    GridContainer,
    ScrollContainer,
    TabContainer,
    Popup,
    PopupMenu
};

/**
 * @brief A control of an interface. The control, its state and its behavior
 * live in the Rust control tree; a Node is a copyable handle that names it, so
 * a Node of a control that was removed answers with defaults and changes
 * nothing.
 *
 * What a kind of control holds beyond layout is set and read by name with
 * set, set_flag, number, flag and text, with the keys a `.ui` document uses:
 * `text`, `value`, `minimum`, `maximum`, `step`, `fill_mode`,
 * `show_percentage`, `vertical`, `disabled`, `toggle_mode`, `pressed`,
 * `align`, `valign`, `font_size`, `placeholder`, `editable`, `secret`,
 * `max_length`, `separation`, `margin_*`, `columns`, `current` and the layout
 * keys `preset`, `anchor_*`, `offset_*`, `min_width`, `min_height`,
 * `h_size_flags`, `v_size_flags`, `stretch_ratio`, `visible`, `clip_contents`,
 * `mouse_filter`, `focus_mode`, `modulate`, `opacity` and `theme_type`.
 */
class Node {
  public:
    /** @brief Creates a handle that names no control. */
    Node() = default;
    /** @brief Creates a handle for a name of the Rust control tree. */
    explicit Node(std::uint64_t id) noexcept;

    /** @brief Reports whether the handle names a control. */
    [[nodiscard]] explicit operator bool() const noexcept;
    /** @brief Compares two handles. */
    [[nodiscard]] bool operator==(const Node&) const noexcept = default;
    /** @brief Returns the name of the control in the Rust control tree. */
    [[nodiscard]] std::uint64_t id() const noexcept;

    /**
     * @brief Makes a control of a kind as the last child of this one.
     * @param kind The kind of control to make.
     * @param vertical The direction of the kinds that have one.
     * @return The new control.
     */
    [[nodiscard]] Node add(Kind kind, bool vertical = false) const;
    /** @brief Removes the control and everything under it. */
    void destroy() const;
    /** @brief Moves the control, with its subtree, under another one. */
    void set_parent(Node parent) const;
    /** @brief Returns the parent, or an empty handle for a root. */
    [[nodiscard]] Node parent() const;
    /** @brief Returns the children in draw order. */
    [[nodiscard]] std::vector<Node> children() const;
    /** @brief Reports whether this control is other or contains it. */
    [[nodiscard]] bool is_ancestor_of(Node other) const;
    /** @brief Sets the name that find looks controls up by. */
    void set_name(std::string_view name) const;
    /** @brief Returns the name. */
    [[nodiscard]] std::string name() const;
    /**
     * @brief Searches descendants depth first for a name.
     * @return The first match, or an empty handle.
     */
    [[nodiscard]] Node find(std::string_view name) const;

    /**
     * @brief Sets one anchor, clamped to [0, 1].
     * @param side Which side.
     * @param value Fraction of the parent size.
     * @param keep_offset Adjust the offset so the edge stays in place.
     */
    void set_anchor(Side side, float value, bool keep_offset = true) const;
    /** @brief Returns one anchor. */
    [[nodiscard]] float anchor(Side side) const;
    /** @brief Sets the distance of one edge from its anchor, in pixels. */
    void set_offset(Side side, float value) const;
    /** @brief Returns one edge offset. */
    [[nodiscard]] float offset(Side side) const;
    /** @brief Sets all four anchors from a preset. */
    void set_anchors_preset(LayoutPreset preset,
                            bool keep_offsets = true) const;
    /** @brief Sets all four offsets so the control fits the preset. */
    void set_offsets_preset(LayoutPreset preset, float margin = 0.0F) const;
    /** @brief Applies a preset to both anchors and offsets. */
    void set_anchors_and_offsets_preset(LayoutPreset preset,
                                        float margin = 0.0F) const;
    /** @brief Moves the control, shifting both edge offsets. */
    void set_position(Vec2 position) const;
    /** @brief Resizes the control, not below its minimum size. */
    void set_size(Vec2 size) const;
    /** @brief Sets position and size, not below the minimum size. */
    void set_rect(const Rect2& rect) const;
    /** @brief Returns the position relative to the parent. */
    [[nodiscard]] Vec2 position() const;
    /** @brief Returns the size. */
    [[nodiscard]] Vec2 size() const;
    /** @brief Returns the rectangle relative to the parent. */
    [[nodiscard]] Rect2 rect() const;
    /** @brief Returns the position relative to the root. */
    [[nodiscard]] Vec2 global_position() const;
    /** @brief Returns the rectangle relative to the root. */
    [[nodiscard]] Rect2 global_rect() const;
    /** @brief Reports whether a point in local space is inside the control. */
    [[nodiscard]] bool has_point(Vec2 local) const;

    /** @brief Sets a floor for the minimum size. */
    void set_custom_minimum_size(Vec2 size) const;
    /** @brief Returns the custom minimum size. */
    [[nodiscard]] Vec2 custom_minimum_size() const;
    /** @brief Returns the larger of the custom and intrinsic minimum sizes. */
    [[nodiscard]] Vec2 combined_minimum_size() const;
    /** @brief Invalidates the minimum size here and in every ancestor. */
    void update_minimum_size() const;
    /** @brief Marks the owning Ui for layout on its next update. */
    void queue_layout() const;
    /** @brief Sets how a container sizes this control horizontally. */
    void set_h_size_flags(SizeFlags flags) const;
    /** @brief Sets how a container sizes this control vertically. */
    void set_v_size_flags(SizeFlags flags) const;
    /** @brief Returns the horizontal size flags. */
    [[nodiscard]] SizeFlags h_size_flags() const;
    /** @brief Returns the vertical size flags. */
    [[nodiscard]] SizeFlags v_size_flags() const;
    /** @brief Sets the share of spare space among expanding siblings. */
    void set_stretch_ratio(float ratio) const;
    /** @brief Returns the stretch ratio. */
    [[nodiscard]] float stretch_ratio() const;
    /** @brief Sets the horizontal grow direction. */
    void set_h_grow_direction(GrowDirection direction) const;
    /** @brief Sets the vertical grow direction. */
    void set_v_grow_direction(GrowDirection direction) const;

    /** @brief Shows or hides the control and its subtree. */
    void set_visible(bool visible) const;
    /** @brief Reports whether the control itself is visible. */
    [[nodiscard]] bool visible() const;
    /** @brief Reports whether the control and every ancestor are visible. */
    [[nodiscard]] bool visible_in_tree() const;
    /** @brief Enables clipping of drawing and picking to the control rect. */
    void set_clip_contents(bool clip) const;
    /** @brief Reports whether contents are clipped. */
    [[nodiscard]] bool clip_contents() const;
    /** @brief Sets the color multiplied into this control and its subtree. */
    void set_modulate(Color4 modulate) const;
    /** @brief Returns the modulate color. */
    [[nodiscard]] Color4 modulate() const;
    /** @brief Returns the modulate color multiplied through every ancestor. */
    [[nodiscard]] Color4 effective_modulate() const;

    /** @brief Sets how the control takes part in mouse routing. */
    void set_mouse_filter(MouseFilter filter) const;
    /** @brief Returns the mouse filter. */
    [[nodiscard]] MouseFilter mouse_filter() const;
    /** @brief Sets how the control can be focused. */
    void set_focus_mode(FocusMode mode) const;
    /** @brief Returns the focus mode. */
    [[nodiscard]] FocusMode focus_mode() const;
    /** @brief Overrides the control focused when navigating toward a side. */
    void set_focus_neighbor(Side side, Node neighbor) const;
    /** @brief Returns the focus neighbor on a side. */
    [[nodiscard]] Node focus_neighbor(Side side) const;
    /** @brief Overrides the control focused by Tab. */
    void set_focus_next(Node next) const;
    /** @brief Overrides the control focused by Shift+Tab. */
    void set_focus_previous(Node previous) const;
    /** @brief Returns the Tab target override. */
    [[nodiscard]] Node focus_next() const;
    /** @brief Returns the Shift+Tab target override. */
    [[nodiscard]] Node focus_previous() const;
    /** @brief Gives this control keyboard focus. */
    void grab_focus() const;
    /** @brief Clears keyboard focus when this control holds it. */
    void release_focus() const;
    /** @brief Reports whether this control holds keyboard focus. */
    [[nodiscard]] bool has_focus() const;
    /** @brief Reports whether the pointer is over this control. */
    [[nodiscard]] bool hovered() const;

    /** @brief Sets a theme for this control, which the control keeps alive. */
    void set_theme(const std::shared_ptr<Theme>& theme) const;
    /** @brief Returns the theme set on this control, if any. */
    [[nodiscard]] std::shared_ptr<Theme> theme() const;
    /** @brief Sets a theme type searched before the control types. */
    void set_theme_type_variation(std::string_view type) const;
    /** @brief Overrides a style box by name for this control only. */
    void add_stylebox_override(std::string_view name,
                               const StyleBox& value) const;
    /** @brief Overrides a color by name for this control only. */
    void add_color_override(std::string_view name, Color4 value) const;
    /** @brief Overrides a constant by name for this control only. */
    void add_constant_override(std::string_view name, float value) const;
    /** @brief Overrides a font size by name for this control only. */
    void add_font_size_override(std::string_view name, float value) const;
    /** @brief Removes every local override. */
    void clear_overrides() const;
    /** @brief Resolves a style box by name through overrides and themes. */
    [[nodiscard]] StyleBox theme_stylebox(std::string_view name) const;
    /** @brief Resolves a color by name through overrides and themes. */
    [[nodiscard]] Color4 theme_color(std::string_view name) const;
    /** @brief Resolves a constant by name through overrides and themes. */
    [[nodiscard]] float theme_constant(std::string_view name) const;
    /** @brief Resolves a font size by name through overrides and themes. */
    [[nodiscard]] float theme_font_size(std::string_view name) const;

    /**
     * @brief Sets a number property.
     * @param key The property.
     * @param value The value.
     * @return False when the control has no such property.
     */
    bool set(std::string_view key, double value) const;
    /** @brief Sets a flag property. */
    bool set_flag(std::string_view key, bool value) const;
    /** @brief Sets a text property, or an enumeration by its key. */
    bool set(std::string_view key, std::string_view value) const;
    /** @brief Sets a color property. */
    bool set(std::string_view key, Color4 value) const;
    /** @brief Returns a number property, or zero when absent. */
    [[nodiscard]] double number(std::string_view key) const;
    /** @brief Returns a flag property, or false when absent. */
    [[nodiscard]] bool flag(std::string_view key) const;
    /** @brief Returns a text property, or an empty string when absent. */
    [[nodiscard]] std::string text(std::string_view key) const;
    /** @brief Sets the text of a label, button, check box or line edit. */
    void set_text(std::string_view text) const;
    /** @brief Returns that text. */
    [[nodiscard]] std::string text() const;
    /** @brief Sets the value of a progress bar or slider. */
    void set_value(double value) const;
    /** @brief Returns that value. */
    [[nodiscard]] double value() const;
    /** @brief Sets the title of a tab, which is the child of that index. */
    void set_tab_title(std::size_t index, std::string_view title) const;
    /** @brief Returns the title of a tab. */
    [[nodiscard]] std::string tab_title(std::size_t index) const;
    /** @brief Sets the scroll offset of a scroll container in pixels. */
    void set_scroll(Vec2 scroll) const;
    /** @brief Returns the scroll offset of a scroll container. */
    [[nodiscard]] Vec2 scroll() const;
    /** @brief Sets the texture of a texture rectangle and its size. */
    void set_texture(TextureId texture, Vec2 size) const;
    /** @brief Sets the icon of a button and its size. */
    void set_icon(TextureId icon, Vec2 size) const;
    /** @brief Moves the caret of a line edit to a byte index. */
    void set_caret(std::size_t caret) const;
    /** @brief Selects all the text of a line edit. */
    void select_all() const;
    /** @brief Clears the selection of a line edit. */
    void deselect() const;

    /** @brief Appends an item to a popup menu. */
    void add_item(std::string_view label, std::string_view shortcut = {}) const;
    /** @brief Appends an item that toggles a check mark when chosen. */
    void add_check_item(std::string_view label, bool checked = false) const;
    /** @brief Appends a separator line to a popup menu. */
    void add_separator() const;
    /** @brief Removes every item of a popup menu. */
    void clear_items() const;
    /** @brief Disables or enables an item of a popup menu. */
    void set_item_disabled(std::size_t index, bool disabled) const;
    /** @brief Ticks or unticks an item of a popup menu. */
    void set_item_checked(std::size_t index, bool checked) const;
    /** @brief Reports whether an item of a popup menu is ticked. */
    [[nodiscard]] bool item_checked(std::size_t index) const;
    /** @brief Opens a popup at a viewport position. */
    void popup_at(Vec2 position) const;
    /** @brief Closes a popup. */
    void close() const;

    /** @brief Sets what a button does when pressed. */
    void on_pressed(std::function<void()> callback) const;
    /** @brief Sets what a toggle button does when it changes. */
    void on_toggled(std::function<void(bool)> callback) const;
    /** @brief Sets what a range does when its value changes. */
    void on_value_changed(std::function<void(double)> callback) const;
    /** @brief Sets what a line edit does when its text changes. */
    void
    on_text_changed(std::function<void(const std::string&)> callback) const;
    /** @brief Sets what a line edit does when its text is submitted. */
    void
    on_text_submitted(std::function<void(const std::string&)> callback) const;
    /** @brief Sets what a tab container does when its tab changes. */
    void on_tab_changed(std::function<void(std::size_t)> callback) const;
    /** @brief Sets what a popup does when it closes. */
    void on_closed(std::function<void()> callback) const;
    /** @brief Sets what a popup menu does when an item is chosen. */
    void on_item_selected(std::function<void(std::size_t)> callback) const;
    /** @brief Sets what happens when the control changes size. */
    void on_resized(std::function<void()> callback) const;
    /** @brief Sets what happens when the control gains keyboard focus. */
    void on_focus_entered(std::function<void()> callback) const;
    /** @brief Sets what happens when the control loses keyboard focus. */
    void on_focus_exited(std::function<void()> callback) const;
    /** @brief Sets what happens when the pointer enters the control. */
    void on_mouse_entered(std::function<void()> callback) const;
    /** @brief Sets what happens when the pointer leaves the control. */
    void on_mouse_exited(std::function<void()> callback) const;

  private:
    std::uint64_t id_{};
};

} // namespace voxel::ui
