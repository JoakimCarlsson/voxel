#include <memory>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>
#include <voxel/asset_library.hpp>
#include <voxel/component_adapter.hpp>
#include <voxel/scene.hpp>

namespace voxel {
namespace {

[[nodiscard]] PropertyDescriptor scalar(std::string key, std::string label,
                                        PropertyValue value) {
    PropertyDescriptor descriptor;
    descriptor.key = std::move(key);
    descriptor.label = std::move(label);
    descriptor.type = value.type;
    descriptor.default_value = std::move(value);
    return descriptor;
}

struct Range {
    float minimum{};
    float maximum{};
    float step{0.01F};
};

[[nodiscard]] PropertyDescriptor number(std::string key, std::string label,
                                        float value, Range range) {
    PropertyDescriptor descriptor =
        scalar(std::move(key), std::move(label), make_float(value));
    descriptor.minimum = range.minimum;
    descriptor.maximum = range.maximum;
    descriptor.step = range.step;
    return descriptor;
}

[[nodiscard]] PropertyDescriptor choice(std::string key, std::string label,
                                        std::vector<PropertyEnumOption> options,
                                        std::string value) {
    PropertyDescriptor descriptor =
        scalar(std::move(key), std::move(label), make_enum(std::move(value)));
    descriptor.options = std::move(options);
    return descriptor;
}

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

void paint(VoxelGrid& grid, const VoxModel& model, const VoxObject& object) {
    grid.set_palette(model.palette());
    grid.set_cells(object.cells);
}

void fill_from_asset(const ComponentContext& context,
                     const ComponentRecord& model_record,
                     VoxelGridHandle grid) {
    const VoxModel& model =
        context.assets.vox_model(property_asset(model_record, "asset"));
    const VoxObject& object = resolve_object(context.assets, model_record);
    paint(context.scene.voxel_grid(grid), model, object);
}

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
        config.kind =
            property_string(context.record, "mode", "static") == "dynamic"
                ? VoxelBodyKind::Dynamic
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
    }

    void remove(Scene& scene, EntityHandle entity) const override {
        const DirectionalLightHandle handle =
            scene.find_directional_light(entity);
        if (handle.valid()) {
            scene.destroy_directional_light(handle);
        }
    }
};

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

[[nodiscard]] ComponentTypeDescriptor voxel_body_type() {
    ComponentTypeDescriptor type;
    type.key = std::string{component_keys::voxel_body};
    type.label = "Voxel Body";
    type.category = "Voxel";
    type.required_types.emplace_back(component_keys::voxel_model);
    type.properties.push_back(choice("mode", "Mode",
                                     {PropertyEnumOption{"static", "Static"},
                                      PropertyEnumOption{"dynamic", "Dynamic"}},
                                     "static"));
    PropertyDescriptor anchor =
        scalar("anchor_below", "Anchor below", make_int(-1));
    anchor.minimum = -1.0F;
    anchor.maximum = 255.0F;
    anchor.step = 1.0F;
    type.properties.push_back(std::move(anchor));
    return type;
}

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

void add_light_exclusions(ComponentTypeDescriptor& type) {
    for (const std::string_view other :
         {component_keys::directional_light, component_keys::point_light,
          component_keys::spot_light}) {
        if (type.key != other) {
            type.conflicting_types.emplace_back(other);
        }
    }
}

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
    return type;
}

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
}

} // namespace voxel
