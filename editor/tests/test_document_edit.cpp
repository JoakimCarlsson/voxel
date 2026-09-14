#include "document/document_edit.hpp"
#include "tests/check.hpp"
#include "tests/document_fixtures.hpp"

#include <array>
#include <chrono>
#include <filesystem>
#include <fstream>
#include <string>
#include <system_error>
#include <utility>
#include <vector>

namespace voxel::editor::test {

void test_document_edit() {
    ComponentRegistry& types = registry();
    AssetLibrary assets{std::filesystem::current_path()};

    EntityRecord crate = make_entity("Crate");
    const ComponentEdit with_body =
        added_component(crate, *types.find(component_keys::voxel_body), types);
    VOXEL_CHECK(with_body.ok());
    VOXEL_CHECK(with_body.entity.components.size() == 2);
    VOXEL_CHECK(with_body.entity.find_component(component_keys::voxel_model) !=
                nullptr);
    VOXEL_CHECK(with_body.entity.find_component(component_keys::voxel_body) !=
                nullptr);
    VOXEL_CHECK(with_body.changed.size() == 2);

    const ComponentEdit again = added_component(
        with_body.entity, *types.find(component_keys::voxel_body), types);
    VOXEL_CHECK(!again.ok());

    EntityRecord lit = make_entity("Lit");
    const ComponentEdit point =
        added_component(lit, *types.find(component_keys::point_light), types);
    VOXEL_CHECK(point.ok());
    const ComponentEdit spot = added_component(
        point.entity, *types.find(component_keys::spot_light), types);
    VOXEL_CHECK(!spot.ok());

    const Guid model_id =
        with_body.entity.find_component(component_keys::voxel_model)->id;
    const ComponentEdit blocked =
        removed_component(with_body.entity, model_id, types, false);
    VOXEL_CHECK(!blocked.ok());
    VOXEL_CHECK(blocked.error.find(component_keys::voxel_body) !=
                std::string::npos);

    const ComponentEdit closure =
        removed_component(with_body.entity, model_id, types, true);
    VOXEL_CHECK(closure.ok());
    VOXEL_CHECK(closure.entity.components.empty());
    VOXEL_CHECK(closure.changed.size() == 2);

    const Guid body_id =
        with_body.entity.find_component(component_keys::voxel_body)->id;
    const ComponentEdit leaf =
        removed_component(with_body.entity, body_id, types, false);
    VOXEL_CHECK(leaf.ok());
    VOXEL_CHECK(leaf.entity.components.size() == 1);

    VOXEL_CHECK(
        !removed_component(with_body.entity, generate_guid(), types, false)
             .ok());

    const AssetReference reference{generate_guid(), "crates/wooden.vox"};
    const EntityRecord placed = vox_entity(types, "Wooden", reference);
    VOXEL_CHECK(placed.name == "Wooden");
    const ComponentRecord* model =
        placed.find_component(component_keys::voxel_model);
    VOXEL_CHECK(model != nullptr);
    VOXEL_CHECK(property_asset(*model, "asset") == reference);

    const PrefabInstanceRecord instance =
        prefab_instance("Door", AssetReference{generate_guid(), "d.prefab"});
    VOXEL_CHECK(instance.id.valid());
    VOXEL_CHECK(instance.name == "Door");

    EntityDocument document;
    document.entities.push_back(placed);
    document.entities.push_back(make_entity("Empty"));
    const Aabb marker =
        node_local_bounds(types, assets, document, document.entities[1].id);
    VOXEL_CHECK(approx(marker.max, Vec3{0.1F, 0.1F, 0.1F}));

    Transform moved{};
    moved.origin = Vec3{0.0F, 4.0F, 0.0F};
    document.entities[1].transform = moved;
    const Aabb subtree = node_subtree_local_bounds(types, assets, document,
                                                   document.entities[1].id);
    VOXEL_CHECK(approx(subtree.max, Vec3{0.1F, 0.1F, 0.1F}));

    VOXEL_CHECK(
        approx(node_pivot(types, assets, document, document.entities[1].id),
               Vec3{0.0F, 4.0F, 0.0F}));

    EntityDocument source;
    EntityRecord door = make_entity("Door");
    ComponentRecord light =
        make_component(*types.find(component_keys::point_light));
    const Guid light_id = light.id;
    door.components.push_back(std::move(light));
    const Guid door_id = door.id;
    source.entities.push_back(std::move(door));

    PrefabInstanceRecord overridden =
        prefab_instance("Door", AssetReference{generate_guid(), "d.prefab"});
    overridden.overrides.push_back(
        PropertyOverride{door_id, light_id, "range", make_float(9.0F)});
    VOXEL_CHECK(orphaned_overrides(overridden, source, types).empty());

    overridden.overrides.push_back(
        PropertyOverride{door_id, light_id, "gone", make_float(1.0F)});
    overridden.overrides.push_back(
        PropertyOverride{door_id, generate_guid(), "range", make_float(1.0F)});
    overridden.overrides.push_back(
        PropertyOverride{generate_guid(), light_id, "range", make_float(1.0F)});
    overridden.overrides.push_back(
        PropertyOverride{door_id, light_id, "shadow", make_float(1.0F)});
    const std::vector<OverrideDiagnostic> orphans =
        orphaned_overrides(overridden, source, types);
    VOXEL_CHECK(orphans.size() == 4);
    for (const OverrideDiagnostic& orphan : orphans) {
        VOXEL_CHECK(!orphan.message.empty());
    }

    std::error_code failed;
    const std::filesystem::path scratch =
        std::filesystem::temp_directory_path(failed) / "voxel_editor_tests";
    std::filesystem::create_directories(scratch, failed);
    const std::filesystem::path file = scratch / "watched.scene";
    {
        std::ofstream stream{file, std::ios::binary | std::ios::trunc};
        stream << "first";
    }
    const std::filesystem::file_time_type opened =
        std::filesystem::last_write_time(file, failed);
    VOXEL_CHECK(!changed_on_disk(file, opened));
    VOXEL_CHECK(!changed_on_disk({}, opened));
    VOXEL_CHECK(!changed_on_disk(scratch / "absent.scene", opened));
    std::filesystem::last_write_time(file, opened + std::chrono::seconds{5},
                                     failed);
    VOXEL_CHECK(changed_on_disk(file, opened));
}

} // namespace voxel::editor::test
