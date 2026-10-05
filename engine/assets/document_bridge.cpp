#include "assets/document_bridge.hpp"

#include <algorithm>
#include <array>
#include <bit>
#include <limits>
#include <stdexcept>

namespace voxel {
namespace {

/** Bytes of the first answer buffer, grown when Rust asks for more. */
constexpr std::size_t initial_answer_capacity = 4096;
/** Bytes of the buffer that receives a failure message. */
constexpr std::size_t message_capacity = 1024;

/**
 * @brief Appends a value's bytes, least significant first.
 * @param bytes Destination.
 * @param value Integer to append.
 */
template <typename Integer>
void append_integer(std::vector<std::uint8_t>& bytes, Integer value) {
    for (std::size_t index = 0; index < sizeof(Integer); ++index) {
        bytes.push_back(static_cast<std::uint8_t>(
            (static_cast<std::uint64_t>(value) >> (index * 8U)) & 0xFFU));
    }
}

/**
 * @brief Appends an asset reference.
 * @param out Request being built.
 * @param value Reference to append.
 */
void put_asset(ByteWriter& out, const AssetReference& value) {
    out.guid(value.asset);
    out.string(value.last_known_path);
}

/**
 * @brief Reads an asset reference.
 * @param in Answer being read.
 * @return The reference.
 */
[[nodiscard]] AssetReference get_asset(ByteReader& in) {
    AssetReference value;
    value.asset = in.guid();
    value.last_known_path = in.string();
    return value;
}

/**
 * @brief Appends an entity reference.
 * @param out Request being built.
 * @param value Reference to append.
 */
void put_entity_reference(ByteWriter& out, const EntityReference& value) {
    out.count(value.instances.size());
    for (const Guid instance : value.instances) {
        out.guid(instance);
    }
    out.guid(value.entity);
}

/**
 * @brief Reads an entity reference.
 * @param in Answer being read.
 * @return The reference.
 */
[[nodiscard]] EntityReference get_entity_reference(ByteReader& in) {
    EntityReference value;
    const std::size_t count = in.count();
    for (std::size_t index = 0; index < count; ++index) {
        value.instances.push_back(in.guid());
    }
    value.entity = in.guid();
    return value;
}

/**
 * @brief Appends a component record.
 * @param out Request being built.
 * @param component Component to append.
 */
void put_component(ByteWriter& out, const ComponentRecord& component) {
    out.guid(component.id);
    out.string(component.type);
    out.u32(component.schema_version);
    out.boolean(component.enabled);
    out.count(component.properties.size());
    for (const PropertyEntry& entry : component.properties) {
        out.string(entry.key);
        put_property_value(out, entry.value);
    }
}

/**
 * @brief Reads a component record.
 * @param in Answer being read.
 * @return The component.
 */
[[nodiscard]] ComponentRecord get_component(ByteReader& in) {
    ComponentRecord component;
    component.id = in.guid();
    component.type = in.string();
    component.schema_version = in.u32();
    component.enabled = in.boolean();
    const std::size_t count = in.count();
    for (std::size_t index = 0; index < count; ++index) {
        PropertyEntry entry;
        entry.key = in.string();
        entry.value = get_property_value(in);
        component.properties.push_back(std::move(entry));
    }
    return component;
}

/**
 * @brief Appends an entity record.
 * @param out Request being built.
 * @param entity Entity to append.
 */
void put_entity(ByteWriter& out, const EntityRecord& entity) {
    out.guid(entity.id);
    out.string(entity.name);
    out.transform(entity.transform);
    out.guid(entity.parent);
    out.i32(entity.order);
    out.boolean(entity.active);
    out.count(entity.groups.size());
    for (const std::string& group : entity.groups) {
        out.string(group);
    }
    out.count(entity.components.size());
    for (const ComponentRecord& component : entity.components) {
        put_component(out, component);
    }
}

/**
 * @brief Reads an entity record.
 * @param in Answer being read.
 * @return The entity.
 */
[[nodiscard]] EntityRecord get_entity(ByteReader& in) {
    EntityRecord entity;
    entity.id = in.guid();
    entity.name = in.string();
    entity.transform = in.transform();
    entity.parent = in.guid();
    entity.order = in.i32();
    entity.active = in.boolean();
    const std::size_t groups = in.count();
    for (std::size_t index = 0; index < groups; ++index) {
        entity.groups.push_back(in.string());
    }
    const std::size_t components = in.count();
    for (std::size_t index = 0; index < components; ++index) {
        entity.components.push_back(get_component(in));
    }
    return entity;
}

/**
 * @brief Reads a prefab instance.
 * @param in Answer being read.
 * @return The instance.
 */
[[nodiscard]] PrefabInstanceRecord get_instance(ByteReader& in) {
    PrefabInstanceRecord instance;
    instance.id = in.guid();
    instance.name = in.string();
    instance.transform = in.transform();
    instance.parent = in.guid();
    instance.order = in.i32();
    instance.active = in.boolean();
    instance.prefab = get_asset(in);
    const std::size_t count = in.count();
    for (std::size_t index = 0; index < count; ++index) {
        PropertyOverride value;
        value.entity = in.guid();
        value.component = in.guid();
        value.property = in.string();
        value.value = get_property_value(in);
        instance.overrides.push_back(std::move(value));
    }
    return instance;
}

/**
 * @brief Appends the settings of a scene file in the order the Rust layout
 * reads them.
 * @param out Request being built.
 * @param settings Settings to append.
 */
void put_settings(ByteWriter& out, const SceneSettings& settings) {
    const EnvironmentSettings& environment = settings.environment;
    out.u8(static_cast<std::uint8_t>(environment.background_mode));
    out.color(environment.background);
    out.u8(static_cast<std::uint8_t>(environment.sky_model));
    out.color(environment.sky_top);
    out.color(environment.sky_horizon);
    out.color(environment.sky_ground);
    out.f32(environment.sky_energy);
    out.f32(environment.sky_haze);
    out.f32(environment.star_energy);
    out.vec3(environment.star_axis);
    out.f32(environment.star_rotation);
    out.u8(static_cast<std::uint8_t>(environment.ambient_source));
    out.color(environment.ambient);
    out.f32(environment.ambient_energy);
    out.boolean(environment.ambient_occlusion);
    out.f32(environment.ambient_occlusion_distance);
    out.f32(environment.ambient_occlusion_intensity);
    out.boolean(environment.soft_shadows_enabled);
    out.f32(environment.shadow_softness);
    out.boolean(environment.taa_enabled);
    out.f32(environment.taa_history_weight);
    out.boolean(environment.bloom_enabled);
    out.f32(environment.bloom_threshold);
    out.f32(environment.bloom_intensity);
    out.f32(environment.exposure);
    out.u8(static_cast<std::uint8_t>(environment.exposure_mode));
    out.f32(environment.auto_exposure.minimum);
    out.f32(environment.auto_exposure.maximum);
    out.f32(environment.auto_exposure.speed);
    out.f32(environment.auto_exposure.key);
    out.u8(static_cast<std::uint8_t>(environment.tonemapper));
    const Fog& fog = environment.fog;
    out.boolean(fog.enabled);
    out.color(fog.color);
    out.f32(fog.density);
    out.f32(fog.height);
    out.f32(fog.falloff);
    out.f32(fog.anisotropy);
    out.f32(fog.distance);
    out.f32(fog.ambient);
    const Clouds& clouds = environment.clouds;
    out.boolean(clouds.enabled);
    out.f32(clouds.coverage);
    out.f32(clouds.density);
    out.f32(clouds.type);
    out.f32(clouds.bottom);
    out.f32(clouds.thickness);
    out.f32(clouds.erosion);
    out.vec3(clouds.wind);
    out.f32(clouds.shadow);
    out.f32(clouds.shape_scale);
    out.f32(clouds.detail_scale);
    out.f32(clouds.weather_scale);
    out.f32(clouds.extinction);
    out.f32(clouds.forward_scattering);
    out.f32(clouds.back_scattering);
    out.f32(clouds.back_weight);
    out.f32(clouds.sun_scale);
    out.f32(clouds.ambient_scale);
    out.f32(clouds.ambient_dimming);
    out.f32(clouds.shadow_extent);
    const Atmosphere& atmosphere = environment.atmosphere;
    out.f32(atmosphere.planet_radius);
    out.f32(atmosphere.height);
    out.color(atmosphere.rayleigh);
    out.f32(atmosphere.rayleigh_height);
    out.f32(atmosphere.mie_height);
    out.f32(atmosphere.mie_anisotropy);
    out.f32(atmosphere.ozone);
    out.f32(settings.acoustics.reverb.send);
    out.f32(settings.acoustics.reverb.decay_seconds);
    out.f32(settings.acoustics.reverb.damping);
    out.f32(settings.acoustics.high_frequency_damping);
    out.f32(settings.acoustics.ambient_gain);
    const PhysicsSettings& physics = settings.physics;
    out.vec3(physics.gravity);
    out.f32(physics.fixed_step_seconds);
    out.u32(physics.substeps);
    out.u32(physics.max_steps_per_frame);
    out.f32(physics.contact_hertz);
    out.f32(physics.contact_damping_ratio);
    out.f32(physics.contact_push_out_speed);
    out.f32(physics.restitution_threshold);
    out.f32(physics.linear_slop);
    out.f32(physics.sleep_velocity_threshold);
    out.f32(physics.sleep_angular_velocity_threshold);
    out.f32(physics.time_to_sleep);
    out.boolean(physics.sleeping_enabled);
    out.boolean(physics.continuous_enabled);
    out.boolean(settings.destruction.enabled);
    out.f32(settings.destruction.minimum_impact_speed);
    out.f32(settings.destruction.stress_falloff_radius);
    out.f32(settings.destruction.maximum_damage_radius);
    out.guid(settings.starting_camera);
}

/**
 * @brief Reads the settings of a scene file.
 * @param in Answer being read.
 * @return The settings; the physics tuning the file does not hold keeps its
 * defaults.
 */
[[nodiscard]] SceneSettings get_settings(ByteReader& in) {
    SceneSettings settings;
    EnvironmentSettings& environment = settings.environment;
    environment.background_mode = static_cast<BackgroundMode>(in.u8());
    environment.background = in.color();
    environment.sky_model = static_cast<SkyModel>(in.u8());
    environment.sky_top = in.color();
    environment.sky_horizon = in.color();
    environment.sky_ground = in.color();
    environment.sky_energy = in.f32();
    environment.sky_haze = in.f32();
    environment.star_energy = in.f32();
    environment.star_axis = in.vec3();
    environment.star_rotation = in.f32();
    environment.ambient_source = static_cast<AmbientSource>(in.u8());
    environment.ambient = in.color();
    environment.ambient_energy = in.f32();
    environment.ambient_occlusion = in.boolean();
    environment.ambient_occlusion_distance = in.f32();
    environment.ambient_occlusion_intensity = in.f32();
    environment.soft_shadows_enabled = in.boolean();
    environment.shadow_softness = in.f32();
    environment.taa_enabled = in.boolean();
    environment.taa_history_weight = in.f32();
    environment.bloom_enabled = in.boolean();
    environment.bloom_threshold = in.f32();
    environment.bloom_intensity = in.f32();
    environment.exposure = in.f32();
    environment.exposure_mode = static_cast<ExposureMode>(in.u8());
    environment.auto_exposure.minimum = in.f32();
    environment.auto_exposure.maximum = in.f32();
    environment.auto_exposure.speed = in.f32();
    environment.auto_exposure.key = in.f32();
    environment.tonemapper = static_cast<Tonemapper>(in.u8());
    Fog& fog = environment.fog;
    fog.enabled = in.boolean();
    fog.color = in.color();
    fog.density = in.f32();
    fog.height = in.f32();
    fog.falloff = in.f32();
    fog.anisotropy = in.f32();
    fog.distance = in.f32();
    fog.ambient = in.f32();
    Clouds& clouds = environment.clouds;
    clouds.enabled = in.boolean();
    clouds.coverage = in.f32();
    clouds.density = in.f32();
    clouds.type = in.f32();
    clouds.bottom = in.f32();
    clouds.thickness = in.f32();
    clouds.erosion = in.f32();
    clouds.wind = in.vec3();
    clouds.shadow = in.f32();
    clouds.shape_scale = in.f32();
    clouds.detail_scale = in.f32();
    clouds.weather_scale = in.f32();
    clouds.extinction = in.f32();
    clouds.forward_scattering = in.f32();
    clouds.back_scattering = in.f32();
    clouds.back_weight = in.f32();
    clouds.sun_scale = in.f32();
    clouds.ambient_scale = in.f32();
    clouds.ambient_dimming = in.f32();
    clouds.shadow_extent = in.f32();
    Atmosphere& atmosphere = environment.atmosphere;
    atmosphere.planet_radius = in.f32();
    atmosphere.height = in.f32();
    atmosphere.rayleigh = in.color();
    atmosphere.rayleigh_height = in.f32();
    atmosphere.mie_height = in.f32();
    atmosphere.mie_anisotropy = in.f32();
    atmosphere.ozone = in.f32();
    settings.acoustics.reverb.send = in.f32();
    settings.acoustics.reverb.decay_seconds = in.f32();
    settings.acoustics.reverb.damping = in.f32();
    settings.acoustics.high_frequency_damping = in.f32();
    settings.acoustics.ambient_gain = in.f32();
    PhysicsSettings& physics = settings.physics;
    physics.gravity = in.vec3();
    physics.fixed_step_seconds = in.f32();
    physics.substeps = in.u32();
    physics.max_steps_per_frame = in.u32();
    physics.contact_hertz = in.f32();
    physics.contact_damping_ratio = in.f32();
    physics.contact_push_out_speed = in.f32();
    physics.restitution_threshold = in.f32();
    physics.linear_slop = in.f32();
    physics.sleep_velocity_threshold = in.f32();
    physics.sleep_angular_velocity_threshold = in.f32();
    physics.time_to_sleep = in.f32();
    physics.sleeping_enabled = in.boolean();
    physics.continuous_enabled = in.boolean();
    settings.destruction.enabled = in.boolean();
    settings.destruction.minimum_impact_speed = in.f32();
    settings.destruction.stress_falloff_radius = in.f32();
    settings.destruction.maximum_damage_radius = in.f32();
    settings.starting_camera = in.guid();
    return settings;
}

} // namespace

void ByteWriter::u8(std::uint8_t value) {
    bytes_.push_back(value);
}

void ByteWriter::boolean(bool value) {
    bytes_.push_back(value ? 1U : 0U);
}

void ByteWriter::u32(std::uint32_t value) {
    append_integer(bytes_, value);
}

void ByteWriter::i32(std::int32_t value) {
    append_integer(bytes_, static_cast<std::uint32_t>(value));
}

void ByteWriter::u64(std::uint64_t value) {
    append_integer(bytes_, value);
}

void ByteWriter::i64(std::int64_t value) {
    append_integer(bytes_, static_cast<std::uint64_t>(value));
}

void ByteWriter::f32(float value) {
    append_integer(bytes_, std::bit_cast<std::uint32_t>(value));
}

void ByteWriter::f64(double value) {
    append_integer(bytes_, std::bit_cast<std::uint64_t>(value));
}

void ByteWriter::count(std::size_t count) {
    if (count > std::numeric_limits<std::uint32_t>::max()) {
        throw std::runtime_error{"a length does not fit in 32 bits"};
    }
    u32(static_cast<std::uint32_t>(count));
}

void ByteWriter::string(std::string_view text) {
    count(text.size());
    bytes_.insert(bytes_.end(), text.begin(), text.end());
}

void ByteWriter::guid(Guid value) {
    u64(value.high);
    u64(value.low);
}

void ByteWriter::vec3(Vec3 value) {
    f32(value.x);
    f32(value.y);
    f32(value.z);
}

void ByteWriter::color(Color value) {
    f32(value.r);
    f32(value.g);
    f32(value.b);
}

void ByteWriter::quat(Quat value) {
    f32(value.x);
    f32(value.y);
    f32(value.z);
    f32(value.w);
}

void ByteWriter::transform(const Transform& value) {
    vec3(value.basis.x);
    vec3(value.basis.y);
    vec3(value.basis.z);
    vec3(value.origin);
}

std::span<const std::uint8_t> ByteReader::take(std::size_t count) {
    if (count > bytes_.size() - position_) {
        throw std::runtime_error{"document answer is truncated"};
    }
    const std::span<const std::uint8_t> taken =
        bytes_.subspan(position_, count);
    position_ += count;
    return taken;
}

std::uint8_t ByteReader::u8() {
    return take(1)[0];
}

bool ByteReader::boolean() {
    return u8() != 0;
}

std::uint32_t ByteReader::u32() {
    std::uint32_t value = 0;
    const std::span<const std::uint8_t> raw = take(sizeof(value));
    for (std::size_t index = 0; index < sizeof(value); ++index) {
        value |= static_cast<std::uint32_t>(raw[index]) << (index * 8U);
    }
    return value;
}

std::int32_t ByteReader::i32() {
    return static_cast<std::int32_t>(u32());
}

std::uint64_t ByteReader::u64() {
    std::uint64_t value = 0;
    const std::span<const std::uint8_t> raw = take(sizeof(value));
    for (std::size_t index = 0; index < sizeof(value); ++index) {
        value |= static_cast<std::uint64_t>(raw[index]) << (index * 8U);
    }
    return value;
}

std::int64_t ByteReader::i64() {
    return static_cast<std::int64_t>(u64());
}

float ByteReader::f32() {
    return std::bit_cast<float>(u32());
}

double ByteReader::f64() {
    return std::bit_cast<double>(u64());
}

std::size_t ByteReader::count() {
    const std::size_t value = u32();
    if (value > bytes_.size() - position_) {
        throw std::runtime_error{"document answer is truncated"};
    }
    return value;
}

std::string ByteReader::string() {
    const std::size_t length = count();
    const std::span<const std::uint8_t> raw = take(length);
    return std::string{reinterpret_cast<const char*>(raw.data()), raw.size()};
}

Guid ByteReader::guid() {
    Guid value;
    value.high = u64();
    value.low = u64();
    return value;
}

Vec3 ByteReader::vec3() {
    Vec3 value;
    value.x = f32();
    value.y = f32();
    value.z = f32();
    return value;
}

Color ByteReader::color() {
    Color value;
    value.r = f32();
    value.g = f32();
    value.b = f32();
    return value;
}

Quat ByteReader::quat() {
    Quat value;
    value.x = f32();
    value.y = f32();
    value.z = f32();
    value.w = f32();
    return value;
}

Transform ByteReader::transform() {
    Transform value;
    value.basis.x = vec3();
    value.basis.y = vec3();
    value.basis.z = vec3();
    value.origin = vec3();
    return value;
}

std::string path_text(const std::filesystem::path& path) {
    const std::u8string text = path.u8string();
    return std::string{reinterpret_cast<const char*>(text.data()), text.size()};
}

std::filesystem::path path_from_text(std::string_view text) {
    return std::filesystem::path{std::u8string{
        reinterpret_cast<const char8_t*>(text.data()), text.size()}};
}

std::vector<std::uint8_t> document_call(DocumentOp op,
                                        const ByteWriter& request) {
    const std::vector<std::uint8_t>& bytes = request.bytes();
    std::vector<std::uint8_t> answer(
        std::max(initial_answer_capacity, bytes.size() * 2U));
    std::string message(message_capacity, '\0');
    VoxelDocumentBuffer output{answer.data(), answer.size(), 0};
    VoxelDocumentBuffer error{reinterpret_cast<std::uint8_t*>(message.data()),
                              message.size(), 0};
    std::int32_t status =
        voxel_document_call(static_cast<std::uint32_t>(op), bytes.data(),
                            bytes.size(), &output, &error);
    if (status == voxel_document_buffer_too_small) {
        answer.assign(output.length, 0);
        output = VoxelDocumentBuffer{answer.data(), answer.size(), 0};
        status =
            voxel_document_call(static_cast<std::uint32_t>(op), bytes.data(),
                                bytes.size(), &output, &error);
    }
    if (status != voxel_document_ok) {
        message.resize(std::min(error.length, message.size()));
        throw std::runtime_error{message};
    }
    answer.resize(output.length);
    return answer;
}

void put_property_value(ByteWriter& out, const PropertyValue& value) {
    out.u8(static_cast<std::uint8_t>(value.type));
    out.boolean(value.boolean);
    out.i64(value.integer);
    out.f32(value.number);
    out.string(value.text);
    out.vec3(value.vector);
    out.color(value.color);
    out.quat(value.rotation);
    out.transform(value.transform);
    put_asset(out, value.asset);
    put_entity_reference(out, value.entity);
    out.guid(value.component);
    out.count(value.items.size());
    for (const PropertyValue& item : value.items) {
        put_property_value(out, item);
    }
}

PropertyValue get_property_value(ByteReader& in) {
    PropertyValue value;
    value.type = static_cast<PropertyType>(in.u8());
    value.boolean = in.boolean();
    value.integer = in.i64();
    value.number = in.f32();
    value.text = in.string();
    value.vector = in.vec3();
    value.color = in.color();
    value.rotation = in.quat();
    value.transform = in.transform();
    value.asset = get_asset(in);
    value.entity = get_entity_reference(in);
    value.component = in.guid();
    const std::size_t count = in.count();
    for (std::size_t index = 0; index < count; ++index) {
        value.items.push_back(get_property_value(in));
    }
    return value;
}

void put_document(ByteWriter& out, const EntityDocument& document) {
    out.count(document.entities.size());
    for (const EntityRecord& entity : document.entities) {
        put_entity(out, entity);
    }
    out.count(document.instances.size());
    for (const PrefabInstanceRecord& instance : document.instances) {
        put_instance(out, instance);
    }
}

EntityDocument get_document(ByteReader& in) {
    EntityDocument document;
    const std::size_t entities = in.count();
    for (std::size_t index = 0; index < entities; ++index) {
        document.entities.push_back(get_entity(in));
    }
    const std::size_t instances = in.count();
    for (std::size_t index = 0; index < instances; ++index) {
        document.instances.push_back(get_instance(in));
    }
    return document;
}

void put_instance(ByteWriter& out, const PrefabInstanceRecord& instance) {
    out.guid(instance.id);
    out.string(instance.name);
    out.transform(instance.transform);
    out.guid(instance.parent);
    out.i32(instance.order);
    out.boolean(instance.active);
    put_asset(out, instance.prefab);
    out.count(instance.overrides.size());
    for (const PropertyOverride& value : instance.overrides) {
        out.guid(value.entity);
        out.guid(value.component);
        out.string(value.property);
        put_property_value(out, value.value);
    }
}

void put_scene(ByteWriter& out, const SceneAsset& asset) {
    out.guid(asset.id);
    put_document(out, asset.content);
    put_settings(out, asset.settings);
}

SceneAsset get_scene(ByteReader& in) {
    SceneAsset asset;
    asset.id = in.guid();
    asset.content = get_document(in);
    asset.settings = get_settings(in);
    return asset;
}

void put_entity_asset(ByteWriter& out, Guid id, const EntityDocument& content) {
    out.guid(id);
    put_document(out, content);
}

EntityDocument get_entity_asset(ByteReader& in, Guid& id) {
    id = in.guid();
    return get_document(in);
}

void put_component_types(ByteWriter& out,
                         std::span<const ComponentTypeDescriptor> types) {
    out.count(types.size());
    for (const ComponentTypeDescriptor& type : types) {
        out.string(type.key);
        out.string(type.label);
        out.string(type.category);
        out.u32(type.schema_version);
        out.u8(static_cast<std::uint8_t>(type.source));
        out.boolean(type.allow_multiple);
        out.boolean(type.removable);
        out.count(type.required_types.size());
        for (const std::string& required : type.required_types) {
            out.string(required);
        }
        out.count(type.conflicting_types.size());
        for (const std::string& conflict : type.conflicting_types) {
            out.string(conflict);
        }
        out.count(type.properties.size());
        for (const PropertyDescriptor& property : type.properties) {
            out.string(property.key);
            out.string(property.label);
            out.u8(static_cast<std::uint8_t>(property.type));
            put_property_value(out, property.default_value);
            out.count(property.options.size());
            for (const PropertyEnumOption& option : property.options) {
                out.string(option.key);
                out.string(option.label);
            }
            out.u8(static_cast<std::uint8_t>(property.element_type));
            out.u32(property.max_items);
            out.f32(property.minimum);
            out.f32(property.maximum);
            out.f32(property.step);
        }
    }
}

std::vector<ComponentTypeDescriptor> get_component_types(ByteReader& in) {
    std::vector<ComponentTypeDescriptor> types;
    const std::size_t count = in.count();
    for (std::size_t index = 0; index < count; ++index) {
        ComponentTypeDescriptor type;
        type.key = in.string();
        type.label = in.string();
        type.category = in.string();
        type.schema_version = in.u32();
        type.source = static_cast<ComponentSource>(in.u8());
        type.allow_multiple = in.boolean();
        type.removable = in.boolean();
        const std::size_t required = in.count();
        for (std::size_t item = 0; item < required; ++item) {
            type.required_types.push_back(in.string());
        }
        const std::size_t conflicting = in.count();
        for (std::size_t item = 0; item < conflicting; ++item) {
            type.conflicting_types.push_back(in.string());
        }
        const std::size_t properties = in.count();
        for (std::size_t item = 0; item < properties; ++item) {
            PropertyDescriptor property;
            property.key = in.string();
            property.label = in.string();
            property.type = static_cast<PropertyType>(in.u8());
            property.default_value = get_property_value(in);
            const std::size_t options = in.count();
            for (std::size_t option = 0; option < options; ++option) {
                PropertyEnumOption entry;
                entry.key = in.string();
                entry.label = in.string();
                property.options.push_back(std::move(entry));
            }
            property.element_type = static_cast<PropertyType>(in.u8());
            property.max_items = in.u32();
            property.minimum = in.f32();
            property.maximum = in.f32();
            property.step = in.f32();
            type.properties.push_back(std::move(property));
        }
        types.push_back(std::move(type));
    }
    return types;
}

void put_game_schema(ByteWriter& out, const GameSchema& schema) {
    out.u32(schema.protocol_version);
    out.string(schema.build_id);
    out.string(schema.fingerprint);
    put_component_types(out, schema.types);
}

GameSchema get_game_schema(ByteReader& in) {
    GameSchema schema;
    schema.protocol_version = in.u32();
    schema.build_id = in.string();
    schema.fingerprint = in.string();
    schema.types = get_component_types(in);
    return schema;
}

void put_animation_clip(ByteWriter& out, const AnimationClipAsset& clip) {
    out.guid(clip.id);
    out.string(clip.name);
    out.f32(clip.duration_seconds);
    out.u8(static_cast<std::uint8_t>(clip.loop));
    out.f32(clip.step_seconds);
    out.count(clip.tracks.size());
    for (const AnimationTrack& track : clip.tracks) {
        out.u8(static_cast<std::uint8_t>(track.kind));
        out.u8(static_cast<std::uint8_t>(track.interpolation));
        out.string(track.target);
        out.boolean(track.enabled);
        out.count(track.keys.size());
        for (const AnimationKey& key : track.keys) {
            out.f32(key.time);
            out.vec3(key.vector);
            out.quat(key.rotation);
            out.boolean(key.flag);
            out.string(key.event);
            out.u8(static_cast<std::uint8_t>(key.easing.transition));
            out.u8(static_cast<std::uint8_t>(key.easing.ease));
        }
    }
    out.count(clip.markers.size());
    for (const AnimationMarker& marker : clip.markers) {
        out.string(marker.name);
        out.f32(marker.time);
    }
}

AnimationClipAsset get_animation_clip(ByteReader& in) {
    AnimationClipAsset clip;
    clip.id = in.guid();
    clip.name = in.string();
    clip.duration_seconds = in.f32();
    clip.loop = static_cast<AnimationLoopMode>(in.u8());
    clip.step_seconds = in.f32();
    const std::size_t tracks = in.count();
    for (std::size_t index = 0; index < tracks; ++index) {
        AnimationTrack track;
        track.kind = static_cast<AnimationTrackKind>(in.u8());
        track.interpolation = static_cast<AnimationInterpolation>(in.u8());
        track.target = in.string();
        track.enabled = in.boolean();
        const std::size_t keys = in.count();
        for (std::size_t item = 0; item < keys; ++item) {
            AnimationKey key;
            key.time = in.f32();
            key.vector = in.vec3();
            key.rotation = in.quat();
            key.flag = in.boolean();
            key.event = in.string();
            key.easing.transition = static_cast<AnimationTransition>(in.u8());
            key.easing.ease = static_cast<AnimationEase>(in.u8());
            track.keys.push_back(std::move(key));
        }
        clip.tracks.push_back(std::move(track));
    }
    const std::size_t markers = in.count();
    for (std::size_t index = 0; index < markers; ++index) {
        AnimationMarker marker;
        marker.name = in.string();
        marker.time = in.f32();
        clip.markers.push_back(std::move(marker));
    }
    return clip;
}

void put_audio_resource(ByteWriter& out, const AudioResourceAsset& asset) {
    out.guid(asset.id);
    out.u8(static_cast<std::uint8_t>(asset.mode));
    out.u32(asset.avoid_recent);
    out.f32(asset.gain.minimum);
    out.f32(asset.gain.maximum);
    out.f32(asset.pitch.minimum);
    out.f32(asset.pitch.maximum);
    out.u32(asset.bus.value);
    out.count(asset.entries.size());
    for (const AudioResourceEntry& entry : asset.entries) {
        out.guid(entry.id);
        put_asset(out, entry.clip);
        out.f32(entry.weight);
        out.f32(entry.gain);
    }
}

AudioResourceAsset get_audio_resource(ByteReader& in) {
    AudioResourceAsset asset;
    asset.id = in.guid();
    asset.mode = static_cast<AudioSelectionMode>(in.u8());
    asset.avoid_recent = in.u32();
    asset.gain.minimum = in.f32();
    asset.gain.maximum = in.f32();
    asset.pitch.minimum = in.f32();
    asset.pitch.maximum = in.f32();
    asset.bus = AudioBusId{in.u32()};
    const std::size_t entries = in.count();
    for (std::size_t index = 0; index < entries; ++index) {
        AudioResourceEntry entry;
        entry.id = in.guid();
        entry.clip = get_asset(in);
        entry.weight = in.f32();
        entry.gain = in.f32();
        asset.entries.push_back(std::move(entry));
    }
    return asset;
}

namespace {

/**
 * @brief Appends a particle curve.
 * @param out Request being built.
 * @param curve Curve to append.
 */
void put_curve(ByteWriter& out, const ParticleCurve& curve) {
    out.u8(static_cast<std::uint8_t>(curve.interpolation));
    out.count(curve.points.size());
    for (const ParticleCurvePoint& point : curve.points) {
        out.f32(point.offset);
        out.f32(point.value);
    }
}

/**
 * @brief Reads a particle curve.
 * @param in Answer being read.
 * @return The curve.
 */
[[nodiscard]] ParticleCurve get_curve(ByteReader& in) {
    ParticleCurve curve;
    curve.interpolation = static_cast<ParticleCurveInterpolation>(in.u8());
    const std::size_t count = in.count();
    curve.points.reserve(count);
    for (std::size_t index = 0; index < count; ++index) {
        ParticleCurvePoint point;
        point.offset = in.f32();
        point.value = in.f32();
        curve.points.push_back(point);
    }
    return curve;
}

/**
 * @brief Appends a particle gradient.
 * @param out Request being built.
 * @param gradient Gradient to append.
 */
void put_gradient(ByteWriter& out, const ParticleGradient& gradient) {
    out.count(gradient.stops.size());
    for (const ParticleGradientStop& stop : gradient.stops) {
        out.f32(stop.offset);
        out.color(stop.value.color);
        out.f32(stop.value.alpha);
    }
}

/**
 * @brief Reads a particle gradient.
 * @param in Answer being read.
 * @return The gradient.
 */
[[nodiscard]] ParticleGradient get_gradient(ByteReader& in) {
    ParticleGradient gradient;
    const std::size_t count = in.count();
    gradient.stops.reserve(count);
    for (std::size_t index = 0; index < count; ++index) {
        ParticleGradientStop stop;
        stop.offset = in.f32();
        stop.value.color = in.color();
        stop.value.alpha = in.f32();
        gradient.stops.push_back(stop);
    }
    return gradient;
}

} // namespace

void put_particle_effect(ByteWriter& out, const ParticleEffectAsset& effect) {
    out.guid(effect.id);
    out.u32(effect.amount);
    out.f32(effect.lifetime);
    out.boolean(effect.one_shot);
    out.f32(effect.preprocess);
    out.f32(effect.explosiveness);
    out.f32(effect.randomness);
    out.f32(effect.lifetime_randomness);
    out.boolean(effect.local_coords);
    const ParticleEmission& emission = effect.emission;
    out.u8(static_cast<std::uint8_t>(emission.shape));
    out.vec3(emission.offset);
    out.f32(emission.sphere_radius);
    out.vec3(emission.box_extents);
    out.vec3(emission.ring_axis);
    out.f32(emission.ring_radius);
    out.f32(emission.ring_inner_radius);
    out.f32(emission.ring_height);
    out.vec3(effect.direction);
    out.f32(effect.spread_degrees);
    out.f32(effect.flatness);
    out.f32(effect.inherit_velocity);
    out.vec3(effect.gravity);
    out.f32(effect.wind_influence);
    for (const ParticleParameter& parameter : effect.parameters) {
        out.f32(parameter.minimum);
        out.f32(parameter.maximum);
        put_curve(out, parameter.curve);
    }
    out.color(effect.color);
    put_gradient(out, effect.color_ramp);
    put_gradient(out, effect.color_initial_ramp);
    put_curve(out, effect.alpha_curve);
    const ParticleTurbulence& turbulence = effect.turbulence;
    out.boolean(turbulence.enabled);
    out.f32(turbulence.strength);
    out.f32(turbulence.scale);
    out.vec3(turbulence.speed);
    out.f32(turbulence.speed_random);
    const ParticleCollision& collision = effect.collision;
    out.u8(static_cast<std::uint8_t>(collision.mode));
    out.f32(collision.friction);
    out.f32(collision.bounce);
    out.boolean(collision.use_scale);
    const ParticleGas& gas = effect.gas;
    out.boolean(gas.enabled);
    out.f32(gas.spacing);
    out.f32(gas.pressure);
    out.f32(gas.viscosity);
    out.f32(gas.stir);
    const ParticleSubEmitter& sub = effect.sub_emitter;
    out.u8(static_cast<std::uint8_t>(sub.mode));
    put_asset(out, sub.effect);
    out.f32(sub.frequency);
    out.u32(sub.amount);
    out.boolean(sub.keep_velocity);
    const ParticleDraw& draw = effect.draw;
    out.u8(static_cast<std::uint8_t>(draw.sprite));
    out.u8(static_cast<std::uint8_t>(draw.billboard));
    out.u8(static_cast<std::uint8_t>(draw.shading));
    out.u8(static_cast<std::uint8_t>(draw.blend));
    out.u8(static_cast<std::uint8_t>(draw.layer));
    out.f32(draw.size);
    out.f32(draw.energy);
    out.f32(draw.emission);
    out.f32(draw.velocity_stretch);
    out.f32(draw.soft_distance);
    out.f32(draw.density);
    out.f32(draw.ambient_share);
    out.f32(draw.scatter_anisotropy);
    out.f32(draw.scatter_floor);
    out.boolean(draw.self_shadow);
    out.boolean(draw.receive_shadows);
    out.boolean(draw.cast_shadows);
    const ParticleField& field = effect.field;
    out.boolean(field.enabled);
    out.vec3(field.extents);
    out.f32(field.density);
    out.vec3(field.velocity);
    out.f32(field.speed_random);
    out.f32(field.size_random);
    out.vec3(field.sway);
    out.f32(field.sway_frequency);
    out.f32(field.twinkle);
    out.f32(field.twinkle_rate);
    out.f32(field.alpha);
    out.f32(field.edge_fade);
    out.f32(field.near_fade_start);
    out.f32(field.near_fade_end);
    out.f32(field.minimum_pixels);
    out.u8(static_cast<std::uint8_t>(field.cover));
    out.f32(field.impact_ratio);
    const ParticleLight& light = effect.light;
    out.boolean(light.enabled);
    out.color(light.color);
    out.f32(light.energy);
    out.f32(light.range);
    out.f32(light.size);
    out.f32(light.flicker);
    out.boolean(light.shadow);
}

ParticleEffectAsset get_particle_effect(ByteReader& in) {
    ParticleEffectAsset effect;
    effect.id = in.guid();
    effect.amount = in.u32();
    effect.lifetime = in.f32();
    effect.one_shot = in.boolean();
    effect.preprocess = in.f32();
    effect.explosiveness = in.f32();
    effect.randomness = in.f32();
    effect.lifetime_randomness = in.f32();
    effect.local_coords = in.boolean();
    ParticleEmission& emission = effect.emission;
    emission.shape = static_cast<ParticleEmissionShape>(in.u8());
    emission.offset = in.vec3();
    emission.sphere_radius = in.f32();
    emission.box_extents = in.vec3();
    emission.ring_axis = in.vec3();
    emission.ring_radius = in.f32();
    emission.ring_inner_radius = in.f32();
    emission.ring_height = in.f32();
    effect.direction = in.vec3();
    effect.spread_degrees = in.f32();
    effect.flatness = in.f32();
    effect.inherit_velocity = in.f32();
    effect.gravity = in.vec3();
    effect.wind_influence = in.f32();
    for (ParticleParameter& parameter : effect.parameters) {
        parameter.minimum = in.f32();
        parameter.maximum = in.f32();
        parameter.curve = get_curve(in);
    }
    effect.color = in.color();
    effect.color_ramp = get_gradient(in);
    effect.color_initial_ramp = get_gradient(in);
    effect.alpha_curve = get_curve(in);
    ParticleTurbulence& turbulence = effect.turbulence;
    turbulence.enabled = in.boolean();
    turbulence.strength = in.f32();
    turbulence.scale = in.f32();
    turbulence.speed = in.vec3();
    turbulence.speed_random = in.f32();
    ParticleCollision& collision = effect.collision;
    collision.mode = static_cast<ParticleCollisionMode>(in.u8());
    collision.friction = in.f32();
    collision.bounce = in.f32();
    collision.use_scale = in.boolean();
    ParticleGas& gas = effect.gas;
    gas.enabled = in.boolean();
    gas.spacing = in.f32();
    gas.pressure = in.f32();
    gas.viscosity = in.f32();
    gas.stir = in.f32();
    ParticleSubEmitter& sub = effect.sub_emitter;
    sub.mode = static_cast<ParticleSubEmitterMode>(in.u8());
    sub.effect = get_asset(in);
    sub.frequency = in.f32();
    sub.amount = in.u32();
    sub.keep_velocity = in.boolean();
    ParticleDraw& draw = effect.draw;
    draw.sprite = static_cast<ParticleSprite>(in.u8());
    draw.billboard = static_cast<ParticleBillboard>(in.u8());
    draw.shading = static_cast<ParticleShading>(in.u8());
    draw.blend = static_cast<ParticleBlend>(in.u8());
    draw.layer = static_cast<ParticleLayer>(in.u8());
    draw.size = in.f32();
    draw.energy = in.f32();
    draw.emission = in.f32();
    draw.velocity_stretch = in.f32();
    draw.soft_distance = in.f32();
    draw.density = in.f32();
    draw.ambient_share = in.f32();
    draw.scatter_anisotropy = in.f32();
    draw.scatter_floor = in.f32();
    draw.self_shadow = in.boolean();
    draw.receive_shadows = in.boolean();
    draw.cast_shadows = in.boolean();
    ParticleField& field = effect.field;
    field.enabled = in.boolean();
    field.extents = in.vec3();
    field.density = in.f32();
    field.velocity = in.vec3();
    field.speed_random = in.f32();
    field.size_random = in.f32();
    field.sway = in.vec3();
    field.sway_frequency = in.f32();
    field.twinkle = in.f32();
    field.twinkle_rate = in.f32();
    field.alpha = in.f32();
    field.edge_fade = in.f32();
    field.near_fade_start = in.f32();
    field.near_fade_end = in.f32();
    field.minimum_pixels = in.f32();
    field.cover = static_cast<ParticleFieldCover>(in.u8());
    field.impact_ratio = in.f32();
    ParticleLight& light = effect.light;
    light.enabled = in.boolean();
    light.color = in.color();
    light.energy = in.f32();
    light.range = in.f32();
    light.size = in.f32();
    light.flicker = in.f32();
    light.shadow = in.boolean();
    return effect;
}

void put_project_settings(ByteWriter& out, const ProjectSettings& settings) {
    out.string(settings.name);
    out.string(path_text(settings.game_executable));
    out.string(settings.game_arguments);
    out.string(path_text(settings.asset_root));
    out.string(path_text(settings.startup_scene));
    out.i32(settings.viewport_width);
    out.i32(settings.viewport_height);
}

ProjectSettings get_project_settings(ByteReader& in) {
    ProjectSettings settings;
    settings.name = in.string();
    settings.game_executable = in.string();
    settings.game_arguments = in.string();
    settings.asset_root = in.string();
    settings.startup_scene = in.string();
    settings.viewport_width = in.i32();
    settings.viewport_height = in.i32();
    return settings;
}

std::vector<std::string> get_strings(ByteReader& in) {
    std::vector<std::string> values;
    const std::size_t count = in.count();
    values.reserve(count);
    for (std::size_t index = 0; index < count; ++index) {
        values.push_back(in.string());
    }
    return values;
}

std::string answer_text(std::span<const std::uint8_t> answer) {
    return std::string{reinterpret_cast<const char*>(answer.data()),
                       answer.size()};
}

} // namespace voxel
