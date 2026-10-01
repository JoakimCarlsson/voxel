#include "scene/ui_component_adapters.hpp"

#include <algorithm>
#include <memory>
#include <string>
#include <utility>
#include <vector>
#include <voxel/component_adapter.hpp>
#include <voxel/scene.hpp>
#include <voxel/ui_button.hpp>
#include <voxel/ui_container.hpp>
#include <voxel/ui_line_edit.hpp>
#include <voxel/ui_range.hpp>
#include <voxel/ui_scroll_container.hpp>
#include <voxel/ui_tab_container.hpp>
#include <voxel/ui_widgets.hpp>

namespace voxel {
namespace {

/**
 * @brief Builds a property descriptor whose type and default come from a value.
 * @param key Property key.
 * @param label Display label.
 * @param value Default value, which also sets the property type.
 */
[[nodiscard]] PropertyDescriptor scalar(std::string key, std::string label,
                                        PropertyValue value) {
    PropertyDescriptor descriptor;
    descriptor.key = std::move(key);
    descriptor.label = std::move(label);
    descriptor.type = value.type;
    descriptor.default_value = std::move(value);
    return descriptor;
}

/** Limits and drag step of a numeric property. */
struct Span {
    float minimum{};
    float maximum{};
    float step{0.01F};
};

/**
 * @brief Builds a float property descriptor with a range.
 * @param key Property key.
 * @param label Display label.
 * @param value Default value.
 * @param span Minimum, maximum and step.
 */
[[nodiscard]] PropertyDescriptor number(std::string key, std::string label,
                                        float value, Span span) {
    PropertyDescriptor descriptor =
        scalar(std::move(key), std::move(label), make_float(value));
    descriptor.minimum = span.minimum;
    descriptor.maximum = span.maximum;
    descriptor.step = span.step;
    return descriptor;
}

/**
 * @brief Builds an enum property descriptor.
 * @param key Property key.
 * @param label Display label.
 * @param options Selectable options.
 * @param value Key of the default option.
 */
[[nodiscard]] PropertyDescriptor choice(std::string key, std::string label,
                                        std::vector<PropertyEnumOption> options,
                                        std::string value) {
    PropertyDescriptor descriptor =
        scalar(std::move(key), std::move(label), make_enum(std::move(value)));
    descriptor.options = std::move(options);
    return descriptor;
}

/** @brief Returns the anchor presets as enum options, led by the custom entry.
 */
[[nodiscard]] std::vector<PropertyEnumOption> preset_options() {
    return {{"custom", "Custom"},
            {"top_left", "Top left"},
            {"top_right", "Top right"},
            {"bottom_left", "Bottom left"},
            {"bottom_right", "Bottom right"},
            {"center_left", "Centre left"},
            {"center_top", "Centre top"},
            {"center_right", "Centre right"},
            {"center_bottom", "Centre bottom"},
            {"center", "Centre"},
            {"left_wide", "Left wide"},
            {"top_wide", "Top wide"},
            {"right_wide", "Right wide"},
            {"bottom_wide", "Bottom wide"},
            {"vcenter_wide", "Centre wide"},
            {"hcenter_wide", "Middle wide"},
            {"full_rect", "Full rect"}};
}

[[nodiscard]] std::
    optional<ui::LayoutPreset>
    /**
     * @brief Maps a preset key to its layout preset.
     * @param key Preset key.
     * @return The preset, or nothing for the custom or an unknown key.
     */
    preset_from(std::string_view key) {
    static const std::vector<std::pair<std::string_view, ui::LayoutPreset>>
        table{{"top_left", ui::LayoutPreset::TopLeft},
              {"top_right", ui::LayoutPreset::TopRight},
              {"bottom_left", ui::LayoutPreset::BottomLeft},
              {"bottom_right", ui::LayoutPreset::BottomRight},
              {"center_left", ui::LayoutPreset::CenterLeft},
              {"center_top", ui::LayoutPreset::CenterTop},
              {"center_right", ui::LayoutPreset::CenterRight},
              {"center_bottom", ui::LayoutPreset::CenterBottom},
              {"center", ui::LayoutPreset::Center},
              {"left_wide", ui::LayoutPreset::LeftWide},
              {"top_wide", ui::LayoutPreset::TopWide},
              {"right_wide", ui::LayoutPreset::RightWide},
              {"bottom_wide", ui::LayoutPreset::BottomWide},
              {"vcenter_wide", ui::LayoutPreset::VCenterWide},
              {"hcenter_wide", ui::LayoutPreset::HCenterWide},
              {"full_rect", ui::LayoutPreset::FullRect}};
    const auto found = std::ranges::find_if(
        table, [key](const auto& entry) { return entry.first == key; });
    return found == table.end() ? std::nullopt : std::optional{found->second};
}

/** @brief Returns the sizing behaviours as enum options. */
[[nodiscard]] std::vector<PropertyEnumOption> size_flag_options() {
    return {{"fill", "Fill"},
            {"expand_fill", "Expand and fill"},
            {"shrink_begin", "Shrink to begin"},
            {"shrink_center", "Shrink to centre"},
            {"shrink_end", "Shrink to end"}};
}

/**
 * @brief Maps a sizing key to its size flags.
 * @param key Sizing key.
 * @return The flags, defaulting to fill for an unknown key.
 */
[[nodiscard]] ui::SizeFlags size_flags_from(std::string_view key) {
    if (key == "expand_fill") {
        return ui::SizeFlags::ExpandFill;
    }
    if (key == "shrink_center") {
        return ui::SizeFlags::ShrinkCenter;
    }
    if (key == "shrink_end") {
        return ui::SizeFlags::ShrinkEnd;
    }
    if (key == "shrink_begin") {
        return ui::SizeFlags::None;
    }
    return ui::SizeFlags::Fill;
}

/**
 * @brief Maps a mouse filter key to its value, defaulting to stop.
 * @param key Mouse filter key.
 */
[[nodiscard]] ui::MouseFilter mouse_filter_from(std::string_view key) {
    if (key == "pass") {
        return ui::MouseFilter::Pass;
    }
    if (key == "ignore") {
        return ui::MouseFilter::Ignore;
    }
    return ui::MouseFilter::Stop;
}

/**
 * @brief Maps a focus mode key to its value, defaulting to none.
 * @param key Focus mode key.
 */
[[nodiscard]] ui::FocusMode focus_mode_from(std::string_view key) {
    if (key == "click") {
        return ui::FocusMode::Click;
    }
    if (key == "all") {
        return ui::FocusMode::All;
    }
    return ui::FocusMode::None;
}

/**
 * @brief Maps an alignment key to a horizontal alignment, defaulting to left.
 * @param key Alignment key.
 */
[[nodiscard]] ui::HorizontalAlignment horizontal_from(std::string_view key) {
    if (key == "center") {
        return ui::HorizontalAlignment::Center;
    }
    if (key == "right") {
        return ui::HorizontalAlignment::Right;
    }
    return ui::HorizontalAlignment::Left;
}

/**
 * @brief Maps an alignment key to a vertical alignment, defaulting to top.
 * @param key Alignment key.
 */
[[nodiscard]] ui::VerticalAlignment vertical_from(std::string_view key) {
    if (key == "center") {
        return ui::VerticalAlignment::Center;
    }
    if (key == "bottom") {
        return ui::VerticalAlignment::Bottom;
    }
    return ui::VerticalAlignment::Top;
}

/**
 * @brief Appends the layout, visibility, input and modulate properties shared
 * by every control type.
 * @param type Type that receives the properties.
 */
void add_layout_properties(ComponentTypeDescriptor& type) {
    type.properties.push_back(
        choice("preset", "Anchors preset", preset_options(), "custom"));
    type.properties.push_back(
        number("anchor_left", "Anchor left", 0.0F, Span{0.0F, 1.0F}));
    type.properties.push_back(
        number("anchor_top", "Anchor top", 0.0F, Span{0.0F, 1.0F}));
    type.properties.push_back(
        number("anchor_right", "Anchor right", 0.0F, Span{0.0F, 1.0F}));
    type.properties.push_back(
        number("anchor_bottom", "Anchor bottom", 0.0F, Span{0.0F, 1.0F}));
    type.properties.push_back(number("offset_left", "Offset left", 0.0F,
                                     Span{-8192.0F, 8192.0F, 1.0F}));
    type.properties.push_back(number("offset_top", "Offset top", 0.0F,
                                     Span{-8192.0F, 8192.0F, 1.0F}));
    type.properties.push_back(number("offset_right", "Offset right", 0.0F,
                                     Span{-8192.0F, 8192.0F, 1.0F}));
    type.properties.push_back(number("offset_bottom", "Offset bottom", 0.0F,
                                     Span{-8192.0F, 8192.0F, 1.0F}));
    type.properties.push_back(
        number("min_width", "Minimum width", 0.0F, Span{0.0F, 8192.0F, 1.0F}));
    type.properties.push_back(number("min_height", "Minimum height", 0.0F,
                                     Span{0.0F, 8192.0F, 1.0F}));
    type.properties.push_back(choice("h_size_flags", "Horizontal sizing",
                                     size_flag_options(), "fill"));
    type.properties.push_back(
        choice("v_size_flags", "Vertical sizing", size_flag_options(), "fill"));
    type.properties.push_back(
        number("stretch_ratio", "Stretch ratio", 1.0F, Span{0.0F, 64.0F}));
    type.properties.push_back(scalar("visible", "Visible", make_bool(true)));
    type.properties.push_back(
        scalar("clip_contents", "Clip contents", make_bool(false)));
    type.properties.push_back(choice(
        "mouse_filter", "Mouse filter",
        {{"stop", "Stop"}, {"pass", "Pass"}, {"ignore", "Ignore"}}, "stop"));
    type.properties.push_back(
        choice("focus_mode", "Focus mode",
               {{"none", "None"}, {"click", "Click"}, {"all", "All"}}, "none"));
    type.properties.push_back(
        scalar("modulate", "Modulate", make_color(Color{1.0F, 1.0F, 1.0F})));
    type.properties.push_back(
        number("opacity", "Opacity", 1.0F, Span{0.0F, 1.0F}));
    type.properties.push_back(
        scalar("theme_type", "Theme variation", make_string(std::string{})));
}

/**
 * @brief Applies the shared layout, visibility, input and modulate properties
 * of a record to a control.
 * @param control Control to update.
 * @param record Record that holds the properties.
 */
void apply_layout(ui::Control& control, const ComponentRecord& record) {
    const std::string preset = property_string(record, "preset", "custom");
    if (const std::optional<ui::LayoutPreset> layout = preset_from(preset);
        layout.has_value()) {
        control.set_anchors_preset(*layout, false);
    } else {
        control.set_anchor(ui::Side::Left,
                           property_float(record, "anchor_left"), false);
        control.set_anchor(ui::Side::Top, property_float(record, "anchor_top"),
                           false);
        control.set_anchor(ui::Side::Right,
                           property_float(record, "anchor_right"), false);
        control.set_anchor(ui::Side::Bottom,
                           property_float(record, "anchor_bottom"), false);
    }
    control.set_offset(ui::Side::Left, property_float(record, "offset_left"));
    control.set_offset(ui::Side::Top, property_float(record, "offset_top"));
    control.set_offset(ui::Side::Right, property_float(record, "offset_right"));
    control.set_offset(ui::Side::Bottom,
                       property_float(record, "offset_bottom"));
    control.set_custom_minimum_size({property_float(record, "min_width"),
                                     property_float(record, "min_height")});
    control.set_h_size_flags(
        size_flags_from(property_string(record, "h_size_flags", "fill")));
    control.set_v_size_flags(
        size_flags_from(property_string(record, "v_size_flags", "fill")));
    control.set_stretch_ratio(property_float(record, "stretch_ratio", 1.0F));
    control.set_visible(property_bool(record, "visible", true));
    control.set_clip_contents(property_bool(record, "clip_contents", false));
    control.set_mouse_filter(
        mouse_filter_from(property_string(record, "mouse_filter", "stop")));
    control.set_focus_mode(
        focus_mode_from(property_string(record, "focus_mode", "none")));
    const Color tint =
        property_color(record, "modulate", Color{1.0F, 1.0F, 1.0F});
    control.set_modulate(ui::Color4{tint.r, tint.g, tint.b,
                                    property_float(record, "opacity", 1.0F)});
    control.set_theme_type_variation(property_string(record, "theme_type"));
}

/**
 * @brief Overrides the font size of a control when the record sets a positive
 * size.
 * @param control Control to update.
 * @param record Record that holds the font size.
 */
void apply_font_size(ui::Control& control, const ComponentRecord& record) {
    const float size = property_float(record, "font_size");
    if (size > 0.0F) {
        control.add_font_size_override("font_size", size);
    }
}

/** Base adapter that attaches a control of type T to the entity and applies the
 * shared layout plus widget-specific properties. */
template <typename T> class UiAdapter : public ComponentAdapter {
  public:
    void create(const ComponentContext& context) const override {
        if (context.scene.find_ui_control(context.entity) != nullptr) {
            return;
        }
        context.scene.attach_ui_control(context.entity, std::make_unique<T>());
        if (ui::Control* made = context.scene.find_ui_control(context.entity);
            made != nullptr) {
            made->set_name(context.owner.name);
        }
        apply(context);
    }

    void apply(const ComponentContext& context) const override {
        ui::Control* control = context.scene.find_ui_control(context.entity);
        auto* widget = dynamic_cast<T*>(control);
        if (widget == nullptr) {
            return;
        }
        apply_layout(*widget, context.record);
        apply_widget(*widget, context.record);
    }

    void remove(Scene& scene, EntityHandle entity) const override {
        scene.detach_ui_control(entity);
    }

  protected:
    /**
     * @brief Applies the widget-specific properties of a record.
     * @param control Control to update.
     * @param record Record that holds the properties.
     */
    virtual void apply_widget(T& control,
                              const ComponentRecord& record) const = 0;
};

/** Adapter that applies the authored properties of a panel. */
class PanelAdapter final : public UiAdapter<ui::Panel> {
  protected:
    void apply_widget(ui::Panel&, const ComponentRecord&) const override {}
};

/** Adapter that applies the authored properties of a label. */
class LabelAdapter final : public UiAdapter<ui::Label> {
  protected:
    void apply_widget(ui::Label& control,
                      const ComponentRecord& record) const override {
        control.set_text(property_string(record, "text"));
        control.set_horizontal_alignment(
            horizontal_from(property_string(record, "align", "left")));
        control.set_vertical_alignment(
            vertical_from(property_string(record, "valign", "top")));
        apply_font_size(control, record);
        if (property_bool(record, "override_color", false)) {
            const Color color = property_color(record, "color");
            control.add_color_override(
                "font_color", ui::Color4{color.r, color.g, color.b, 1.0F});
        }
    }
};

/** Adapter that applies the authored properties of a progress bar. */
class ProgressBarAdapter final : public UiAdapter<ui::ProgressBar> {
  protected:
    void apply_widget(ui::ProgressBar& control,
                      const ComponentRecord& record) const override {
        control.set_minimum(property_float(record, "minimum"));
        control.set_maximum(property_float(record, "maximum", 100.0F));
        control.set_value(property_float(record, "value"));
        const std::string fill =
            property_string(record, "fill_mode", "begin_to_end");
        if (fill == "end_to_begin") {
            control.set_fill_mode(ui::FillMode::EndToBegin);
        } else if (fill == "top_to_bottom") {
            control.set_fill_mode(ui::FillMode::TopToBottom);
        } else if (fill == "bottom_to_top") {
            control.set_fill_mode(ui::FillMode::BottomToTop);
        } else {
            control.set_fill_mode(ui::FillMode::BeginToEnd);
        }
        control.set_show_percentage(
            property_bool(record, "show_percentage", true));
    }
};

/** Adapter that applies the authored properties of a slider. */
class SliderAdapter final : public UiAdapter<ui::Slider> {
  protected:
    void apply_widget(ui::Slider& control,
                      const ComponentRecord& record) const override {
        control.set_vertical(property_bool(record, "vertical", false));
        control.set_minimum(property_float(record, "minimum"));
        control.set_maximum(property_float(record, "maximum", 100.0F));
        control.set_step(property_float(record, "step", 1.0F));
        control.set_value(property_float(record, "value"));
    }
};

/** Adapter that applies the authored properties of a button. */
class ButtonAdapter final : public UiAdapter<ui::Button> {
  protected:
    void apply_widget(ui::Button& control,
                      const ComponentRecord& record) const override {
        control.set_text(property_string(record, "text"));
        control.set_disabled(property_bool(record, "disabled", false));
        control.set_toggle_mode(property_bool(record, "toggle_mode", false));
        control.set_pressed(property_bool(record, "pressed", false));
        control.set_horizontal_alignment(
            horizontal_from(property_string(record, "align", "center")));
        apply_font_size(control, record);
    }
};

/** Adapter that applies the authored properties of a check box. */
class CheckBoxAdapter final : public UiAdapter<ui::CheckBox> {
  protected:
    void apply_widget(ui::CheckBox& control,
                      const ComponentRecord& record) const override {
        control.set_text(property_string(record, "text"));
        control.set_disabled(property_bool(record, "disabled", false));
        control.set_pressed(property_bool(record, "pressed", false));
        apply_font_size(control, record);
    }
};

/** Adapter that applies the authored properties of a line edit. */
class LineEditAdapter final : public UiAdapter<ui::LineEdit> {
  protected:
    void apply_widget(ui::LineEdit& control,
                      const ComponentRecord& record) const override {
        control.set_text(property_string(record, "text"));
        control.set_placeholder(property_string(record, "placeholder"));
        control.set_editable(property_bool(record, "editable", true));
        control.set_secret(property_bool(record, "secret", false));
        control.set_max_length(
            static_cast<std::size_t>(property_int(record, "max_length")));
        apply_font_size(control, record);
    }
};

/** Adapter that applies the authored properties of a box container. */
class BoxContainerAdapter final : public UiAdapter<ui::BoxContainer> {
  protected:
    void apply_widget(ui::BoxContainer& control,
                      const ComponentRecord& record) const override {
        control.set_vertical(property_bool(record, "vertical", true));
        const float separation = property_float(record, "separation", -1.0F);
        if (separation >= 0.0F) {
            control.add_constant_override("separation", separation);
        }
    }
};

/** Adapter that applies the authored properties of a margin container. */
class MarginContainerAdapter final : public UiAdapter<ui::MarginContainer> {
  protected:
    void apply_widget(ui::MarginContainer& control,
                      const ComponentRecord& record) const override {
        control.add_constant_override("margin_left",
                                      property_float(record, "margin_left"));
        control.add_constant_override("margin_top",
                                      property_float(record, "margin_top"));
        control.add_constant_override("margin_right",
                                      property_float(record, "margin_right"));
        control.add_constant_override("margin_bottom",
                                      property_float(record, "margin_bottom"));
    }
};

/** Adapter that applies the authored properties of a center container. */
class CenterContainerAdapter final : public UiAdapter<ui::CenterContainer> {
  protected:
    void apply_widget(ui::CenterContainer&,
                      const ComponentRecord&) const override {}
};

/** Adapter that applies the authored properties of a panel container. */
class PanelContainerAdapter final : public UiAdapter<ui::PanelContainer> {
  protected:
    void apply_widget(ui::PanelContainer&,
                      const ComponentRecord&) const override {}
};

/** Adapter that applies the authored properties of a grid container. */
class GridContainerAdapter final : public UiAdapter<ui::GridContainer> {
  protected:
    void apply_widget(ui::GridContainer& control,
                      const ComponentRecord& record) const override {
        control.set_columns(
            static_cast<std::uint32_t>(property_int(record, "columns", 1)));
        control.add_constant_override("h_separation",
                                      property_float(record, "h_separation"));
        control.add_constant_override("v_separation",
                                      property_float(record, "v_separation"));
    }
};

/** Adapter that applies the authored properties of a scroll container. */
class ScrollContainerAdapter final : public UiAdapter<ui::ScrollContainer> {
  protected:
    void apply_widget(ui::ScrollContainer& control,
                      const ComponentRecord& record) const override {
        control.set_horizontal_scroll_enabled(
            property_bool(record, "horizontal", true));
        control.set_vertical_scroll_enabled(
            property_bool(record, "vertical", true));
    }
};

/** Adapter that applies the authored properties of a tab container. */
class TabContainerAdapter final : public UiAdapter<ui::TabContainer> {
  protected:
    void apply_widget(ui::TabContainer& control,
                      const ComponentRecord& record) const override {
        if (const PropertyValue* titles = record.find("tabs");
            titles != nullptr) {
            for (std::size_t index = 0; index < titles->items.size(); ++index) {
                control.set_tab_title(index, titles->items[index].text);
            }
        }
        control.set_current_tab(
            static_cast<std::size_t>(property_int(record, "current")));
    }
};

/**
 * @brief Builds a ui component type with the shared layout properties.
 * @param key Component type key.
 * @param label Display label.
 * @return Type in the Interface category.
 */
[[nodiscard]] ComponentTypeDescriptor widget_type(std::string_view key,
                                                  std::string label) {
    ComponentTypeDescriptor type;
    type.key = std::string{key};
    type.label = std::move(label);
    type.category = "Interface";
    add_layout_properties(type);
    return type;
}

} // namespace

void register_ui_component_types(ComponentRegistry& registry) {
    std::vector<ComponentTypeDescriptor> types;

    types.push_back(widget_type(component_keys::ui_panel, "Panel"));

    ComponentTypeDescriptor label =
        widget_type(component_keys::ui_label, "Label");
    label.properties.push_back(
        scalar("text", "Text", make_string(std::string{"Label"})));
    label.properties.push_back(choice(
        "align", "Horizontal alignment",
        {{"left", "Left"}, {"center", "Centre"}, {"right", "Right"}}, "left"));
    label.properties.push_back(choice(
        "valign", "Vertical alignment",
        {{"top", "Top"}, {"center", "Centre"}, {"bottom", "Bottom"}}, "top"));
    label.properties.push_back(
        number("font_size", "Font size", 0.0F, Span{0.0F, 256.0F, 1.0F}));
    label.properties.push_back(
        scalar("override_color", "Override colour", make_bool(false)));
    label.properties.push_back(
        scalar("color", "Colour", make_color(Color{0.88F, 0.90F, 0.93F})));
    types.push_back(std::move(label));

    ComponentTypeDescriptor bar =
        widget_type(component_keys::ui_progress_bar, "Progress Bar");
    bar.properties.push_back(
        number("minimum", "Minimum", 0.0F, Span{-1.0e6F, 1.0e6F, 1.0F}));
    bar.properties.push_back(
        number("maximum", "Maximum", 100.0F, Span{-1.0e6F, 1.0e6F, 1.0F}));
    bar.properties.push_back(
        number("value", "Value", 0.0F, Span{-1.0e6F, 1.0e6F, 1.0F}));
    bar.properties.push_back(choice("fill_mode", "Fill mode",
                                    {{"begin_to_end", "Begin to end"},
                                     {"end_to_begin", "End to begin"},
                                     {"top_to_bottom", "Top to bottom"},
                                     {"bottom_to_top", "Bottom to top"}},
                                    "begin_to_end"));
    bar.properties.push_back(
        scalar("show_percentage", "Show percentage", make_bool(true)));
    types.push_back(std::move(bar));

    ComponentTypeDescriptor slider =
        widget_type(component_keys::ui_slider, "Slider");
    slider.properties.push_back(
        scalar("vertical", "Vertical", make_bool(false)));
    slider.properties.push_back(
        number("minimum", "Minimum", 0.0F, Span{-1.0e6F, 1.0e6F, 1.0F}));
    slider.properties.push_back(
        number("maximum", "Maximum", 100.0F, Span{-1.0e6F, 1.0e6F, 1.0F}));
    slider.properties.push_back(
        number("step", "Step", 1.0F, Span{0.0F, 1.0e6F, 0.01F}));
    slider.properties.push_back(
        number("value", "Value", 0.0F, Span{-1.0e6F, 1.0e6F, 1.0F}));
    types.push_back(std::move(slider));

    ComponentTypeDescriptor button =
        widget_type(component_keys::ui_button, "Button");
    button.properties.push_back(
        scalar("text", "Text", make_string(std::string{"Button"})));
    button.properties.push_back(
        scalar("disabled", "Disabled", make_bool(false)));
    button.properties.push_back(
        scalar("toggle_mode", "Toggle mode", make_bool(false)));
    button.properties.push_back(scalar("pressed", "Pressed", make_bool(false)));
    button.properties.push_back(
        choice("align", "Alignment",
               {{"left", "Left"}, {"center", "Centre"}, {"right", "Right"}},
               "center"));
    button.properties.push_back(
        number("font_size", "Font size", 0.0F, Span{0.0F, 256.0F, 1.0F}));
    types.push_back(std::move(button));

    ComponentTypeDescriptor check =
        widget_type(component_keys::ui_check_box, "Check Box");
    check.properties.push_back(
        scalar("text", "Text", make_string(std::string{"Check"})));
    check.properties.push_back(scalar("pressed", "Checked", make_bool(false)));
    check.properties.push_back(
        scalar("disabled", "Disabled", make_bool(false)));
    check.properties.push_back(
        number("font_size", "Font size", 0.0F, Span{0.0F, 256.0F, 1.0F}));
    types.push_back(std::move(check));

    ComponentTypeDescriptor edit =
        widget_type(component_keys::ui_line_edit, "Line Edit");
    edit.properties.push_back(
        scalar("text", "Text", make_string(std::string{})));
    edit.properties.push_back(
        scalar("placeholder", "Placeholder", make_string(std::string{})));
    edit.properties.push_back(scalar("editable", "Editable", make_bool(true)));
    edit.properties.push_back(scalar("secret", "Secret", make_bool(false)));
    edit.properties.push_back(
        scalar("max_length", "Maximum length", make_int(0)));
    edit.properties.push_back(
        number("font_size", "Font size", 0.0F, Span{0.0F, 256.0F, 1.0F}));
    types.push_back(std::move(edit));

    ComponentTypeDescriptor box =
        widget_type(component_keys::ui_box_container, "Box Container");
    box.properties.push_back(scalar("vertical", "Vertical", make_bool(true)));
    box.properties.push_back(
        number("separation", "Separation", -1.0F, Span{-1.0F, 512.0F, 1.0F}));
    types.push_back(std::move(box));

    ComponentTypeDescriptor margin =
        widget_type(component_keys::ui_margin_container, "Margin Container");
    margin.properties.push_back(
        number("margin_left", "Left", 0.0F, Span{0.0F, 4096.0F, 1.0F}));
    margin.properties.push_back(
        number("margin_top", "Top", 0.0F, Span{0.0F, 4096.0F, 1.0F}));
    margin.properties.push_back(
        number("margin_right", "Right", 0.0F, Span{0.0F, 4096.0F, 1.0F}));
    margin.properties.push_back(
        number("margin_bottom", "Bottom", 0.0F, Span{0.0F, 4096.0F, 1.0F}));
    types.push_back(std::move(margin));

    types.push_back(
        widget_type(component_keys::ui_center_container, "Centre Container"));
    types.push_back(
        widget_type(component_keys::ui_panel_container, "Panel Container"));

    ComponentTypeDescriptor grid =
        widget_type(component_keys::ui_grid_container, "Grid Container");
    grid.properties.push_back(scalar("columns", "Columns", make_int(1)));
    grid.properties.push_back(number("h_separation", "Column separation", 6.0F,
                                     Span{0.0F, 512.0F, 1.0F}));
    grid.properties.push_back(number("v_separation", "Row separation", 6.0F,
                                     Span{0.0F, 512.0F, 1.0F}));
    types.push_back(std::move(grid));

    ComponentTypeDescriptor scroll =
        widget_type(component_keys::ui_scroll_container, "Scroll Container");
    scroll.properties.push_back(
        scalar("horizontal", "Horizontal scrolling", make_bool(true)));
    scroll.properties.push_back(
        scalar("vertical", "Vertical scrolling", make_bool(true)));
    types.push_back(std::move(scroll));

    ComponentTypeDescriptor tabs =
        widget_type(component_keys::ui_tab_container, "Tab Container");
    PropertyDescriptor titles =
        scalar("tabs", "Tab titles", make_array(std::vector<PropertyValue>{}));
    titles.element_type = PropertyType::String;
    titles.max_items = 32;
    tabs.properties.push_back(std::move(titles));
    tabs.properties.push_back(scalar("current", "Current tab", make_int(0)));
    types.push_back(std::move(tabs));

    for (ComponentTypeDescriptor& type : types) {
        for (const ComponentTypeDescriptor& other : types) {
            if (other.key != type.key) {
                type.conflicting_types.push_back(other.key);
            }
        }
    }

    std::vector<std::unique_ptr<ComponentAdapter>> adapters;
    adapters.push_back(std::make_unique<PanelAdapter>());
    adapters.push_back(std::make_unique<LabelAdapter>());
    adapters.push_back(std::make_unique<ProgressBarAdapter>());
    adapters.push_back(std::make_unique<SliderAdapter>());
    adapters.push_back(std::make_unique<ButtonAdapter>());
    adapters.push_back(std::make_unique<CheckBoxAdapter>());
    adapters.push_back(std::make_unique<LineEditAdapter>());
    adapters.push_back(std::make_unique<BoxContainerAdapter>());
    adapters.push_back(std::make_unique<MarginContainerAdapter>());
    adapters.push_back(std::make_unique<CenterContainerAdapter>());
    adapters.push_back(std::make_unique<PanelContainerAdapter>());
    adapters.push_back(std::make_unique<GridContainerAdapter>());
    adapters.push_back(std::make_unique<ScrollContainerAdapter>());
    adapters.push_back(std::make_unique<TabContainerAdapter>());

    for (std::size_t index = 0; index < types.size(); ++index) {
        registry.add(std::move(types[index]), std::move(adapters[index]));
    }
}

} // namespace voxel
