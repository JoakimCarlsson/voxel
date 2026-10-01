#include "subsystems/particles/particle_effect_editor.hpp"

#include "app/console_log.hpp"
#include "app/editor_context.hpp"
#include "app/theme.hpp"
#include "panels/property_table.hpp"
#include "subsystems/particles/particle_widgets.hpp"

#include <algorithm>
#include <array>
#include <exception>
#include <imgui.h>
#include <voxel/asset_library.hpp>
#include <voxel/project.hpp>
#include <voxel/project_tree.hpp>
#include <voxel/scene.hpp>
#include <voxel/scene_particles.hpp>

namespace voxel::editor {
namespace {

constexpr const char* asset_payload = "voxel.editor.asset";

constexpr std::array<const char*, 5> shape_labels{
    "Point", "Sphere", "Sphere surface", "Box", "Ring"};
constexpr std::array<const char*, 3> collision_labels{"Disabled", "Rigid",
                                                      "Hide on contact"};
constexpr std::array<const char*, 4> sub_emitter_labels{
    "Disabled", "Constant", "At end", "At collision"};
constexpr std::array<const char*, 6> sprite_labels{"Soft", "Disc",   "Smoke",
                                                   "Cube", "Streak", "Ring"};
constexpr std::array<const char*, 3> billboard_labels{"Camera", "Velocity",
                                                      "Horizontal"};
constexpr std::array<const char*, 4> shading_labels{"Unlit", "Lit",
                                                    "Volumetric", "Analytic"};
constexpr std::array<const char*, 2> layer_labels{"Scene", "Sharp"};
constexpr std::array<const char*, 2> cover_labels{"Ignore", "Stop"};
constexpr std::array<const char*, 2> blend_labels{"Alpha", "Additive"};

/** @brief Returns the storage for the pending effect request. */
std::string& requested() {
    static std::string wanted;
    return wanted;
}

constexpr const char* panel_title = "Particle Effect";

/** @brief Returns the storage for the pointer to the panel's visibility flag.
 */
bool*& panel_visible() {
    static bool* visible = nullptr;
    return visible;
}

template <class Enum, std::size_t Count>
/**
 * @brief Draws a combo box row for an enum whose values index `labels`.
 * @param label Row label.
 * @param value Edited enum.
 * @param labels Display text of each enumerator, in order.
 * @return True when the selection changed.
 */
bool enum_combo(const char* label, Enum& value,
                const std::array<const char*, Count>& labels) {
    int current = static_cast<int>(value);
    if (!property_combo(label, current, labels)) {
        return false;
    }
    value = static_cast<Enum>(current);
    return true;
}

/**
 * @brief Draws a drag-integer row for an amount, clamped to a range.
 * @param label Row label.
 * @param value Edited amount.
 * @param low Minimum value.
 * @param high Maximum value.
 * @return True when the value changed.
 */
bool amount_row(const char* label, std::uint32_t& value, int low, int high) {
    property_label(label);
    ImGui::PushID(label);
    int current = static_cast<int>(value);
    const bool changed = ImGui::DragInt("##value", &current, 1.0F, low, high);
    ImGui::PopID();
    if (changed) {
        value = static_cast<std::uint32_t>(std::clamp(current, low, high));
    }
    return changed;
}

/**
 * @brief Draws a minimum and maximum pair with a button that expands a lifetime
 * curve editor.
 * @param label Row label.
 * @param parameter Edited parameter; the pair stays ordered.
 * @param speed Change per dragged pixel.
 * @param range Value range of the curve editor.
 * @return True when the range or curve changed.
 */
bool parameter_row(const char* label, ParticleParameter& parameter, float speed,
                   CurveRange range) {
    property_label(label);
    ImGui::PushID(label);
    ImGuiStorage* storage = ImGui::GetStateStorage();
    const ImGuiID open_id = ImGui::GetID("curve_open");
    bool open = storage->GetBool(open_id, false);
    const float button = ImGui::GetFrameHeight();
    ImGui::SetNextItemWidth(ImGui::GetContentRegionAvail().x - button -
                            ImGui::GetStyle().ItemInnerSpacing.x);
    std::array<float, 2> values{parameter.minimum, parameter.maximum};
    bool changed =
        ImGui::DragFloat2("##range", values.data(), speed, 0.0F, 0.0F, "%.3f");
    if (changed) {
        if (values[0] != parameter.minimum) {
            parameter.minimum = values[0];
            parameter.maximum = std::max(parameter.maximum, values[0]);
        } else {
            parameter.maximum = values[1];
            parameter.minimum = std::min(parameter.minimum, values[1]);
        }
    }
    if (ImGui::IsItemHovered()) {
        ImGui::SetTooltip("Minimum and maximum; each particle picks one "
                          "value between them");
    }
    ImGui::SameLine(0.0F, ImGui::GetStyle().ItemInnerSpacing.x);
    const bool curved = !parameter.curve.empty();
    if (curved) {
        ImGui::PushStyleColor(ImGuiCol_Button, to_vec4(palette().accent));
    }
    if (ImGui::Button("~", ImVec2{button, 0.0F})) {
        open = !open;
        storage->SetBool(open_id, open);
    }
    if (curved) {
        ImGui::PopStyleColor();
    }
    if (ImGui::IsItemHovered()) {
        ImGui::SetTooltip("Curve over the particle's lifetime");
    }
    if (open) {
        property_label("  over lifetime");
        changed = curve_editor("curve", parameter.curve, range) || changed;
    }
    ImGui::PopID();
    return changed;
}

/**
 * @brief Draws a labelled curve editor row.
 * @param label Row label.
 * @param curve Edited curve.
 * @param range Value range of the vertical axis.
 * @return True when the curve changed.
 */
bool curve_row(const char* label, ParticleCurve& curve, CurveRange range) {
    property_label(label);
    return curve_editor(label, curve, range);
}

/**
 * @brief Draws a labelled gradient editor row.
 * @param label Row label.
 * @param gradient Edited gradient.
 * @return True when the gradient changed.
 */
bool gradient_row(const char* label, ParticleGradient& gradient) {
    property_label(label);
    return gradient_editor(label, gradient);
}

/**
 * @brief Draws a reference to another particle effect, accepting dropped
 * `.particles` assets and offering Clear.
 * @param context Editor state providing the asset index.
 * @param label Row label.
 * @param reference Edited reference.
 * @return True when the reference changed.
 */
bool effect_reference_row(EditorContext& context, const char* label,
                          AssetReference& reference) {
    property_label(label);
    std::string text = "none";
    if (reference.asset.valid()) {
        text = context.assets.index().path_for(reference.asset);
        if (text.empty()) {
            text = "missing " + reference.last_known_path;
        }
    }
    ImGui::PushID(label);
    ImGui::Button(text.c_str(), ImVec2{-FLT_MIN, 0.0F});
    bool changed = false;
    if (ImGui::BeginPopupContextItem("reference")) {
        if (ImGui::MenuItem("Clear")) {
            reference = AssetReference{};
            changed = true;
        }
        ImGui::EndPopup();
    }
    if (ImGui::BeginDragDropTarget()) {
        if (const ImGuiPayload* payload =
                ImGui::AcceptDragDropPayload(asset_payload);
            payload != nullptr && payload->Data != nullptr) {
            const std::string dropped{static_cast<const char*>(payload->Data)};
            const Guid id = context.assets.index().id_for(dropped);
            if (id.valid() && entry_kind_of(dropped) == EntryKind::Particles) {
                reference = AssetReference{id, dropped};
                changed = true;
            }
        }
        ImGui::EndDragDropTarget();
    }
    ImGui::PopID();
    return changed;
}

/**
 * @brief Counts the live particles of every preview emitter playing an effect.
 * @param context Editor state providing the scene.
 * @param effect Identifier of the effect asset.
 * @return The total alive count, zero without a scene or a registered effect.
 */
[[nodiscard]] std::uint32_t preview_alive(EditorContext& context, Guid effect) {
    if (context.scene == nullptr) {
        return 0;
    }
    ParticleWorld& particles = context.scene->particles();
    const ParticleEffectHandle handle = particles.find_asset_effect(effect);
    std::uint32_t alive = 0;
    for (const ParticleEmitterHandle emitter : particles.emitters()) {
        if (handle.valid() && particles.emitter(emitter).effect() == handle) {
            alive += particles.emitter(emitter).alive();
        }
    }
    return alive;
}

} // namespace

void open_particle_effect(const std::string& relative) {
    requested() = relative;
    if (relative.empty()) {
        return;
    }
    if (panel_visible() != nullptr) {
        *panel_visible() = true;
    }
    if (ImGui::GetCurrentContext() != nullptr) {
        ImGui::SetWindowFocus(panel_title);
    }
}

void restart_particle_previews(EditorContext& context, Guid effect) {
    if (context.scene == nullptr || !effect.valid()) {
        return;
    }
    ParticleWorld& particles = context.scene->particles();
    const ParticleEffectHandle handle = particles.find_asset_effect(effect);
    if (!handle.valid()) {
        return;
    }
    for (const ParticleEmitterHandle emitter : particles.emitters()) {
        if (particles.emitter(emitter).effect() == handle) {
            particles.emitter(emitter).restart();
        }
    }
}

std::string ParticleEffectPanel::id() const {
    return "particle_effect";
}

std::string ParticleEffectPanel::title() const {
    return panel_title;
}

bool* ParticleEffectPanel::visible() noexcept {
    panel_visible() = &visible_;
    return &visible_;
}

void ParticleEffectPanel::load(EditorContext& context,
                               const std::string& relative) {
    error_.clear();
    dirty_ = false;
    relative_ = relative;
    asset_ = ParticleEffectAsset{};
    try {
        asset_ = load_particle_effect(context.assets.root() / relative);
    } catch (const std::exception& problem) {
        error_ = problem.what();
        relative_.clear();
    }
}

void ParticleEffectPanel::publish(EditorContext& context) {
    if (relative_.empty() || !asset_.id.valid()) {
        return;
    }
    context.assets.add_particle_effect(relative_, asset_);
    if (context.scene != nullptr) {
        reload_particle_effect(context.scene->particles(), context.assets,
                               asset_.id, asset_);
    }
}

void ParticleEffectPanel::save(EditorContext& context) {
    if (relative_.empty()) {
        return;
    }
    try {
        static_cast<void>(save_particle_effect(
            asset_, context.assets.root() / relative_,
            project_state_directory(context.project_root)));
        context.assets.forget(relative_);
        context.assets.rescan();
        context.project_tree.rescan();
        dirty_ = false;
        context.console.success("Saved " + relative_);
        publish(context);
    } catch (const std::exception& problem) {
        error_ = problem.what();
        context.console.error(problem.what());
    }
}

void ParticleEffectPanel::draw(EditorContext& context) {
    if (!requested().empty()) {
        load(context, requested());
        requested().clear();
        visible_ = true;
    }
    if (relative_.empty()) {
        ImGui::TextUnformatted(
            error_.empty()
                ? "Double-click a .particles effect in the Project panel."
                : error_.c_str());
        return;
    }

    ImGui::TextUnformatted(relative_.c_str());
    if (dirty_) {
        ImGui::SameLine();
        ImGui::TextColored(to_vec4(palette().warning), "*");
    }
    if (ImGui::Button("Save")) {
        save(context);
    }
    ImGui::SameLine();
    if (ImGui::Button("Revert")) {
        context.assets.forget(relative_);
        load(context, relative_);
        publish(context);
    }
    ImGui::SameLine();
    if (ImGui::Button("Restart")) {
        restart_particle_previews(context, asset_.id);
    }
    ImGui::SameLine();
    if (asset_.field.enabled) {
        ImGui::TextDisabled("%u field particles at full amount",
                            particle_field_count(asset_.field, 1.0F));
    } else {
        ImGui::TextDisabled("%u alive in the viewport",
                            preview_alive(context, asset_.id));
    }

    for (const std::string& problem : validate_particle_effect(asset_)) {
        ImGui::TextColored(to_vec4(palette().error), "%s", problem.c_str());
    }

    const ParticleEffectAsset before = asset_;
    draw_sections(context);
    if (!(asset_ == before)) {
        dirty_ = true;
        publish(context);
    }
    if (ImGui::IsWindowFocused(ImGuiFocusedFlags_RootAndChildWindows) &&
        ImGui::IsKeyDown(ImGuiMod_Ctrl) && ImGui::IsKeyPressed(ImGuiKey_S)) {
        save(context);
    }
}

void ParticleEffectPanel::draw_sections(EditorContext& context) {
    ParticleEffectAsset& fx = asset_;
    const auto parameter = [&fx](const char* label, ParticleParameterId id,
                                 float speed, CurveRange range) {
        return parameter_row(label, fx.parameter(id), speed, range);
    };

    if (ImGui::CollapsingHeader("Field", ImGuiTreeNodeFlags_DefaultOpen) &&
        begin_property_table("field")) {
        ParticleField& field = fx.field;
        property_checkbox("Enabled", field.enabled);
        if (field.enabled) {
            property_vector("Extents", field.extents, 0.1F);
            property_float("Density", field.density, 0.01F, 0.0F,
                           particle_field_max_density, "%.3f per m3");
            property_vector("Velocity", field.velocity, 0.05F);
            property_float("Speed random", field.speed_random, 0.01F, 0.0F,
                           1.0F);
            property_float("Size random", field.size_random, 0.01F, 0.0F, 1.0F);
            property_float("Wind influence", fx.wind_influence, 0.01F, 0.0F,
                           1.0F);
            property_vector("Sway", field.sway, 0.01F);
            property_float("Sway frequency", field.sway_frequency, 0.01F, 0.0F,
                           20.0F, "%.2f Hz");
            property_float("Twinkle", field.twinkle, 0.01F, 0.0F, 1.0F);
            property_float("Twinkle rate", field.twinkle_rate, 0.01F, 0.0F,
                           20.0F, "%.2f Hz");
            property_float("Alpha", field.alpha, 0.01F, 0.0F, 1.0F);
            property_float("Edge fade", field.edge_fade, 0.01F, 0.0F, 1.0F);
            property_float("Near fade start", field.near_fade_start, 0.01F,
                           0.0F, 100.0F, "%.2f m");
            property_float("Near fade end", field.near_fade_end, 0.01F, 0.0F,
                           100.0F, "%.2f m");
            property_float("Minimum width", field.minimum_pixels, 0.05F, 0.0F,
                           16.0F, "%.2f px");
            enum_combo("Cover", field.cover, cover_labels);
            property_float("Impact ratio", field.impact_ratio, 0.005F, 0.0F,
                           1.0F);
        }
        end_property_table();
    }
    const bool simulated = !fx.field.enabled;

    if (simulated &&
        ImGui::CollapsingHeader("Time", ImGuiTreeNodeFlags_DefaultOpen) &&
        begin_property_table("time")) {
        amount_row("Amount", fx.amount, 1,
                   static_cast<int>(particle_effect_max_amount));
        property_float("Lifetime", fx.lifetime, 0.01F, 0.01F, 600.0F);
        property_checkbox("One shot", fx.one_shot);
        property_float("Preprocess", fx.preprocess, 0.05F, 0.0F, 600.0F);
        property_float("Explosiveness", fx.explosiveness, 0.01F, 0.0F, 1.0F);
        property_float("Randomness", fx.randomness, 0.01F, 0.0F, 1.0F);
        property_float("Lifetime randomness", fx.lifetime_randomness, 0.01F,
                       0.0F, 1.0F);
        property_checkbox("Local coordinates", fx.local_coords);
        end_property_table();
    }

    if (simulated &&
        ImGui::CollapsingHeader("Emission shape",
                                ImGuiTreeNodeFlags_DefaultOpen) &&
        begin_property_table("emission")) {
        ParticleEmission& emission = fx.emission;
        enum_combo("Shape", emission.shape, shape_labels);
        property_vector("Offset", emission.offset, 0.01F);
        switch (emission.shape) {
        case ParticleEmissionShape::Sphere:
        case ParticleEmissionShape::SphereSurface:
            property_float("Radius", emission.sphere_radius, 0.01F, 0.0F,
                           1000.0F);
            break;
        case ParticleEmissionShape::Box:
            property_vector("Extents", emission.box_extents, 0.01F);
            break;
        case ParticleEmissionShape::Ring:
            property_vector("Axis", emission.ring_axis, 0.01F);
            property_float("Radius", emission.ring_radius, 0.01F, 0.0F,
                           1000.0F);
            property_float("Inner radius", emission.ring_inner_radius, 0.01F,
                           0.0F, 1000.0F);
            property_float("Height", emission.ring_height, 0.01F, 0.0F,
                           1000.0F);
            break;
        case ParticleEmissionShape::Point:
            break;
        }
        end_property_table();
    }

    if (simulated &&
        ImGui::CollapsingHeader("Direction and velocity",
                                ImGuiTreeNodeFlags_DefaultOpen) &&
        begin_property_table("direction")) {
        property_vector("Direction", fx.direction, 0.01F);
        property_float("Spread", fx.spread_degrees, 0.25F, 0.0F, 180.0F,
                       "%.1f deg");
        property_float("Flatness", fx.flatness, 0.01F, 0.0F, 1.0F);
        parameter("Initial velocity", ParticleParameterId::InitialVelocity,
                  0.01F, CurveRange{0.0F, 2.0F});
        property_float("Inherit velocity", fx.inherit_velocity, 0.01F, 0.0F,
                       1.0F);
        end_property_table();
    }

    if (simulated && ImGui::CollapsingHeader("Animated velocity") &&
        begin_property_table("animated")) {
        parameter("Angular velocity", ParticleParameterId::AngularVelocity,
                  1.0F, CurveRange{-1.0F, 1.0F});
        parameter("Orbit velocity", ParticleParameterId::OrbitVelocity, 0.01F,
                  CurveRange{-1.0F, 1.0F});
        parameter("Radial velocity", ParticleParameterId::RadialVelocity, 0.01F,
                  CurveRange{-1.0F, 1.0F});
        end_property_table();
    }

    if (simulated && ImGui::CollapsingHeader("Accelerations") &&
        begin_property_table("accelerations")) {
        property_vector("Gravity", fx.gravity, 0.05F);
        property_float("Wind influence", fx.wind_influence, 0.01F, 0.0F, 1.0F);
        parameter("Linear", ParticleParameterId::LinearAcceleration, 0.05F,
                  CurveRange{-1.0F, 1.0F});
        parameter("Radial", ParticleParameterId::RadialAcceleration, 0.05F,
                  CurveRange{-1.0F, 1.0F});
        parameter("Tangential", ParticleParameterId::TangentialAcceleration,
                  0.05F, CurveRange{-1.0F, 1.0F});
        parameter("Damping", ParticleParameterId::Damping, 0.05F,
                  CurveRange{0.0F, 2.0F});
        end_property_table();
    }

    if (ImGui::CollapsingHeader("Display", ImGuiTreeNodeFlags_DefaultOpen) &&
        begin_property_table("display")) {
        parameter("Angle", ParticleParameterId::Angle, 1.0F,
                  CurveRange{-1.0F, 1.0F});
        parameter("Scale", ParticleParameterId::Scale, 0.01F,
                  CurveRange{0.0F, 3.0F});
        property_color("Colour", fx.color);
        gradient_row("Colour over life", fx.color_ramp);
        gradient_row("Initial colour", fx.color_initial_ramp);
        curve_row("Alpha over life", fx.alpha_curve, CurveRange{0.0F, 1.0F});
        parameter("Hue variation", ParticleParameterId::HueVariation, 0.01F,
                  CurveRange{-1.0F, 1.0F});
        end_property_table();
    }

    if (simulated && ImGui::CollapsingHeader("Turbulence") &&
        begin_property_table("turbulence")) {
        ParticleTurbulence& turbulence = fx.turbulence;
        property_checkbox("Enabled", turbulence.enabled);
        property_float("Strength", turbulence.strength, 0.01F, 0.0F, 100.0F);
        property_float("Scale", turbulence.scale, 0.01F, 0.01F, 100.0F);
        property_vector("Speed", turbulence.speed, 0.01F);
        property_float("Speed random", turbulence.speed_random, 0.01F, 0.0F,
                       1.0F);
        parameter("Influence", ParticleParameterId::TurbulenceInfluence, 0.01F,
                  CurveRange{0.0F, 1.0F});
        end_property_table();
    }

    if (simulated && ImGui::CollapsingHeader("Collision") &&
        begin_property_table("collision")) {
        ParticleCollision& collision = fx.collision;
        enum_combo("Mode", collision.mode, collision_labels);
        property_float("Friction", collision.friction, 0.01F, 0.0F, 1.0F);
        property_float("Bounce", collision.bounce, 0.01F, 0.0F, 1.0F);
        property_checkbox("Use scale", collision.use_scale);
        end_property_table();
    }

    if (simulated && ImGui::CollapsingHeader("Gas") &&
        begin_property_table("gas")) {
        ParticleGas& gas = fx.gas;
        property_checkbox("Enabled", gas.enabled);
        property_float("Spacing", gas.spacing, 0.01F, 0.05F, 4.0F);
        property_float("Pressure", gas.pressure, 0.05F, 0.0F, 100.0F);
        property_float("Viscosity", gas.viscosity, 0.01F, 0.0F, 1.0F);
        property_float("Stir", gas.stir, 0.01F, 0.0F, 1.0F);
        end_property_table();
    }

    if (ImGui::CollapsingHeader("Sub emitter") &&
        begin_property_table("sub_emitter")) {
        ParticleSubEmitter& sub = fx.sub_emitter;
        enum_combo("Mode", sub.mode, sub_emitter_labels);
        effect_reference_row(context, "Effect", sub.effect);
        property_float("Frequency", sub.frequency, 0.05F, 0.01F, 1000.0F);
        amount_row("Amount", sub.amount, 1,
                   static_cast<int>(sub_emitter_max_amount));
        property_checkbox("Keep velocity", sub.keep_velocity);
        end_property_table();
    }

    if (ImGui::CollapsingHeader("Draw", ImGuiTreeNodeFlags_DefaultOpen) &&
        begin_property_table("draw")) {
        ParticleDraw& draw = fx.draw;
        enum_combo("Sprite", draw.sprite, sprite_labels);
        enum_combo("Billboard", draw.billboard, billboard_labels);
        enum_combo("Shading", draw.shading, shading_labels);
        enum_combo("Blend", draw.blend, blend_labels);
        enum_combo("Layer", draw.layer, layer_labels);
        property_float("Size", draw.size, 0.005F, 0.001F, 100.0F, "%.3f m");
        property_float("Energy", draw.energy, 0.05F, 0.0F, 1000.0F);
        property_float("Emission", draw.emission, 0.05F, 0.0F, 1000.0F);
        property_float("Velocity stretch", draw.velocity_stretch, 0.001F, 0.0F,
                       10.0F);
        property_float("Soft distance", draw.soft_distance, 0.01F, 0.0F, 10.0F,
                       "%.2f m");
        if (draw.shading == ParticleShading::Volumetric) {
            property_float("Density", draw.density, 0.05F, 0.0F, 100.0F);
            property_checkbox("Self shadow", draw.self_shadow);
            property_checkbox("Cast shadows", draw.cast_shadows);
        }
        if (draw.shading == ParticleShading::Analytic) {
            property_float("Ambient share", draw.ambient_share, 0.01F, 0.0F,
                           10.0F);
            property_float("Scatter anisotropy", draw.scatter_anisotropy, 0.01F,
                           0.0F, 0.99F);
            property_float("Scatter floor", draw.scatter_floor, 0.01F, 0.0F,
                           10.0F);
        } else if (draw.shading != ParticleShading::Unlit) {
            property_checkbox("Receive shadows", draw.receive_shadows);
        }
        end_property_table();
    }

    if (simulated && ImGui::CollapsingHeader("Light") &&
        begin_property_table("light")) {
        ParticleLight& light = fx.light;
        property_checkbox("Enabled", light.enabled);
        property_color("Colour", light.color);
        property_float("Energy", light.energy, 0.05F, 0.0F, 1000.0F);
        property_float("Range", light.range, 0.05F, 0.01F, 500.0F, "%.2f m");
        property_float("Size", light.size, 0.01F, 0.0F, 10.0F, "%.2f m");
        property_float("Flicker", light.flicker, 0.01F, 0.0F, 1.0F);
        property_checkbox("Shadow", light.shadow);
        end_property_table();
    }
}

} // namespace voxel::editor
