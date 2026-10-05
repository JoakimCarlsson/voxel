#include "scene/ui_component_adapters.hpp"

#include <algorithm>
#include <memory>
#include <string>
#include <utility>
#include <vector>
#include <voxel/component_adapter.hpp>
#include <voxel/scene.hpp>
#include <voxel/ui.hpp>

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

/** @brief Returns the sizing behaviours as enum options. */
[[nodiscard]] std::vector<PropertyEnumOption> size_flag_options() {
    return {{"fill", "Fill"},
            {"expand_fill", "Expand and fill"},
            {"shrink_begin", "Shrink to begin"},
            {"shrink_center", "Shrink to centre"},
            {"shrink_end", "Shrink to end"}};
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
 * @brief Converts the properties of an authored record to the form the control
 * tree applies.
 * @param record Record that holds the properties.
 */
[[nodiscard]] ui::Record ui_record_of(const ComponentRecord& record) {
    ui::Record result;
    for (const PropertyEntry& entry : record.properties) {
        const PropertyValue& value = entry.value;
        switch (value.type) {
        case PropertyType::Bool:
            result.add_number(entry.key, value.boolean ? 1.0 : 0.0);
            break;
        case PropertyType::Int:
            result.add_number(entry.key, static_cast<double>(value.integer));
            break;
        case PropertyType::Float:
            result.add_number(entry.key, static_cast<double>(value.number));
            break;
        case PropertyType::String:
        case PropertyType::Enum:
            result.add_text({entry.key, value.text});
            break;
        case PropertyType::Color:
            result.add_color(entry.key, ui::Color4{value.color.r, value.color.g,
                                                   value.color.b, 1.0F});
            break;
        case PropertyType::Array: {
            std::vector<std::string> items;
            items.reserve(value.items.size());
            for (const PropertyValue& item : value.items) {
                items.push_back(item.text);
            }
            result.add_list(entry.key, items);
            break;
        }
        default:
            break;
        }
    }
    return result;
}

/** Adapter that realizes a component record as a control of the control tree,
 * which applies the properties. */
class UiAdapter final : public ComponentAdapter {
  public:
    /**
     * @brief Creates an adapter for one component type.
     * @param key The component type key.
     */
    explicit UiAdapter(std::string_view key) : key_{key} {}

    void create(const ComponentContext& context) const override {
        if (context.scene.find_ui_node(context.entity)) {
            return;
        }
        const ui::Node made =
            context.scene.attach_ui_node(context.entity, key_);
        made.set_name(context.owner.name);
        apply(context);
    }

    void apply(const ComponentContext& context) const override {
        const ui::Node control = context.scene.find_ui_node(context.entity);
        if (!control) {
            return;
        }
        context.scene.ui().apply_record(control, key_,
                                        ui_record_of(context.record));
    }

    void remove(Scene& scene, EntityHandle entity) const override {
        scene.detach_ui_node(entity);
    }

  private:
    std::string key_;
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

    for (std::size_t index = 0; index < types.size(); ++index) {
        const std::string key = types[index].key;
        registry.add(std::move(types[index]), std::make_unique<UiAdapter>(key));
    }
}

} // namespace voxel
