#include "tests/check.hpp"

#include <stdexcept>
#include <string>
#include <utility>
#include <voxel/behavior.hpp>
#include <voxel/game_schema.hpp>

namespace voxel::test {
namespace {

[[nodiscard]] ComponentTypeDescriptor door_type() {
    ComponentTypeDescriptor type;
    type.key = "game.door";
    type.label = "Door";
    type.schema_version = 3;
    type.source = ComponentSource::Game;
    type.allow_multiple = true;
    type.required_types.emplace_back("voxel.model");
    type.conflicting_types.emplace_back("game.window");

    PropertyDescriptor speed;
    speed.key = "open_speed";
    speed.label = "Open speed";
    speed.type = PropertyType::Float;
    speed.default_value = make_float(1.5F);
    speed.minimum = 0.0F;
    speed.maximum = 10.0F;
    speed.step = 0.05F;
    type.properties.push_back(std::move(speed));

    PropertyDescriptor mode;
    mode.key = "mode";
    mode.label = "Mode";
    mode.type = PropertyType::Enum;
    mode.default_value = make_enum("swing");
    mode.options.push_back(PropertyEnumOption{"swing", "Swing"});
    mode.options.push_back(PropertyEnumOption{"slide", "Slide"});
    type.properties.push_back(std::move(mode));

    PropertyDescriptor panel;
    panel.key = "panel";
    panel.label = "Panel";
    panel.type = PropertyType::EntityRef;
    panel.default_value = make_entity_ref(EntityReference{});
    type.properties.push_back(std::move(panel));
    return type;
}

} // namespace

void test_game_schema() {
    ComponentRegistry registry;
    register_builtin_component_types(registry);
    const std::string builtin_fingerprint = registry.fingerprint();
    registry.add_behavior(door_type(), [] { return nullptr; });
    VOXEL_CHECK(registry.fingerprint() != builtin_fingerprint);

    const GameSchema schema = export_game_schema(registry, "build-1");
    VOXEL_CHECK(schema.types.size() == 1);
    VOXEL_CHECK(schema.protocol_version == schema_protocol_version);
    VOXEL_CHECK(schema.build_id == "build-1");
    VOXEL_CHECK(schema.fingerprint == registry.fingerprint());

    const std::string text = write_game_schema(schema);
    const GameSchema parsed = read_game_schema(text);
    VOXEL_CHECK(parsed.types.size() == 1);
    VOXEL_CHECK(parsed.fingerprint == schema.fingerprint);
    const ComponentTypeDescriptor& type = parsed.types.front();
    VOXEL_CHECK(type.key == "game.door");
    VOXEL_CHECK(type.schema_version == 3);
    VOXEL_CHECK(type.allow_multiple);
    VOXEL_CHECK(type.source == ComponentSource::Game);
    VOXEL_CHECK(type.required_types.size() == 1);
    VOXEL_CHECK(type.conflicting_types.front() == "game.window");
    VOXEL_CHECK(type.properties.size() == 3);
    VOXEL_CHECK(type.find_property("open_speed") != nullptr);
    VOXEL_CHECK(
        approx(type.find_property("open_speed")->default_value.number, 1.5F));
    VOXEL_CHECK(type.find_property("mode")->options.size() == 2);
    VOXEL_CHECK(type.find_property("panel")->type == PropertyType::EntityRef);

    std::string wrong = text;
    const std::size_t marker = wrong.find("\"protocol_version\": 1");
    VOXEL_CHECK(marker != std::string::npos);
    wrong.replace(marker, std::string{"\"protocol_version\": 1"}.size(),
                  "\"protocol_version\": 9");
    VOXEL_CHECK(throws<std::runtime_error>(
        [&wrong] { static_cast<void>(read_game_schema(wrong)); }));

    ComponentRegistry editor_side;
    register_builtin_component_types(editor_side);
    apply_game_schema(parsed, editor_side);
    VOXEL_CHECK(editor_side.find("game.door") != nullptr);
    VOXEL_CHECK(editor_side.behavior_factory("game.door") == nullptr);
    VOXEL_CHECK(editor_side.fingerprint() == registry.fingerprint());

    GameSchema empty;
    apply_game_schema(empty, editor_side);
    VOXEL_CHECK(editor_side.find("game.door") == nullptr);
    VOXEL_CHECK(editor_side.find(component_keys::voxel_model) != nullptr);
    VOXEL_CHECK(editor_side.fingerprint() == builtin_fingerprint);
}

} // namespace voxel::test
