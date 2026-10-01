#include "subsystems/voxel/voxel_inspector.hpp"

#include "app/authoring.hpp"
#include "app/editor_context.hpp"
#include "app/subsystem.hpp"
#include "app/theme.hpp"
#include "panels/property_table.hpp"
#include "viewport/gizmo_draw.hpp"

#include <memory>
#include <string>
#include <voxel/asset_library.hpp>
#include <voxel/vox_model.hpp>

namespace voxel::editor {
namespace {

/** Inspector for voxel model components, showing the model size in metres. */
class VoxelModelInspector final : public InspectorContribution {
  public:
    /** @brief Returns the voxel model component key. */
    [[nodiscard]] std::string_view component_type() const noexcept override {
        return component_keys::voxel_model;
    }

    /**
     * @brief Draws the schema rows, tracking each edit, and the read-only model
     * size.
     * @param context Editor state.
     * @param target Entity and component inspected.
     */
    void inspect(EditorContext& context,
                 const ComponentTarget& target) override {
        EntityEdit edit{context, target.entity};
        ComponentRecord* record =
            edit.valid() ? edit.component(target.component) : nullptr;
        const ComponentTypeDescriptor* type =
            context.components.find(component_keys::voxel_model);
        if (record == nullptr || type == nullptr ||
            !begin_property_table("voxel_model")) {
            return;
        }
        for (const PropertyDescriptor& descriptor : type->properties) {
            PropertyValue* value = nullptr;
            for (PropertyEntry& entry : record->properties) {
                if (entry.key == descriptor.key) {
                    value = &entry.value;
                }
            }
            if (value == nullptr) {
                continue;
            }
            static_cast<void>(property_value_row(context, descriptor, *value));
            edit.track("Voxel Model", DocumentChange::Structure);
        }
        const Aabb bounds = entity_local_bounds(context.components,
                                                context.assets, edit.value());
        const Vec3 extent = bounds.max - bounds.min;
        property_readonly("Size", std::to_string(extent.x) + " x " +
                                      std::to_string(extent.y) + " x " +
                                      std::to_string(extent.z) + " m");
        end_property_table();
    }
};

/** Viewport gizmo outlining the bounds of a selected voxel body, coloured by
 * body mode. */
class VoxelBodyGizmo final : public GizmoContribution {
  public:
    /** @brief Returns the voxel body component key. */
    [[nodiscard]] std::string_view component_type() const noexcept override {
        return component_keys::voxel_body;
    }

    /**
     * @brief Draws the local bounds of a selected entity and, when anchored
     * below a height, the anchored slab.
     * @param draw Gizmo drawing helper.
     * @param context Editor state.
     * @param entity Entity owning the component.
     * @param component Component drawn.
     * @param selected Whether the entity is selected.
     */
    void draw(const GizmoDraw& draw, EditorContext& context, Guid entity,
              const ComponentRecord& component, bool selected) const override {
        const Document* document = context.document();
        if (document == nullptr || !selected) {
            return;
        }
        const Aabb local = node_local_bounds(context.components, context.assets,
                                             document->content(), entity);
        const Transform global =
            node_global_transform(document->content(), entity);
        const std::string mode = property_string(component, "mode", "static");
        const ImU32 color = mode == "dynamic"     ? palette().axis_y
                            : mode == "kinematic" ? palette().axis_z
                                                  : palette().text_secondary;
        draw.box(global, local, GizmoStroke{color, 1.0F});
        const auto anchor = static_cast<std::int32_t>(
            property_int(component, "anchor_below", -1));
        if (anchor >= 0) {
            const float height =
                static_cast<float>(anchor) * VoxelGrid::voxel_size_meters;
            const Aabb slab{Vec3{local.min.x, local.min.y, local.min.z},
                            Vec3{local.max.x, height, local.max.z}};
            draw.box(global, slab, GizmoStroke{palette().warning, 1.0F});
        }
    }
};

} // namespace

void register_voxel_subsystem(SubsystemRegistry& registry) {
    registry.add_inspector(std::make_unique<VoxelModelInspector>());
    registry.add_gizmo(std::make_unique<VoxelBodyGizmo>());
}

} // namespace voxel::editor
