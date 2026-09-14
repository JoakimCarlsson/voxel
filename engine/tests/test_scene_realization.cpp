#include "tests/check.hpp"
#include "tests/document_fixtures.hpp"

#include <array>
#include <stdexcept>
#include <string>
#include <vector>
#include <voxel/scene.hpp>
#include <voxel/scene_realization.hpp>

namespace voxel::test {
namespace {

struct PrefabFixture {
    Fixture base;
    Guid prefab_asset{generate_guid()};
    Guid door_entity{};
    Guid panel_entity{};
    Guid behaviour{};

    PrefabFixture() {
        PrefabAsset prefab;
        prefab.id = prefab_asset;
        EntityRecord door = make_entity("Door");
        door.components.push_back(base.model_component());
        EntityRecord panel = make_entity("Panel");
        panel.parent = door.id;
        panel.transform.origin = Vec3{0.0F, 0.5F, 0.0F};
        panel.components.push_back(base.model_component());

        ComponentRecord opener;
        opener.id = generate_guid();
        opener.type = "game.door";
        opener.set("open_speed", make_float(1.5F));
        opener.set("panel", make_entity_ref(EntityReference{{}, panel.id}));
        behaviour = opener.id;
        door.components.push_back(std::move(opener));

        door_entity = door.id;
        panel_entity = panel.id;
        prefab.content.entities.push_back(std::move(door));
        prefab.content.entities.push_back(std::move(panel));
        base.assets.add_prefab("prefabs/door.prefab", std::move(prefab));
        base.assets.index().add(prefab_asset, "prefabs/door.prefab");

        ComponentTypeDescriptor type;
        type.key = "game.door";
        type.label = "Door";
        type.source = ComponentSource::Game;
        PropertyDescriptor speed;
        speed.key = "open_speed";
        speed.label = "Open speed";
        speed.type = PropertyType::Float;
        speed.default_value = make_float(1.5F);
        type.properties.push_back(std::move(speed));
        PropertyDescriptor panel_property;
        panel_property.key = "panel";
        panel_property.label = "Panel";
        panel_property.type = PropertyType::EntityRef;
        panel_property.default_value = make_entity_ref(EntityReference{});
        type.properties.push_back(std::move(panel_property));
        base.registry.add(std::move(type));
    }

    [[nodiscard]] AssetReference reference() const {
        return AssetReference{prefab_asset, "prefabs/door.prefab"};
    }
};

} // namespace

void test_scene_realization() {
    Fixture fixture;
    Scene scene;
    const RealizeInput input{scene, fixture.assets, fixture.registry};

    const EntityDocument document = crate_document(fixture);
    RealizeConfig config;
    config.name = "Level";
    const Realization realization = realize_document(input, document, config);

    VOXEL_CHECK(realization.root.valid());
    VOXEL_CHECK(realization.entities.size() == 2);
    VOXEL_CHECK(scene.entities().size() == 3);

    const EntityHandle crate =
        realized_entity(realization, {}, document.entities[0].id);
    const EntityHandle flame =
        realized_entity(realization, {}, document.entities[1].id);
    VOXEL_CHECK(crate.valid() && flame.valid());
    VOXEL_CHECK(scene.entity(flame).parent() == crate);
    VOXEL_CHECK(scene.find_voxel_body(crate).valid());
    VOXEL_CHECK(scene.find_voxel_grid(crate).valid());
    VOXEL_CHECK(scene.voxel_body_grid(scene.find_voxel_body(crate)) ==
                scene.find_voxel_grid(crate));
    VOXEL_CHECK(scene.voxel_grids().size() == 1);
    VOXEL_CHECK(scene.voxel_body_kind(scene.find_voxel_body(crate)) ==
                VoxelBodyKind::Dynamic);
    VOXEL_CHECK(scene.find_point_light(flame).valid());

    const Realization second = realize_document(input, document, config);
    const EntityHandle other =
        realized_entity(second, {}, document.entities[0].id);
    VOXEL_CHECK(other != crate);
    VoxelGrid& first_grid = scene.voxel_grid(scene.find_voxel_grid(crate));
    VoxelGrid& second_grid = scene.voxel_grid(scene.find_voxel_grid(other));
    std::size_t painted = first_grid.materials().size();
    for (std::size_t index = 0; index < first_grid.materials().size();
         ++index) {
        if (first_grid.materials()[index] != 0) {
            painted = index;
            break;
        }
    }
    VOXEL_CHECK(painted < first_grid.materials().size());
    if (painted < first_grid.materials().size()) {
        std::vector<MaterialId> cleared{first_grid.materials().begin(),
                                        first_grid.materials().end()};
        cleared[painted] = 0;
        first_grid.set_cells(cleared);
        VOXEL_CHECK(first_grid.materials()[painted] == 0);
        VOXEL_CHECK(second_grid.materials()[painted] != 0);
    }

    destroy_realization(scene, second);
    VOXEL_CHECK(scene.entities().size() == 3);

    EntityDocument broken = document;
    broken.entities[0].components[0].set(
        "asset", make_asset_ref(AssetReference{generate_guid(), "missing"}));
    const std::size_t before = scene.entities().size();
    VOXEL_CHECK(throws<std::runtime_error>(
        [&] { static_cast<void>(realize_document(input, broken, config)); }));
    VOXEL_CHECK(scene.entities().size() == before);
    VOXEL_CHECK(scene.voxel_grids().size() == 1);

    EntityDocument bare;
    EntityRecord model = make_entity("Model");
    model.components.push_back(fixture.model_component());
    const Guid model_id = model.id;
    bare.entities.push_back(std::move(model));
    const Realization bare_realized = realize_document(input, bare, config);
    const EntityHandle model_entity =
        realized_entity(bare_realized, {}, model_id);
    VOXEL_CHECK(scene.find_voxel_grid(model_entity).valid());
    VOXEL_CHECK(!scene.find_voxel_body(model_entity).valid());

    scene.voxel_grid(scene.find_voxel_grid(model_entity))
        .set(VoxelCoord{1, 1, 1}, 7);
    VoxelBodyConfig body{};
    body.dims = scene.voxel_grid(scene.find_voxel_grid(model_entity)).dims();
    body.kind = VoxelBodyKind::Static;
    attach_voxel_body(scene, model_entity, body);
    VOXEL_CHECK(scene.find_voxel_body(model_entity).valid());
    VOXEL_CHECK(scene.voxel_grid(scene.find_voxel_grid(model_entity))
                    .at(VoxelCoord{1, 1, 1}) == 7);
    detach_voxel_body(scene, model_entity);
    VOXEL_CHECK(!scene.find_voxel_body(model_entity).valid());
    VOXEL_CHECK(scene.find_voxel_grid(model_entity).valid());
    VOXEL_CHECK(scene.voxel_grid(scene.find_voxel_grid(model_entity))
                    .at(VoxelCoord{1, 1, 1}) == 7);
}

void test_prefab_instances() {
    PrefabFixture fixture;
    Scene scene;
    const RealizeInput input{scene, fixture.base.assets, fixture.base.registry};

    EntityDocument level;
    PrefabInstanceRecord first{};
    first.id = generate_guid();
    first.name = "Door A";
    first.prefab = fixture.reference();
    PrefabInstanceRecord second{};
    second.id = generate_guid();
    second.name = "Door B";
    second.transform.origin = Vec3{4.0F, 0.0F, 0.0F};
    second.prefab = fixture.reference();
    second.overrides.push_back(PropertyOverride{fixture.door_entity,
                                                fixture.behaviour, "open_speed",
                                                make_float(0.8F)});
    level.instances.push_back(first);
    level.instances.push_back(second);

    RealizeConfig config;
    config.create_root = false;
    const Realization realization = realize_document(input, level, config);

    const std::array<Guid, 1> first_path{first.id};
    const std::array<Guid, 1> second_path{second.id};
    const EntityHandle first_door =
        realized_entity(realization, first_path, fixture.door_entity);
    const EntityHandle second_door =
        realized_entity(realization, second_path, fixture.door_entity);
    const EntityHandle first_panel =
        realized_entity(realization, first_path, fixture.panel_entity);
    const EntityHandle second_panel =
        realized_entity(realization, second_path, fixture.panel_entity);
    VOXEL_CHECK(first_door.valid() && second_door.valid());
    VOXEL_CHECK(first_door != second_door);
    VOXEL_CHECK(first_panel != second_panel);

    VOXEL_CHECK(realization.behaviors.size() == 2);
    for (const RealizedBehavior& behaviour : realization.behaviors) {
        const EntityReference reference =
            property_entity(behaviour.record, "panel");
        const EntityHandle target = resolve_entity_reference(
            realization, behaviour.instances, reference);
        VOXEL_CHECK(target.valid());
        VOXEL_CHECK(scene.entity(target).parent() == behaviour.handle);
        const float speed = property_float(behaviour.record, "open_speed");
        VOXEL_CHECK(behaviour.handle == first_door ? approx(speed, 1.5F)
                                                   : approx(speed, 0.8F));
    }

    VOXEL_CHECK(approx(scene.entity_global_transform(second_door).origin,
                       Vec3{4.0F, 0.0F, 0.0F}));

    PrefabAsset revised = fixture.base.assets.prefab(fixture.reference());
    EntityRecord added = make_entity("Handle");
    added.parent = fixture.door_entity;
    added.transform.origin = Vec3{0.2F, 0.0F, 0.0F};
    const Guid handle_id = added.id;
    revised.content.entities.push_back(std::move(added));
    fixture.base.assets.add_prefab("prefabs/door.prefab", std::move(revised));

    Scene after;
    const RealizeInput refreshed{after, fixture.base.assets,
                                 fixture.base.registry};
    const Realization again = realize_document(refreshed, level, config);
    VOXEL_CHECK(again.behaviors.size() == 2);
    for (const RealizedBehavior& behaviour : again.behaviors) {
        const EntityHandle panel = resolve_entity_reference(
            again, behaviour.instances,
            property_entity(behaviour.record, "panel"));
        VOXEL_CHECK(panel.valid());
        VOXEL_CHECK(after.entity(panel).parent() == behaviour.handle);
        const float speed = property_float(behaviour.record, "open_speed");
        VOXEL_CHECK(behaviour.instances.front() == first.id
                        ? approx(speed, 1.5F)
                        : approx(speed, 0.8F));
    }
    VOXEL_CHECK(realized_entity(again, first_path, handle_id).valid());
    VOXEL_CHECK(realized_entity(again, second_path, handle_id) !=
                realized_entity(again, first_path, handle_id));

    EntityDocument missing;
    PrefabInstanceRecord absent{};
    absent.id = generate_guid();
    absent.name = "Gone";
    absent.prefab = AssetReference{generate_guid(), "prefabs/gone.prefab"};
    missing.instances.push_back(absent);
    const std::size_t before = scene.entities().size();
    VOXEL_CHECK(throws<std::runtime_error>(
        [&] { static_cast<void>(realize_document(input, missing, config)); }));
    VOXEL_CHECK(scene.entities().size() == before);
}

} // namespace voxel::test
