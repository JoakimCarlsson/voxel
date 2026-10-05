#include "subsystems/particles/particles_subsystem.hpp"

#include "app/authoring.hpp"
#include "app/editor_context.hpp"
#include "app/subsystem.hpp"
#include "app/theme.hpp"
#include "panels/property_table.hpp"
#include "subsystems/particles/particle_effect_editor.hpp"
#include "viewport/gizmo_draw.hpp"

#include <exception>
#include <memory>
#include <optional>
#include <string>
#include <voxel/asset_library.hpp>
#include <voxel/scene.hpp>

namespace voxel::editor {
namespace {

constexpr float direction_length = 0.6F;

/**
 * @brief Finds the live scene emitter previewing an entity.
 * @param context Editor state providing the scene and preview mapping.
 * @param entity Authored entity.
 * @return The emitter, or null when there is no scene, preview entity or
 * emitter.
 */
[[nodiscard]] ParticleEmitter* preview_emitter(EditorContext& context,
                                               Guid entity) {
    if (context.scene == nullptr) {
        return nullptr;
    }
    const EntityHandle handle = context.preview.entity_for(entity);
    if (!handle.valid() || !context.scene->has_entity(handle)) {
        return nullptr;
    }
    const ParticleEmitterHandle emitter =
        context.scene->find_particle_emitter(handle);
    if (!emitter.valid()) {
        return nullptr;
    }
    return &context.scene->particles().emitter(emitter);
}

/**
 * @brief Loads the effect asset referenced by an emitter component.
 * @param context Editor state providing the asset library.
 * @param component Emitter component.
 * @return The effect, or null when the reference is missing or fails to load.
 */
[[nodiscard]] const ParticleEffectAsset*
effect_of(EditorContext& context, const ComponentRecord& component) {
    const AssetReference reference = property_asset(component, "effect");
    if (!reference.asset.valid() ||
        context.assets.index().path_for(reference.asset).empty()) {
        return nullptr;
    }
    try {
        return &context.assets.particle_effect(reference);
    } catch (const std::exception&) {
        return nullptr;
    }
}

/**
 * @brief Draws an emission shape as circles, a box or a point, scaled by the
 * entity's average scale.
 * @param draw Gizmo drawing helper.
 * @param global Global transform of the emitter entity.
 * @param emission Emission shape and size.
 * @param stroke Line colour and thickness.
 */
void draw_shape(const GizmoDraw& draw, const Transform& global,
                const ParticleEmission& emission, GizmoStroke stroke) {
    const Vec3 center = transform_point(global, emission.offset);
    const Vec3 scale = basis_scale(global.basis);
    const float uniform = (scale.x + scale.y + scale.z) / 3.0F;
    switch (emission.shape) {
    case ParticleEmissionShape::Sphere:
    case ParticleEmissionShape::SphereSurface: {
        const float radius = emission.sphere_radius * uniform;
        draw.circle(GizmoCircle{center, global.basis.x, radius}, stroke);
        draw.circle(GizmoCircle{center, global.basis.y, radius}, stroke);
        draw.circle(GizmoCircle{center, global.basis.z, radius}, stroke);
        break;
    }
    case ParticleEmissionShape::Box:
        draw.box(Transform{global.basis, center},
                 Aabb{-emission.box_extents, emission.box_extents}, stroke);
        break;
    case ParticleEmissionShape::Ring: {
        const float axis_size = length(emission.ring_axis);
        const Vec3 axis =
            global.basis *
            (axis_size > 0.0F ? emission.ring_axis / axis_size : world_up);
        const Vec3 normal = length(axis) > 0.0F ? normalize(axis) : world_up;
        const Vec3 lift = normal * (emission.ring_height * 0.5F * uniform);
        for (const Vec3 offset : {lift, -lift}) {
            draw.circle(GizmoCircle{center + offset, normal,
                                    emission.ring_radius * uniform},
                        stroke);
            if (emission.ring_inner_radius > 0.0F) {
                draw.circle(GizmoCircle{center + offset, normal,
                                        emission.ring_inner_radius * uniform},
                            stroke);
            }
        }
        break;
    }
    case ParticleEmissionShape::Point:
        draw.marker(center, 4.0F, stroke);
        break;
    }
}

/** Inspector for particle emitter components, with live alive counts and
 * restart and burst controls. */
class ParticleEmitterInspector final : public InspectorContribution {
  public:
    /** @brief Returns the particle emitter component key. */
    [[nodiscard]] std::string_view component_type() const noexcept override {
        return component_keys::particle_emitter;
    }

    /**
     * @brief Draws the schema rows with the preview particle count, then the
     * Edit effect, Restart and Burst buttons.
     * @param context Editor state.
     * @param target Entity and component inspected.
     */
    void inspect(EditorContext& context,
                 const ComponentTarget& target) override {
        EntityEdit edit{context, target.entity};
        ComponentRecord* record =
            edit.valid() ? edit.component(target.component) : nullptr;
        const ComponentTypeDescriptor* type =
            context.components.find(component_keys::particle_emitter);
        if (record == nullptr || type == nullptr) {
            return;
        }
        if (begin_property_table("particle_emitter")) {
            for (const PropertyDescriptor& descriptor : type->properties) {
                for (PropertyEntry& entry : record->properties) {
                    if (entry.key == descriptor.key &&
                        property_value_row(context, descriptor, entry.value)) {
                        edit.track("Particle Emitter",
                                   DocumentChange::Structure);
                    }
                }
            }
            const ParticleEmitter* emitter =
                preview_emitter(context, target.entity);
            const ParticleEffectAsset* effect = effect_of(context, *record);
            if (effect != nullptr && effect->field.enabled) {
                property_readonly(
                    "Field particles",
                    emitter != nullptr
                        ? std::to_string(particle_field_count(
                              effect->field, emitter->amount_ratio()))
                        : std::string{"-"});
            } else {
                property_readonly("Alive",
                                  emitter != nullptr
                                      ? std::to_string(emitter->alive())
                                      : std::string{"-"});
            }
            end_property_table();
        }

        const AssetReference reference = property_asset(*record, "effect");
        const std::string path =
            reference.asset.valid()
                ? context.assets.index().path_for(reference.asset)
                : std::string{};
        ImGui::BeginDisabled(path.empty());
        if (ImGui::Button("Edit effect")) {
            open_particle_effect(path);
        }
        ImGui::EndDisabled();
        ImGui::SameLine();
        if (ImGui::Button("Restart")) {
            if (ParticleEmitter* emitter =
                    preview_emitter(context, target.entity)) {
                emitter->restart();
            }
        }
        ImGui::SameLine();
        if (ImGui::Button("Burst")) {
            if (ParticleEmitter* emitter =
                    preview_emitter(context, target.entity)) {
                const ParticleEffectAsset* effect = effect_of(context, *record);
                emitter->burst(effect != nullptr ? effect->amount : 16U);
            }
        }
        if (ImGui::IsItemHovered()) {
            ImGui::SetTooltip("Emit a full amount at once in the viewport");
        }
    }
};

/** Viewport gizmo showing an emitter's marker and, when selected, its field box
 * or emission shape, direction, spread and particle bounds. */
class ParticleEmitterGizmo final : public GizmoContribution {
  public:
    /** @brief Returns the particle emitter component key. */
    [[nodiscard]] std::string_view component_type() const noexcept override {
        return component_keys::particle_emitter;
    }

    /**
     * @brief Draws the marker, labels a missing effect and, when selected, the
     * field box or emission shape, direction arrow, spread cone and live
     * particle bounds.
     * @param draw Gizmo drawing helper.
     * @param context Editor state.
     * @param entity Entity owning the component.
     * @param component Emitter component.
     * @param selected Whether the entity is selected.
     */
    void draw(const GizmoDraw& draw, EditorContext& context, Guid entity,
              const ComponentRecord& component, bool selected) const override {
        const Document* document = context.document();
        if (document == nullptr) {
            return;
        }
        const Transform global =
            node_global_transform(document->content(), entity);
        const ParticleEffectAsset* effect = effect_of(context, component);
        const ImU32 color =
            effect == nullptr ? palette().error
            : !component.enabled
                ? palette().text_disabled
                : (selected ? palette().accent : palette().text_secondary);
        const GizmoStroke stroke{color, selected ? 1.5F : 1.0F};
        draw.marker(global.origin, selected ? 7.0F : 5.0F, stroke);
        if (effect == nullptr) {
            if (selected) {
                draw.label(global.origin, color, "no effect");
            }
            return;
        }
        if (!selected) {
            return;
        }
        if (effect->field.enabled) {
            const Vec3 half = effect->field.extents * 0.5F;
            draw.box(Transform{Basis{}, global.origin}, Aabb{-half, half},
                     stroke);
            return;
        }
        draw_shape(draw, global, effect->emission, stroke);
        const float direction_size = length(effect->direction);
        if (direction_size > 0.0F) {
            const Vec3 direction =
                normalize(global.basis * (effect->direction / direction_size));
            draw.arrow(
                GizmoSegment{global.origin,
                             global.origin + (direction * direction_length)},
                stroke);
            if (effect->spread_degrees > 0.5F &&
                effect->spread_degrees < 89.0F) {
                draw.cone(GizmoCone{global.origin, direction,
                                    effect->spread_degrees, direction_length},
                          palette().text_disabled);
            }
        }
        const ParticleEmitter* emitter = preview_emitter(context, entity);
        if (emitter == nullptr) {
            return;
        }
        if (const std::optional<Aabb> bounds = emitter->bounds();
            bounds.has_value()) {
            draw.box(Transform{}, *bounds,
                     GizmoStroke{palette().text_disabled, 1.0F});
        }
    }
};

} // namespace

void register_particles_subsystem(SubsystemRegistry& registry) {
    registry.add_inspector(std::make_unique<ParticleEmitterInspector>());
    registry.add_gizmo(std::make_unique<ParticleEmitterGizmo>());
    registry.add_panel(std::make_unique<ParticleEffectPanel>());
}

} // namespace voxel::editor
