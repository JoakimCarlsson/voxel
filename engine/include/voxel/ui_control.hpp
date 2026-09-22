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

enum class Side : std::uint8_t { Left, Top, Right, Bottom };

inline constexpr float anchor_begin = 0.0F;
inline constexpr float anchor_end = 1.0F;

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

struct PresetAnchors {
    float left{};
    float top{};
    float right{};
    float bottom{};
};

[[nodiscard]] PresetAnchors preset_anchors(LayoutPreset preset) noexcept;

enum class GrowDirection : std::uint8_t { Begin, End, Both };

enum class SizeFlags : std::uint8_t {
    None = 0,
    Fill = 1,
    Expand = 2,
    ShrinkCenter = 4,
    ShrinkEnd = 8,
    ExpandFill = Fill | Expand
};

[[nodiscard]] constexpr SizeFlags operator|(SizeFlags a, SizeFlags b) noexcept {
    return static_cast<SizeFlags>(static_cast<std::uint8_t>(a) |
                                  static_cast<std::uint8_t>(b));
}

[[nodiscard]] constexpr bool has_flag(SizeFlags value,
                                      SizeFlags flag) noexcept {
    return (static_cast<std::uint8_t>(value) &
            static_cast<std::uint8_t>(flag)) != 0;
}

enum class MouseFilter : std::uint8_t { Stop, Pass, Ignore };

enum class FocusMode : std::uint8_t { None, Click, All };

enum class EventKind : std::uint8_t {
    MouseMotion,
    MouseButton,
    MouseWheel,
    Key,
    Text
};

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

class Control {
  public:
    Control();
    virtual ~Control();

    Control(const Control&) = delete;
    Control& operator=(const Control&) = delete;

    Control& add_child(std::unique_ptr<Control> child);
    template <typename T, typename... Args> T& add(Args&&... args) {
        auto child = std::make_unique<T>(std::forward<Args>(args)...);
        T& reference = *child;
        add_child(std::move(child));
        return reference;
    }
    std::unique_ptr<Control> take_child(Control& child);
    void clear_children();

    [[nodiscard]] std::span<const std::unique_ptr<Control>>
    children() const noexcept;
    [[nodiscard]] Control* parent() const noexcept;
    [[nodiscard]] bool is_ancestor_of(const Control& other) const noexcept;
    [[nodiscard]] Ui* ui() const noexcept;

    void set_name(std::string name);
    [[nodiscard]] const std::string& name() const noexcept;
    [[nodiscard]] Control* find(std::string_view name) const;

    void set_anchor(Side side, float value, bool keep_offset = true);
    [[nodiscard]] float anchor(Side side) const noexcept;
    void set_offset(Side side, float value);
    [[nodiscard]] float offset(Side side) const noexcept;
    void set_anchors_preset(LayoutPreset preset, bool keep_offsets = true);
    void set_offsets_preset(LayoutPreset preset, float margin = 0.0F);
    void set_anchors_and_offsets_preset(LayoutPreset preset,
                                        float margin = 0.0F);

    void set_position(Vec2 position);
    void set_size(Vec2 size);
    void set_rect(const Rect2& rect);
    [[nodiscard]] Vec2 position() const noexcept;
    [[nodiscard]] Vec2 size() const noexcept;
    [[nodiscard]] Rect2 rect() const noexcept;
    [[nodiscard]] Vec2 global_position() const noexcept;
    [[nodiscard]] Rect2 global_rect() const noexcept;

    void set_custom_minimum_size(Vec2 size);
    [[nodiscard]] Vec2 custom_minimum_size() const noexcept;
    [[nodiscard]] Vec2 combined_minimum_size() const;
    void update_minimum_size();

    void set_h_size_flags(SizeFlags flags);
    void set_v_size_flags(SizeFlags flags);
    [[nodiscard]] SizeFlags h_size_flags() const noexcept;
    [[nodiscard]] SizeFlags v_size_flags() const noexcept;
    void set_stretch_ratio(float ratio);
    [[nodiscard]] float stretch_ratio() const noexcept;

    void set_h_grow_direction(GrowDirection direction);
    void set_v_grow_direction(GrowDirection direction);

    void set_visible(bool visible);
    [[nodiscard]] bool visible() const noexcept;
    [[nodiscard]] bool visible_in_tree() const noexcept;
    void set_clip_contents(bool clip);
    [[nodiscard]] bool clip_contents() const noexcept;
    void set_modulate(Color4 modulate);
    [[nodiscard]] Color4 modulate() const noexcept;
    [[nodiscard]] Color4 effective_modulate() const noexcept;

    void set_mouse_filter(MouseFilter filter);
    [[nodiscard]] MouseFilter mouse_filter() const noexcept;
    void set_focus_mode(FocusMode mode);
    [[nodiscard]] FocusMode focus_mode() const noexcept;
    void set_focus_neighbor(Side side, Control* neighbor);
    [[nodiscard]] Control* focus_neighbor(Side side) const noexcept;
    void set_focus_next(Control* next);
    void set_focus_previous(Control* previous);
    [[nodiscard]] Control* focus_next() const noexcept;
    [[nodiscard]] Control* focus_previous() const noexcept;
    void grab_focus();
    void release_focus();
    [[nodiscard]] bool has_focus() const noexcept;
    [[nodiscard]] bool hovered() const noexcept;

    void set_theme(std::shared_ptr<Theme> theme);
    [[nodiscard]] const std::shared_ptr<Theme>& theme() const noexcept;
    void set_theme_type_variation(std::string type);
    [[nodiscard]] const std::string& theme_type_variation() const noexcept;
    void add_stylebox_override(std::string_view name, StyleBox value);
    void add_color_override(std::string_view name, Color4 value);
    void add_constant_override(std::string_view name, float value);
    void add_font_size_override(std::string_view name, float value);
    void clear_overrides();

    [[nodiscard]] const StyleBox& theme_stylebox(std::string_view name) const;
    [[nodiscard]] Color4 theme_color(std::string_view name) const;
    [[nodiscard]] float theme_constant(std::string_view name) const;
    [[nodiscard]] float theme_font_size(std::string_view name) const;

    [[nodiscard]] const Canvas& canvas() const;

    void queue_layout();
    void notify_theme_changed();

    virtual void collect_theme_types(std::vector<std::string_view>& out) const;
    [[nodiscard]] virtual Vec2 get_minimum_size() const;
    [[nodiscard]] virtual bool has_point(Vec2 local) const;
    [[nodiscard]] virtual bool top_level() const noexcept;
    virtual void draw(Canvas& canvas) const;
    virtual bool gui_input(const Event& event);
    virtual void layout_children();
    virtual void theme_changed();
    virtual void resized();
    virtual void focus_entered();
    virtual void focus_exited();
    virtual void mouse_entered();
    virtual void mouse_exited();

    std::function<void()> on_resized;
    std::function<void()> on_focus_entered;
    std::function<void()> on_focus_exited;
    std::function<void()> on_mouse_entered;
    std::function<void()> on_mouse_exited;

  protected:
    void apply_anchors(Vec2 parent_size);
    void invalidate_minimum_size();

  private:
    friend class Ui;

    void attach(Control* parent, Ui* ui);
    void detach();
    void propagate_theme_changed();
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
