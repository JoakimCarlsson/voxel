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

} // namespace

std::unique_ptr<ComponentAdapter> make_ui_adapter(std::string_view key) {
    return std::make_unique<UiAdapter>(key);
}

} // namespace voxel
