#pragma once

#include <cstdint>
#include <functional>
#include <memory>
#include <span>
#include <string>
#include <string_view>
#include <unordered_map>
#include <vector>
#include <voxel/input.hpp>
#include <voxel/ui_theme.hpp>

namespace voxel::ui {

class Ui;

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

/**
 * @brief Base of the UI tree: a rectangle with anchors, theme lookup, focus and
 * input handling.
 */
class Control {
  public:
    /**
     * @brief Creates a control with full-size flags, a visible state and no
     * parent.
     */
    Control();
    /** @brief Detaches the control from its Ui before destruction. */
    virtual ~Control();

    /**
     * @brief Creates a control with full-size flags, a visible state and no
     * parent.
     */
    Control(const Control&) = delete;
    /** @brief Controls are not copyable. */
    Control& operator=(const Control&) = delete;

    /**
     * @brief Appends a child and takes ownership.
     * @param child The control to add.
     * @return The added child.
     */
    Control& add_child(std::unique_ptr<Control> child);
    /**
     * @brief Constructs a child of type T in place and appends it.
     * @return A reference to the new child.
     */
    template <typename T, typename... Args> T& add(Args&&... args) {
        auto child = std::make_unique<T>(std::forward<Args>(args)...);
        T& reference = *child;
        add_child(std::move(child));
        return reference;
    }
    /**
     * @brief Removes a child and returns ownership of it.
     * @return The child, or nullptr when it is not a child of this control.
     */
    std::unique_ptr<Control> take_child(Control& child);
    /** @brief Destroys every child. */
    void clear_children();

    /** @brief Returns the children in draw order. */
    [[nodiscard]] std::span<const std::unique_ptr<Control>>
    children() const noexcept;
    /** @brief Returns the parent, or nullptr for a root. */
    [[nodiscard]] Control* parent() const noexcept;
    /**
     * @brief Reports whether this control is other or contains it in its
     * subtree.
     */
    [[nodiscard]] bool is_ancestor_of(const Control& other) const noexcept;
    /** @brief Returns the owning Ui, or nullptr when detached. */
    [[nodiscard]] Ui* ui() const noexcept;

    /** @brief Sets the name used by find. */
    void set_name(std::string name);
    /** @brief Returns the name. */
    [[nodiscard]] const std::string& name() const noexcept;
    /**
     * @brief Searches descendants depth first for a name.
     * @return The first match, or nullptr.
     */
    [[nodiscard]] Control* find(std::string_view name) const;

    /**
     * @brief Sets one anchor, clamped to [0, 1].
     * @param side Which side.
     * @param value Fraction of the parent size.
     * @param keep_offset Adjust the offset so the edge stays in place.
     */
    void set_anchor(Side side, float value, bool keep_offset = true);
    /** @brief Returns one anchor. */
    [[nodiscard]] float anchor(Side side) const noexcept;
    /** @brief Sets the distance of one edge from its anchor, in pixels. */
    void set_offset(Side side, float value);
    /** @brief Returns one edge offset. */
    [[nodiscard]] float offset(Side side) const noexcept;
    /**
     * @brief Sets all four anchors from a preset.
     * @param keep_offsets Adjust offsets so the edges stay in place.
     */
    void set_anchors_preset(LayoutPreset preset, bool keep_offsets = true);
    /**
     * @brief Sets all four offsets so the control fits the preset at its
     * current or minimum size.
     * @param margin Gap from the anchored edges.
     */
    void set_offsets_preset(LayoutPreset preset, float margin = 0.0F);
    /**
     * @brief Applies a preset to both anchors and offsets.
     * @param margin Gap from the anchored edges.
     */
    void set_anchors_and_offsets_preset(LayoutPreset preset,
                                        float margin = 0.0F);

    /** @brief Moves the control, shifting both edge offsets. */
    void set_position(Vec2 position);
    /**
     * @brief Resizes the control, not below its minimum size, and fires the
     * resize callbacks.
     */
    void set_size(Vec2 size);
    /**
     * @brief Sets position and size, not below the minimum size, without
     * queuing a layout.
     */
    void set_rect(const Rect2& rect);
    /** @brief Returns the position relative to the parent. */
    [[nodiscard]] Vec2 position() const noexcept;
    /** @brief Returns the size. */
    [[nodiscard]] Vec2 size() const noexcept;
    /** @brief Returns the rectangle relative to the parent. */
    [[nodiscard]] Rect2 rect() const noexcept;
    /** @brief Returns the position relative to the root. */
    [[nodiscard]] Vec2 global_position() const noexcept;
    /** @brief Returns the rectangle relative to the root. */
    [[nodiscard]] Rect2 global_rect() const noexcept;

    /** @brief Sets a floor for the minimum size. */
    void set_custom_minimum_size(Vec2 size);
    /** @brief Returns the custom minimum size. */
    [[nodiscard]] Vec2 custom_minimum_size() const noexcept;
    /**
     * @brief Returns the larger of the custom and intrinsic minimum sizes,
     * cached until invalidated.
     */
    [[nodiscard]] Vec2 combined_minimum_size() const;
    /**
     * @brief Invalidates the cached minimum size here and in every ancestor,
     * and queues a layout.
     */
    void update_minimum_size();

    /** @brief Sets how a container sizes this control horizontally. */
    void set_h_size_flags(SizeFlags flags);
    /** @brief Sets how a container sizes this control vertically. */
    void set_v_size_flags(SizeFlags flags);
    /** @brief Returns the horizontal size flags. */
    [[nodiscard]] SizeFlags h_size_flags() const noexcept;
    /** @brief Returns the vertical size flags. */
    [[nodiscard]] SizeFlags v_size_flags() const noexcept;
    /**
     * @brief Sets the share of spare space among expanding siblings, floored at
     * zero.
     */
    void set_stretch_ratio(float ratio);
    /** @brief Returns the stretch ratio. */
    [[nodiscard]] float stretch_ratio() const noexcept;

    /** @brief Sets the horizontal grow direction. */
    void set_h_grow_direction(GrowDirection direction);
    /** @brief Sets the vertical grow direction. */
    void set_v_grow_direction(GrowDirection direction);

    /**
     * @brief Shows or hides the control and its subtree; hiding drops hover and
     * focus held inside it.
     */
    void set_visible(bool visible);
    /** @brief Reports whether the control itself is visible. */
    [[nodiscard]] bool visible() const noexcept;
    /** @brief Reports whether the control and every ancestor are visible. */
    [[nodiscard]] bool visible_in_tree() const noexcept;
    /** @brief Enables clipping of drawing and picking to the control rect. */
    void set_clip_contents(bool clip);
    /** @brief Reports whether contents are clipped. */
    [[nodiscard]] bool clip_contents() const noexcept;
    /**
     * @brief Sets the color multiplied into this control and its descendants.
     */
    void set_modulate(Color4 modulate);
    /** @brief Returns the modulate color. */
    [[nodiscard]] Color4 modulate() const noexcept;
    /** @brief Returns the modulate color multiplied through every ancestor. */
    [[nodiscard]] Color4 effective_modulate() const noexcept;

    /** @brief Sets how the control takes part in mouse routing. */
    void set_mouse_filter(MouseFilter filter);
    /** @brief Returns the mouse filter. */
    [[nodiscard]] MouseFilter mouse_filter() const noexcept;
    /**
     * @brief Sets how the control can be focused; None releases any focus it
     * holds.
     */
    void set_focus_mode(FocusMode mode);
    /** @brief Returns the focus mode. */
    [[nodiscard]] FocusMode focus_mode() const noexcept;
    /** @brief Overrides the control focused when navigating toward a side. */
    void set_focus_neighbor(Side side, Control* neighbor);
    /** @brief Returns the focus neighbor on a side, or nullptr. */
    [[nodiscard]] Control* focus_neighbor(Side side) const noexcept;
    /** @brief Overrides the control focused by Tab. */
    void set_focus_next(Control* next);
    /** @brief Overrides the control focused by Shift+Tab. */
    void set_focus_previous(Control* previous);
    /** @brief Returns the Tab target override, or nullptr. */
    [[nodiscard]] Control* focus_next() const noexcept;
    /** @brief Returns the Shift+Tab target override, or nullptr. */
    [[nodiscard]] Control* focus_previous() const noexcept;
    /** @brief Gives this control keyboard focus. */
    void grab_focus();
    /** @brief Clears keyboard focus when this control holds it. */
    void release_focus();
    /** @brief Reports whether this control holds keyboard focus. */
    [[nodiscard]] bool has_focus() const noexcept;
    /** @brief Reports whether the pointer is over this control. */
    [[nodiscard]] bool hovered() const noexcept;

    /**
     * @brief Sets a theme for this control and notifies this control and its
     * descendants.
     */
    void set_theme(std::shared_ptr<Theme> theme);
    /** @brief Returns the theme set on this control, if any. */
    [[nodiscard]] const std::shared_ptr<Theme>& theme() const noexcept;
    /** @brief Sets a theme type searched before the control types. */
    void set_theme_type_variation(std::string type);
    /** @brief Returns the theme type variation. */
    [[nodiscard]] const std::string& theme_type_variation() const noexcept;
    /** @brief Overrides a style box by name for this control only. */
    void add_stylebox_override(std::string_view name, StyleBox value);
    /** @brief Overrides a color by name for this control only. */
    void add_color_override(std::string_view name, Color4 value);
    /** @brief Overrides a constant by name for this control only. */
    void add_constant_override(std::string_view name, float value);
    /** @brief Overrides a font size by name for this control only. */
    void add_font_size_override(std::string_view name, float value);
    /** @brief Removes every local override. */
    void clear_overrides();

    /**
     * @brief Resolves a style box by name through overrides, ancestor themes
     * and the Ui theme.
     */
    [[nodiscard]] const StyleBox& theme_stylebox(std::string_view name) const;
    /**
     * @brief Resolves a color by name through overrides, ancestor themes and
     * the Ui theme.
     */
    [[nodiscard]] Color4 theme_color(std::string_view name) const;
    /**
     * @brief Resolves a constant by name through overrides, ancestor themes and
     * the Ui theme.
     */
    [[nodiscard]] float theme_constant(std::string_view name) const;
    /**
     * @brief Resolves a font size by name through overrides, ancestor themes
     * and the Ui theme.
     */
    [[nodiscard]] float theme_font_size(std::string_view name) const;

    /**
     * @brief Returns the canvas of the owning Ui, or a null canvas when
     * detached.
     */
    [[nodiscard]] const Canvas& canvas() const;

    /** @brief Marks the owning Ui for layout on its next update. */
    void queue_layout();
    /**
     * @brief Calls theme_changed on this control, then invalidates its minimum
     * size.
     */
    void notify_theme_changed();

    /**
     * @brief Appends the theme type names used to look up this control's theme
     * items.
     * @param out Receives type names, most specific first.
     */
    virtual void collect_theme_types(std::vector<std::string_view>& out) const;
    /** @brief Returns the intrinsic minimum size; zero by default. */
    [[nodiscard]] virtual Vec2 get_minimum_size() const;
    /** @brief Reports whether a point in local space hits this control. */
    [[nodiscard]] virtual bool has_point(Vec2 local) const;
    /**
     * @brief Reports whether the control is drawn and routed outside its
     * parent, as popups are.
     */
    [[nodiscard]] virtual bool top_level() const noexcept;
    /**
     * @brief Draws the control; does nothing by default.
     * @param canvas Target canvas.
     */
    virtual void draw(Canvas& canvas) const;
    /**
     * @brief Handles an input event.
     * @param event Event with positions local to this control.
     * @return True when the event was consumed.
     */
    virtual bool gui_input(const Event& event);
    /** @brief Positions the children; applies their anchors by default. */
    virtual void layout_children();
    /** @brief Called when theme data may have changed. */
    virtual void theme_changed();
    /** @brief Called after the size changes. */
    virtual void resized();
    /** @brief Called when the control gains keyboard focus. */
    virtual void focus_entered();
    /** @brief Called when the control loses keyboard focus. */
    virtual void focus_exited();
    /** @brief Called when the pointer enters the control. */
    virtual void mouse_entered();
    /** @brief Called when the pointer leaves the control. */
    virtual void mouse_exited();

    std::function<void()> on_resized;
    std::function<void()> on_focus_entered;
    std::function<void()> on_focus_exited;
    std::function<void()> on_mouse_entered;
    std::function<void()> on_mouse_exited;

  protected:
    /**
     * @brief Computes position and size from anchors and offsets.
     * @param parent_size Size of the parent area.
     */
    void apply_anchors(Vec2 parent_size);
    /** @brief Drops the cached minimum size of this control only. */
    void invalidate_minimum_size();

  private:
    friend class Ui;

    /** @brief Links the control to a parent and Ui and refreshes its theme. */
    void attach(Control* parent, Ui* ui);
    /** @brief Unlinks the control from its Ui and parent. */
    void detach();
    /** @brief Notifies this control and its descendants of a theme change. */
    void propagate_theme_changed();
    /**
     * @brief Sets the owning Ui on this subtree, forgetting the previous one.
     */
    void propagate_ui(Ui* ui);

    Control* parent_{};
    Ui* ui_{};
    std::vector<std::unique_ptr<Control>> children_;
    std::string name_;

    float anchor_[4]{};
    float offset_[4]{};
    GrowDirection h_grow_{GrowDirection::End};
    GrowDirection v_grow_{GrowDirection::End};

    Vec2 position_{};
    Vec2 size_{};
    Vec2 custom_minimum_size_{};
    mutable Vec2 minimum_size_cache_{};
    mutable bool minimum_size_valid_{};

    SizeFlags h_size_flags_{SizeFlags::Fill};
    SizeFlags v_size_flags_{SizeFlags::Fill};
    float stretch_ratio_{1.0F};

    bool visible_{true};
    bool clip_contents_{};
    Color4 modulate_{};

    MouseFilter mouse_filter_{MouseFilter::Stop};
    FocusMode focus_mode_{FocusMode::None};
    Control* focus_neighbor_[4]{};
    Control* focus_next_{};
    Control* focus_previous_{};
    bool hovered_{};

    std::shared_ptr<Theme> theme_;
    std::string theme_type_variation_;
    StringMap<StyleBox> stylebox_overrides_;
    StringMap<Color4> color_overrides_;
    StringMap<float> constant_overrides_;
    StringMap<float> font_size_overrides_;
};

} // namespace voxel::ui
