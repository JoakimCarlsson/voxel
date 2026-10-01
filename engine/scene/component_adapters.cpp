#include "scene/ui_component_adapters.hpp"

#include <memory>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>
#include <voxel/asset_library.hpp>
#include <voxel/component_adapter.hpp>
#include <voxel/scene.hpp>
#include <voxel/scene_animation.hpp>
#include <voxel/scene_audio.hpp>
#include <voxel/scene_particles.hpp>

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
struct Range {
    float minimum{};
    float maximum{};
    float step{0.01F};
};

/**
 * @brief Builds a float property descriptor with a range.
 * @param key Property key.
 * @param label Display label.
 * @param value Default value.
 * @param range Minimum, maximum and step.
 */
[[nodiscard]] PropertyDescriptor number(std::string key, std::string label,
                                        float value, Range range) {
    PropertyDescriptor descriptor =
        scalar(std::move(key), std::move(label), make_float(value));
    descriptor.minimum = range.minimum;
    descriptor.maximum = range.maximum;
    descriptor.step = range.step;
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

/**
 * @brief Finds the object of a voxel model that a component record selects, or
 * the first object if none is named.
 * @param assets Library the model is loaded from.
 * @param record Record with the asset and object properties.
 * @return The selected object.
 * @throws std::runtime_error If the named object is missing or the model has no
 * objects.
 */
[[nodiscard]] const VoxObject& resolve_object(AssetLibrary& assets,
                                              const ComponentRecord& record) {
    const AssetReference reference = property_asset(record, "asset");
    const VoxModel& model = assets.vox_model(reference);
    const std::string object = property_string(record, "object");
    if (!object.empty()) {
        const VoxObject* named = model.find_object(object);
        if (named == nullptr) {
            throw std::runtime_error{"voxel model " +
                                     assets.resolve(reference) +
                                     " has no object named " + object};
        }
        return *named;
    }
    if (model.objects().empty()) {
        throw std::runtime_error{"voxel model " + assets.resolve(reference) +
                                 " has no objects"};
    }
    return model.objects().front();
}

/**
 * @brief Copies a model's palette and an object's cells into a grid.
 * @param grid Grid to fill.
 * @param model Model that owns the palette.
 * @param object Object that owns the cells.
 */
void paint(VoxelGrid& grid, const VoxModel& model, const VoxObject& object) {
    grid.set_palette(model.palette());
    grid.set_cells(object.cells);
}

/**
 * @brief Fills a grid from the object a voxel model record selects.
 * @param context Component context with the scene and assets.
 * @param model_record Voxel model record that names the asset and object.
 * @param grid Grid to fill.
 */
void fill_from_asset(const ComponentContext& context,
                     const ComponentRecord& model_record,
                     VoxelGridHandle grid) {
    const VoxModel& model =
        context.assets.vox_model(property_asset(model_record, "asset"));
    const VoxObject& object = resolve_object(context.assets, model_record);
    paint(context.scene.voxel_grid(grid), model, object);
}

/** Adapter that realizes a voxel model as a voxel grid, unless a voxel body
 * supplies it. */
class VoxelModelAdapter final : public ComponentAdapter {
  public:
    void create(const ComponentContext& context) const override {
        if (context.owner.find_component(component_keys::voxel_body) !=
            nullptr) {
            return;
        }
        const VoxObject& object =
            resolve_object(context.assets, context.record);
        const VoxelGridHandle grid =
            context.scene.create_voxel_grid(context.entity, object.dims);
        fill_from_asset(context, context.record, grid);
    }

    void apply(const ComponentContext&) const override {}

    void remove(Scene& scene, EntityHandle entity) const override {
        const VoxelGridHandle grid = scene.find_voxel_grid(entity);
        if (grid.valid() && !scene.find_voxel_body(entity).valid()) {
            scene.destroy_voxel_grid(grid);
        }
    }

    [[nodiscard]] std::optional<Aabb>
    local_bounds(AssetLibrary& assets,
                 const ComponentRecord& record) const override {
        const VoxObject& object = resolve_object(assets, record);
        const float size = VoxelGrid::voxel_size_meters;
        return Aabb{Vec3{}, Vec3{static_cast<float>(object.dims.x) * size,
                                 static_cast<float>(object.dims.y) * size,
                                 static_cast<float>(object.dims.z) * size}};
    }
};

/** Adapter that realizes a voxel body from the voxel model on the same entity.
 */
class VoxelBodyAdapter final : public ComponentAdapter {
  public:
    void create(const ComponentContext& context) const override {
        const ComponentRecord* model =
            context.owner.find_component(component_keys::voxel_model);
        if (model == nullptr) {
            throw std::runtime_error{"voxel body requires a voxel model on " +
                                     context.owner.name};
        }
        const VoxObject& object = resolve_object(context.assets, *model);
        const VoxelGridHandle existing =
            context.scene.find_voxel_grid(context.entity);
        if (existing.valid()) {
            context.scene.destroy_voxel_grid(existing);
        }
        VoxelBodyConfig config{};
        config.dims = object.dims;
        const std::string mode =
            property_string(context.record, "mode", "static");
        config.kind = mode == "dynamic"     ? VoxelBodyKind::Dynamic
                      : mode == "kinematic" ? VoxelBodyKind::Kinematic
                                            : VoxelBodyKind::Static;
        config.anchor_below = static_cast<std::int32_t>(
            property_int(context.record, "anchor_below", -1));
        const VoxelBodyHandle body =
            context.scene.create_voxel_body(context.entity, config);
        fill_from_asset(context, *model, context.scene.voxel_body_grid(body));
    }

    void apply(const ComponentContext&) const override {}

    void remove(Scene& scene, EntityHandle entity) const override {
        const VoxelBodyHandle body = scene.find_voxel_body(entity);
        if (body.valid()) {
            scene.destroy_voxel_body(body);
        }
    }
};

/** Adapter that realizes and updates a camera. */
class CameraAdapter final : public ComponentAdapter {
  public:
    void create(const ComponentContext& context) const override {
        static_cast<void>(context.scene.create_camera(context.entity));
        apply(context);
    }

    void apply(const ComponentContext& context) const override {
        const CameraHandle handle = context.scene.find_camera(context.entity);
        if (!handle.valid()) {
            return;
        }
        Camera& camera = context.scene.camera(handle);
        camera.set_projection_mode(
            property_string(context.record, "projection", "perspective") ==
                    "orthographic"
                ? ProjectionMode::Orthographic
                : ProjectionMode::Perspective);
        camera.set_keep_aspect(
            property_string(context.record, "keep_aspect", "height") == "width"
                ? KeepAspect::Width
                : KeepAspect::Height);
        camera.set_fov_degrees(
            property_float(context.record, "fov_degrees", 75.0F));
        camera.set_size(property_float(context.record, "size", 1.0F));
        camera.set_clip_range(
            ClipRange{property_float(context.record, "z_near", 0.05F),
                      property_float(context.record, "z_far", 4000.0F)});
        camera.set_h_offset(property_float(context.record, "h_offset"));
        camera.set_v_offset(property_float(context.record, "v_offset"));
    }

    void remove(Scene& scene, EntityHandle entity) const override {
        const CameraHandle handle = scene.find_camera(entity);
        if (handle.valid()) {
            scene.destroy_camera(handle);
        }
    }
};

/** Adapter that realizes and updates a directional light. */
class DirectionalLightAdapter final : public ComponentAdapter {
  public:
    void create(const ComponentContext& context) const override {
        static_cast<void>(
            context.scene.create_directional_light(context.entity));
        apply(context);
    }

    void apply(const ComponentContext& context) const override {
        const DirectionalLightHandle handle =
            context.scene.find_directional_light(context.entity);
        if (!handle.valid()) {
            return;
        }
        DirectionalLight& light = context.scene.directional_light(handle);
        light.set_color(property_color(context.record, "color", Color{}));
        light.set_energy(property_float(context.record, "energy", 1.0F));
        light.set_angular_size(
            property_float(context.record, "angular_size", 1.0F));
        light.set_shadow_enabled(property_bool(context.record, "shadow", true));
        light.set_cloud_shadow_enabled(
            property_bool(context.record, "cloud_shadow", true));
    }

    void remove(Scene& scene, EntityHandle entity) const override {
        const DirectionalLightHandle handle =
            scene.find_directional_light(entity);
        if (handle.valid()) {
            scene.destroy_directional_light(handle);
        }
    }
};

/** Adapter that realizes and updates a point light. */
class PointLightAdapter final : public ComponentAdapter {
  public:
    void create(const ComponentContext& context) const override {
        static_cast<void>(context.scene.create_point_light(context.entity));
        apply(context);
    }

    void apply(const ComponentContext& context) const override {
        const PointLightHandle handle =
            context.scene.find_point_light(context.entity);
        if (!handle.valid()) {
            return;
        }
        PointLight& light = context.scene.point_light(handle);
        light.set_color(property_color(context.record, "color", Color{}));
        light.set_energy(property_float(context.record, "energy", 1.0F));
        light.set_range(property_float(context.record, "range", 5.0F));
        light.set_size(property_float(context.record, "size"));
        light.set_shadow_enabled(property_bool(context.record, "shadow", true));
    }

    void remove(Scene& scene, EntityHandle entity) const override {
        const PointLightHandle handle = scene.find_point_light(entity);
        if (handle.valid()) {
            scene.destroy_point_light(handle);
        }
    }
};

/** Adapter that realizes and updates a spot light. */
class SpotLightAdapter final : public ComponentAdapter {
  public:
    void create(const ComponentContext& context) const override {
        static_cast<void>(context.scene.create_spot_light(context.entity));
        apply(context);
    }

    void apply(const ComponentContext& context) const override {
        const SpotLightHandle handle =
            context.scene.find_spot_light(context.entity);
        if (!handle.valid()) {
            return;
        }
        SpotLight& light = context.scene.spot_light(handle);
        light.set_color(property_color(context.record, "color", Color{}));
        light.set_energy(property_float(context.record, "energy", 1.0F));
        light.set_range(property_float(context.record, "range", 5.0F));
        light.set_size(property_float(context.record, "size"));
        light.set_angle(property_float(context.record, "angle_degrees", 45.0F));
        light.set_angle_blend(
            property_float(context.record, "angle_blend", 0.15F));
        light.set_shadow_enabled(property_bool(context.record, "shadow", true));
    }

    void remove(Scene& scene, EntityHandle entity) const override {
        const SpotLightHandle handle = scene.find_spot_light(entity);
        if (handle.valid()) {
            scene.destroy_spot_light(handle);
        }
    }
};

/** Describes the voxel model component type: its key, label, properties and
 * dependency rules. */
[[nodiscard]] ComponentTypeDescriptor voxel_model_type() {
    ComponentTypeDescriptor type;
    type.key = std::string{component_keys::voxel_model};
    type.label = "Voxel Model";
    type.category = "Voxel";
    type.properties.push_back(
        scalar("asset", "Model", make_asset_ref(AssetReference{})));
    type.properties.push_back(scalar("object", "Object", make_string({})));
    return type;
}

/** Describes the voxel body component type: its key, label, properties and
 * dependency rules. */
[[nodiscard]] ComponentTypeDescriptor voxel_body_type() {
    ComponentTypeDescriptor type;
    type.key = std::string{component_keys::voxel_body};
    type.label = "Voxel Body";
    type.category = "Voxel";
    type.required_types.emplace_back(component_keys::voxel_model);
    type.properties.push_back(
        choice("mode", "Mode",
               {PropertyEnumOption{"static", "Static"},
                PropertyEnumOption{"dynamic", "Dynamic"},
                PropertyEnumOption{"kinematic", "Kinematic"}},
               "static"));
    PropertyDescriptor anchor =
        scalar("anchor_below", "Anchor below", make_int(-1));
    anchor.minimum = -1.0F;
    anchor.maximum = 255.0F;
    anchor.step = 1.0F;
    type.properties.push_back(std::move(anchor));
    return type;
}

/** Describes the camera component type: its key, label, properties and
 * dependency rules. */
[[nodiscard]] ComponentTypeDescriptor camera_type() {
    ComponentTypeDescriptor type;
    type.key = std::string{component_keys::camera};
    type.label = "Camera";
    type.properties.push_back(
        choice("projection", "Projection",
               {PropertyEnumOption{"perspective", "Perspective"},
                PropertyEnumOption{"orthographic", "Orthographic"}},
               "perspective"));
    type.properties.push_back(number("fov_degrees", "Field of view", 75.0F,
                                     Range{1.0F, 179.0F, 0.25F}));
    type.properties.push_back(
        number("size", "Size", 1.0F, Range{0.01F, 1000.0F, 0.05F}));
    type.properties.push_back(
        number("z_near", "Near", 0.05F, Range{0.001F, 100.0F, 0.01F}));
    type.properties.push_back(
        number("z_far", "Far", 4000.0F, Range{0.01F, 100000.0F, 1.0F}));
    type.properties.push_back(choice("keep_aspect", "Keep aspect",
                                     {PropertyEnumOption{"width", "Width"},
                                      PropertyEnumOption{"height", "Height"}},
                                     "height"));
    type.properties.push_back(
        number("h_offset", "H offset", 0.0F, Range{-100.0F, 100.0F, 0.01F}));
    type.properties.push_back(
        number("v_offset", "V offset", 0.0F, Range{-100.0F, 100.0F, 0.01F}));
    type.properties.push_back(scalar("current", "Current", make_bool(false)));
    return type;
}

/**
 * @brief Marks the other light component types as conflicting with a light
 * type.
 * @param type Light type to update.
 */
void add_light_exclusions(ComponentTypeDescriptor& type) {
    for (const std::string_view other :
         {component_keys::directional_light, component_keys::point_light,
          component_keys::spot_light}) {
        if (type.key != other) {
            type.conflicting_types.emplace_back(other);
        }
    }
}

/** Describes the directional light component type: its key, label, properties
 * and dependency rules. */
[[nodiscard]] ComponentTypeDescriptor directional_light_type() {
    ComponentTypeDescriptor type;
    type.key = std::string{component_keys::directional_light};
    type.label = "Directional Light";
    type.category = "Light";
    add_light_exclusions(type);
    type.properties.push_back(scalar("color", "Colour", make_color(Color{})));
    type.properties.push_back(
        number("energy", "Energy", 1.0F, Range{0.0F, 1000.0F, 0.05F}));
    type.properties.push_back(number("angular_size", "Angular size", 1.0F,
                                     Range{0.0F, 30.0F, 0.01F}));
    type.properties.push_back(scalar("shadow", "Shadow", make_bool(true)));
    type.properties.push_back(
        scalar("cloud_shadow", "Cloud shadow", make_bool(true)));
    return type;
}

/** Describes the point light component type: its key, label, properties and
 * dependency rules. */
[[nodiscard]] ComponentTypeDescriptor point_light_type() {
    ComponentTypeDescriptor type;
    type.key = std::string{component_keys::point_light};
    type.label = "Point Light";
    type.category = "Light";
    add_light_exclusions(type);
    type.properties.push_back(scalar("color", "Colour", make_color(Color{})));
    type.properties.push_back(
        number("energy", "Energy", 1.0F, Range{0.0F, 1000.0F, 0.05F}));
    type.properties.push_back(
        number("range", "Range", 5.0F, Range{0.01F, 500.0F, 0.05F}));
    type.properties.push_back(
        number("size", "Size", 0.0F, Range{0.0F, 10.0F, 0.01F}));
    type.properties.push_back(scalar("shadow", "Shadow", make_bool(true)));
    return type;
}

/** Describes the spot light component type: its key, label, properties and
 * dependency rules. */
[[nodiscard]] ComponentTypeDescriptor spot_light_type() {
    ComponentTypeDescriptor type;
    type.key = std::string{component_keys::spot_light};
    type.label = "Spot Light";
    type.category = "Light";
    add_light_exclusions(type);
    type.properties.push_back(scalar("color", "Colour", make_color(Color{})));
    type.properties.push_back(
        number("energy", "Energy", 1.0F, Range{0.0F, 1000.0F, 0.05F}));
    type.properties.push_back(
        number("range", "Range", 5.0F, Range{0.01F, 500.0F, 0.05F}));
    type.properties.push_back(
        number("size", "Size", 0.0F, Range{0.0F, 10.0F, 0.01F}));
    type.properties.push_back(
        number("angle_degrees", "Angle", 45.0F, Range{1.0F, 89.0F, 0.25F}));
    type.properties.push_back(
        number("angle_blend", "Blend", 0.15F, Range{0.0F, 1.0F, 0.005F}));
    type.properties.push_back(scalar("shadow", "Shadow", make_bool(true)));
    return type;
}

/**
 * @brief Reads the audio bus a record names.
 * @param record Record with a bus property.
 * @param fallback Bus name used when the property is empty.
 * @return Id of the bus.
 */
[[nodiscard]] AudioBusId bus_of(const ComponentRecord& record,
                                std::string_view fallback) {
    const std::string name = property_string(record, "bus", std::string{});
    return audio_bus_id(name.empty() ? std::string{fallback} : name);
}

/** Adapter that realizes and updates an audio source. */
class AudioSourceAdapter final : public ComponentAdapter {
  public:
    void create(const ComponentContext& context) const override {
        static_cast<void>(context.scene.create_audio_source(context.entity));
        apply(context);
    }

    void apply(const ComponentContext& context) const override {
        const AudioSourceHandle handle =
            context.scene.find_audio_source(context.entity);
        if (!handle.valid()) {
            return;
        }
        AudioWorld& audio = context.scene.audio();
        AudioSource& source = audio.source(handle);
        const AssetReference reference =
            property_asset(context.record, "resource");
        AudioResourceHandle resource{};
        if (reference.asset.valid()) {
            resource = audio_resource_handle(audio, context.assets, reference);
        }
        source.set_resource(resource);
        source.set_enabled(context.record.enabled);
        source.set_bus(bus_of(context.record, audio_buses::effects));
        source.set_gain(property_float(context.record, "gain", 1.0F));
        source.set_pitch(property_float(context.record, "pitch", 1.0F));
        source.set_looping(property_bool(context.record, "loop", false));
        source.set_spatial(property_bool(context.record, "spatial", true));
        source.set_attenuation(AudioAttenuation{
            audio_rolloff_from_key(
                property_string(context.record, "attenuation", "inverse")),
            property_float(context.record, "minimum_distance", 1.0F),
            property_float(context.record, "maximum_distance", 100.0F)});
        source.set_cone(AudioCone{
            property_float(context.record, "cone_inner_degrees", 360.0F),
            property_float(context.record, "cone_outer_degrees", 360.0F),
            property_float(context.record, "cone_outer_gain", 0.0F)});
        source.set_doppler(property_bool(context.record, "doppler", false));
        source.set_doppler_scale(
            property_float(context.record, "doppler_scale", 1.0F));
        source.set_reverb_send(
            property_float(context.record, "reverb_send", 0.0F));
        source.set_priority(static_cast<std::int32_t>(
            property_int(context.record, "priority", 0)));
        source.set_occlusion_enabled(
            property_bool(context.record, "occlusion", true));

        const bool wanted = property_bool(context.record, "autoplay", false) &&
                            context.record.enabled && resource.valid();
        audio.stop_source(handle);
        if (wanted) {
            static_cast<void>(audio.play(handle));
        }
    }

    void remove(Scene& scene, EntityHandle entity) const override {
        const AudioSourceHandle handle = scene.find_audio_source(entity);
        if (handle.valid()) {
            scene.destroy_audio_source(handle);
        }
    }
};

/** Adapter that realizes and updates an audio listener. */
class AudioListenerAdapter final : public ComponentAdapter {
  public:
    void create(const ComponentContext& context) const override {
        static_cast<void>(context.scene.create_audio_listener(context.entity));
        apply(context);
    }

    void apply(const ComponentContext& context) const override {
        const AudioListenerHandle handle =
            context.scene.find_audio_listener(context.entity);
        if (!handle.valid()) {
            return;
        }
        AudioWorld& audio = context.scene.audio();
        AudioListener& listener = audio.listener(handle);
        listener.set_enabled(context.record.enabled);
        listener.set_gain(property_float(context.record, "gain", 1.0F));
        if (property_bool(context.record, "active", true)) {
            audio.set_active_listener(handle);
        }
    }

    void remove(Scene& scene, EntityHandle entity) const override {
        const AudioListenerHandle handle = scene.find_audio_listener(entity);
        if (handle.valid()) {
            scene.destroy_audio_listener(handle);
        }
    }
};

/** Adapter that realizes and updates an audio zone. */
class AudioZoneAdapter final : public ComponentAdapter {
  public:
    void create(const ComponentContext& context) const override {
        static_cast<void>(context.scene.create_audio_zone(context.entity));
        apply(context);
    }

    void apply(const ComponentContext& context) const override {
        const AudioZoneHandle handle =
            context.scene.find_audio_zone(context.entity);
        if (!handle.valid()) {
            return;
        }
        AudioWorld& audio = context.scene.audio();
        AudioZone& zone = audio.zone(handle);
        zone.set_enabled(context.record.enabled);
        AudioZoneSettings settings;
        settings.half_extents = property_vec3(context.record, "half_extents",
                                              Vec3{2.0F, 2.0F, 2.0F});
        settings.priority = static_cast<std::int32_t>(
            property_int(context.record, "priority", 0));
        settings.exclusive = property_bool(context.record, "exclusive", false);
        settings.transition_distance =
            property_float(context.record, "transition_distance", 1.0F);
        settings.transition_seconds =
            property_float(context.record, "transition_seconds", 0.35F);
        settings.environment.reverb.send =
            property_float(context.record, "reverb_send", 0.0F);
        settings.environment.reverb.decay_seconds =
            property_float(context.record, "reverb_decay", 1.2F);
        settings.environment.reverb.damping =
            property_float(context.record, "reverb_damping", 0.5F);
        settings.environment.high_frequency_damping =
            property_float(context.record, "high_frequency_damping", 0.0F);
        settings.environment.ambient_gain =
            property_float(context.record, "ambient_gain", 1.0F);
        const AssetReference ambience =
            property_asset(context.record, "ambience");
        if (ambience.asset.valid()) {
            settings.ambience =
                audio_resource_handle(audio, context.assets, ambience);
        }
        zone.set_settings(settings);
    }

    void remove(Scene& scene, EntityHandle entity) const override {
        const AudioZoneHandle handle = scene.find_audio_zone(entity);
        if (handle.valid()) {
            scene.destroy_audio_zone(handle);
        }
    }
};

/** Adapter that realizes and updates an animation player and its clips. */
class AnimationPlayerAdapter final : public ComponentAdapter {
  public:
    void create(const ComponentContext& context) const override {
        static_cast<void>(
            context.scene.create_animation_player(context.entity));
        apply(context);
    }

    void apply(const ComponentContext& context) const override {
        const AnimationPlayerHandle handle =
            context.scene.find_animation_player(context.entity);
        if (!handle.valid()) {
            return;
        }
        AnimationWorld& animations = context.scene.animations();
        AnimationPlayer& player = animations.player(handle);
        player.stop();
        player.clear_clips();
        const PropertyValue* clips = context.record.find("clips");
        if (clips != nullptr) {
            for (const PropertyValue& item : clips->items) {
                if (!item.asset.asset.valid()) {
                    continue;
                }
                const AnimationClipHandle clip = animation_clip_handle(
                    animations, context.assets, item.asset);
                if (!clip.valid()) {
                    continue;
                }
                player.add_clip(animations.clip(clip).name, clip);
            }
        }
        player.set_enabled(context.record.enabled);
        player.set_speed_scale(property_float(context.record, "speed", 1.0F));
        player.set_default_blend_seconds(
            property_float(context.record, "blend", 0.0F));
        const float capture = property_float(context.record, "capture", 0.0F);
        player.set_auto_capture_duration(capture);
        player.set_auto_capture(capture > 0.0F);
        player.set_root_motion_target(
            property_string(context.record, "root_motion"));
        player.set_autoplay(property_string(context.record, "autoplay"));
        const std::string& autoplay = player.autoplay();
        if (!autoplay.empty() && context.record.enabled &&
            player.has_clip(autoplay)) {
            player.play(autoplay, AnimationPlay{0.0F});
        }
    }

    void remove(Scene& scene, EntityHandle entity) const override {
        const AnimationPlayerHandle handle =
            scene.find_animation_player(entity);
        if (handle.valid()) {
            scene.destroy_animation_player(handle);
        }
    }
};

/** Adapter that realizes and updates a particle emitter. */
class ParticleEmitterAdapter final : public ComponentAdapter {
  public:
    void create(const ComponentContext& context) const override {
        static_cast<void>(
            context.scene.create_particle_emitter(context.entity));
        apply(context);
    }

    void apply(const ComponentContext& context) const override {
        const ParticleEmitterHandle handle =
            context.scene.find_particle_emitter(context.entity);
        if (!handle.valid()) {
            return;
        }
        ParticleWorld& particles = context.scene.particles();
        ParticleEmitter& emitter = particles.emitter(handle);
        const AssetReference reference =
            property_asset(context.record, "effect");
        emitter.set_effect(
            reference.asset.valid()
                ? particle_effect_handle(particles, context.assets, reference)
                : ParticleEffectHandle{});
        emitter.set_enabled(context.record.enabled);
        emitter.set_speed_scale(
            property_float(context.record, "speed_scale", 1.0F));
        emitter.set_amount_ratio(
            property_float(context.record, "amount_ratio", 1.0F));
        emitter.set_tint(property_color(context.record, "tint", Color{}));
        const auto seed =
            static_cast<std::uint32_t>(property_int(context.record, "seed", 0));
        if (seed != emitter.seed()) {
            emitter.set_seed(seed);
            emitter.restart();
        }
        emitter.set_emitting(property_bool(context.record, "emitting", true));
    }

    void remove(Scene& scene, EntityHandle entity) const override {
        const ParticleEmitterHandle handle =
            scene.find_particle_emitter(entity);
        if (handle.valid()) {
            scene.destroy_particle_emitter(handle);
        }
    }
};

/** @brief Returns the built-in audio buses as enum options. */
[[nodiscard]] std::vector<PropertyEnumOption> bus_options() {
    return {PropertyEnumOption{std::string{audio_buses::master}, "Master"},
            PropertyEnumOption{std::string{audio_buses::music}, "Music"},
            PropertyEnumOption{std::string{audio_buses::effects}, "Effects"},
            PropertyEnumOption{std::string{audio_buses::ambient}, "Ambient"},
            PropertyEnumOption{std::string{audio_buses::ui}, "Interface"}};
}

/** Describes the audio source component type: its key, label, properties and
 * dependency rules. */
[[nodiscard]] ComponentTypeDescriptor audio_source_type() {
    ComponentTypeDescriptor type;
    type.key = std::string{component_keys::audio_source};
    type.label = "Audio Source";
    type.category = "Audio";
    type.properties.push_back(
        scalar("resource", "Resource", make_asset_ref(AssetReference{})));
    type.properties.push_back(scalar("autoplay", "Autoplay", make_bool(false)));
    type.properties.push_back(scalar("loop", "Loop", make_bool(false)));
    type.properties.push_back(scalar("spatial", "Spatial", make_bool(true)));
    type.properties.push_back(
        choice("bus", "Bus", bus_options(), std::string{audio_buses::effects}));
    type.properties.push_back(
        number("gain", "Gain", 1.0F, Range{0.0F, 4.0F, 0.01F}));
    type.properties.push_back(
        number("pitch", "Pitch", 1.0F, Range{0.01F, 8.0F, 0.01F}));
    type.properties.push_back(number("minimum_distance", "Minimum distance",
                                     1.0F, Range{0.01F, 1000.0F, 0.05F}));
    type.properties.push_back(number("maximum_distance", "Maximum distance",
                                     100.0F, Range{0.02F, 10000.0F, 0.5F}));
    type.properties.push_back(
        choice("attenuation", "Attenuation",
               {PropertyEnumOption{"inverse", "Inverse distance"},
                PropertyEnumOption{"linear", "Linear"},
                PropertyEnumOption{"none", "None"}},
               "inverse"));
    type.properties.push_back(number("cone_inner_degrees", "Cone inner", 360.0F,
                                     Range{0.0F, 360.0F, 1.0F}));
    type.properties.push_back(number("cone_outer_degrees", "Cone outer", 360.0F,
                                     Range{0.0F, 360.0F, 1.0F}));
    type.properties.push_back(number("cone_outer_gain", "Cone outer gain", 0.0F,
                                     Range{0.0F, 1.0F, 0.01F}));
    type.properties.push_back(scalar("doppler", "Doppler", make_bool(false)));
    type.properties.push_back(number("doppler_scale", "Doppler scale", 1.0F,
                                     Range{0.0F, 10.0F, 0.05F}));
    type.properties.push_back(
        number("reverb_send", "Reverb send", 0.0F, Range{0.0F, 1.0F, 0.01F}));
    PropertyDescriptor priority = scalar("priority", "Priority", make_int(0));
    priority.minimum = -128.0F;
    priority.maximum = 127.0F;
    priority.step = 1.0F;
    type.properties.push_back(std::move(priority));
    type.properties.push_back(
        scalar("occlusion", "Occlusion", make_bool(true)));
    return type;
}

/** Describes the audio listener component type: its key, label, properties and
 * dependency rules. */
[[nodiscard]] ComponentTypeDescriptor audio_listener_type() {
    ComponentTypeDescriptor type;
    type.key = std::string{component_keys::audio_listener};
    type.label = "Audio Listener";
    type.category = "Audio";
    type.properties.push_back(
        number("gain", "Gain", 1.0F, Range{0.0F, 4.0F, 0.01F}));
    type.properties.push_back(scalar("active", "Active", make_bool(true)));
    return type;
}

/** Describes the audio zone component type: its key, label, properties and
 * dependency rules. */
[[nodiscard]] ComponentTypeDescriptor audio_zone_type() {
    ComponentTypeDescriptor type;
    type.key = std::string{component_keys::audio_zone};
    type.label = "Audio Zone";
    type.category = "Audio";
    type.properties.push_back(scalar("half_extents", "Half extents",
                                     make_vec3(Vec3{2.0F, 2.0F, 2.0F})));
    PropertyDescriptor priority = scalar("priority", "Priority", make_int(0));
    priority.minimum = -128.0F;
    priority.maximum = 127.0F;
    priority.step = 1.0F;
    type.properties.push_back(std::move(priority));
    type.properties.push_back(
        scalar("exclusive", "Exclusive", make_bool(false)));
    type.properties.push_back(number("transition_distance",
                                     "Transition distance", 1.0F,
                                     Range{0.01F, 100.0F, 0.05F}));
    type.properties.push_back(number("transition_seconds", "Transition time",
                                     0.35F, Range{0.0F, 10.0F, 0.01F}));
    type.properties.push_back(
        number("reverb_send", "Reverb send", 0.0F, Range{0.0F, 1.0F, 0.01F}));
    type.properties.push_back(number("reverb_decay", "Reverb decay", 1.2F,
                                     Range{0.05F, 12.0F, 0.05F}));
    type.properties.push_back(number("reverb_damping", "Reverb damping", 0.5F,
                                     Range{0.0F, 1.0F, 0.01F}));
    type.properties.push_back(number("high_frequency_damping",
                                     "High frequency damping", 0.0F,
                                     Range{0.0F, 1.0F, 0.01F}));
    type.properties.push_back(
        number("ambient_gain", "Ambient gain", 1.0F, Range{0.0F, 4.0F, 0.01F}));
    type.properties.push_back(
        scalar("ambience", "Ambience", make_asset_ref(AssetReference{})));
    return type;
}

/** Describes the animation player component type: its key, label, properties
 * and dependency rules. */
[[nodiscard]] ComponentTypeDescriptor animation_player_type() {
    ComponentTypeDescriptor type;
    type.key = std::string{component_keys::animation_player};
    type.label = "Animation Player";
    type.category = "Animation";
    PropertyDescriptor clips =
        scalar("clips", "Clips", make_array(std::vector<PropertyValue>{}));
    clips.element_type = PropertyType::AssetRef;
    clips.max_items = 32;
    type.properties.push_back(std::move(clips));
    type.properties.push_back(
        scalar("autoplay", "Autoplay", make_string(std::string{})));
    type.properties.push_back(
        number("speed", "Speed", 1.0F, Range{-8.0F, 8.0F, 0.01F}));
    type.properties.push_back(
        number("blend", "Blend", 0.0F, Range{0.0F, 4.0F, 0.01F}));
    type.properties.push_back(
        number("capture", "Capture", 0.0F, Range{0.0F, 4.0F, 0.01F}));
    type.properties.push_back(
        scalar("root_motion", "Root motion", make_string(std::string{})));
    return type;
}

/** Describes the particle emitter component type: its key, label, properties
 * and dependency rules. */
[[nodiscard]] ComponentTypeDescriptor particle_emitter_type() {
    ComponentTypeDescriptor type;
    type.key = std::string{component_keys::particle_emitter};
    type.label = "Particle Emitter";
    type.category = "Effects";
    type.properties.push_back(
        scalar("effect", "Effect", make_asset_ref(AssetReference{})));
    type.properties.push_back(scalar("emitting", "Emitting", make_bool(true)));
    type.properties.push_back(
        number("speed_scale", "Speed scale", 1.0F, Range{0.0F, 64.0F, 0.01F}));
    type.properties.push_back(
        number("amount_ratio", "Amount ratio", 1.0F, Range{0.0F, 1.0F, 0.01F}));
    type.properties.push_back(scalar("tint", "Tint", make_color(Color{})));
    PropertyDescriptor seed = scalar("seed", "Seed", make_int(0));
    seed.minimum = 0.0F;
    seed.maximum = 2147483647.0F;
    seed.step = 1.0F;
    type.properties.push_back(std::move(seed));
    return type;
}

} // namespace

std::optional<Aabb>
ComponentAdapter::local_bounds(AssetLibrary&, const ComponentRecord&) const {
    return std::nullopt;
}

void register_builtin_component_types(ComponentRegistry& registry) {
    registry.add(voxel_model_type(), std::make_unique<VoxelModelAdapter>());
    registry.add(voxel_body_type(), std::make_unique<VoxelBodyAdapter>());
    registry.add(camera_type(), std::make_unique<CameraAdapter>());
    registry.add(directional_light_type(),
                 std::make_unique<DirectionalLightAdapter>());
    registry.add(point_light_type(), std::make_unique<PointLightAdapter>());
    registry.add(spot_light_type(), std::make_unique<SpotLightAdapter>());
    registry.add(audio_source_type(), std::make_unique<AudioSourceAdapter>());
    registry.add(audio_listener_type(),
                 std::make_unique<AudioListenerAdapter>());
    registry.add(audio_zone_type(), std::make_unique<AudioZoneAdapter>());
    registry.add(animation_player_type(),
                 std::make_unique<AnimationPlayerAdapter>());
    registry.add(particle_emitter_type(),
                 std::make_unique<ParticleEmitterAdapter>());
    register_ui_component_types(registry);
}

} // namespace voxel
