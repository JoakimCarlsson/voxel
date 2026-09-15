#include "app/authoring.hpp"
#include "tests/check.hpp"
#include "tests/document_fixtures.hpp"

#include <algorithm>
#include <array>
#include <chrono>
#include <cstddef>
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

void test_hierarchy_operations() {
    ComponentRegistry& types = registry();

    // The Create menu is generated from the registry, so a game's own
    // components reach it without the editor naming them.
    const std::vector<CreateEntry> entries = create_entries(types);
    VOXEL_CHECK(!entries.empty());
    VOXEL_CHECK(std::ranges::none_of(
        entries, [](const CreateEntry& entry) { return entry.type.empty(); }));
    VOXEL_CHECK(std::ranges::any_of(entries, [](const CreateEntry& entry) {
        return entry.type == component_keys::point_light &&
               entry.category == "Light";
    }));
    VOXEL_CHECK(std::ranges::any_of(entries, [](const CreateEntry& entry) {
        return entry.type == component_keys::camera && entry.category.empty();
    }));

    Document document = scene_document();
    const Guid root = child_nodes(document.content(), Guid{}).front().id;

    // Creating with a type attaches the component and names the node after it.
    std::string error;
    const Guid light = create_entity(
        document, types,
        EntityRequest{root, std::string{component_keys::point_light}, {}},
        error);
    VOXEL_CHECK(light.valid());
    VOXEL_CHECK(error.empty());
    VOXEL_CHECK(node_parent(document.content(), light) == root);
    VOXEL_CHECK(node_name(document.content(), light) == "Point Light");
    VOXEL_CHECK(find_entity(document.content(), light)
                    ->find_component(component_keys::point_light) != nullptr);

    // A type that pulls in a prerequisite creates both components at once.
    const Guid body = create_entity(
        document, types,
        EntityRequest{{}, std::string{component_keys::voxel_body}, {}}, error);
    VOXEL_CHECK(body.valid());
    VOXEL_CHECK(find_entity(document.content(), body)->components.size() == 2);

    // An unknown type is refused rather than creating a nameless entity.
    const Guid missing =
        create_entity(document, types, EntityRequest{{}, "no.such", {}}, error);
    VOXEL_CHECK(!missing.valid());
    VOXEL_CHECK(!error.empty());

    // Grouping reparents the selection under a new empty placed where the
    // first of them stood.
    const std::size_t before = node_sibling_index(document.content(), body);
    const std::array<Guid, 1> one{body};
    const Guid group = create_empty_parent(document, one);
    VOXEL_CHECK(group.valid());
    VOXEL_CHECK(node_parent(document.content(), body) == group);
    VOXEL_CHECK(node_sibling_index(document.content(), group) == before);

    // Nodes at different levels cannot be grouped together.
    const std::array<Guid, 2> mixed{light, group};
    VOXEL_CHECK(!create_empty_parent(document, mixed).valid());

    // Moving to root appends, and moving to index 0 puts the node first.
    const std::array<Guid, 1> moved{light};
    move_nodes(document, moved, Guid{}, 0);
    VOXEL_CHECK(node_parent(document.content(), light) == Guid{});
    VOXEL_CHECK(node_sibling_index(document.content(), light) == 0);
    VOXEL_CHECK(document.history().can_undo());

    // Reordering a node within its own level accounts for the slot it vacates.
    const std::size_t count = sibling_count(document.content(), Guid{});
    move_nodes(document, moved, Guid{}, count);
    VOXEL_CHECK(node_sibling_index(document.content(), light) == count - 1);

    // Dropping a node onto its own descendant is refused.
    const std::array<Guid, 1> ancestor{group};
    move_nodes(document, ancestor, body, 0);
    VOXEL_CHECK(node_parent(document.content(), group) == Guid{});

    // Deactivating is one undo entry over the whole selection.
    const std::array<Guid, 2> both{light, group};
    set_nodes_active(document, both, false);
    VOXEL_CHECK(!node_active(document.content(), light));
    VOXEL_CHECK(!node_active(document.content(), group));
    document.undo();
    VOXEL_CHECK(node_active(document.content(), light));
}

void test_component_operations() {
    ComponentRegistry& types = registry();
    Document document = scene_document();
    const Guid node = child_nodes(document.content(), Guid{}).front().id;

    const auto components = [&document, node] {
        return find_entity(document.content(), node)->components;
    };

    std::string error;
    VOXEL_CHECK(create_entity(document, types, EntityRequest{}, error).valid());
    document.selection().set(node);

    const ComponentEdit with_camera =
        added_component(*find_entity(document.content(), node),
                        *types.find(component_keys::camera), types);
    VOXEL_CHECK(with_camera.ok());
    document.apply(std::make_unique<SetEntityCommand>(
        *find_entity(document.content(), node), with_camera.entity,
        "Add Component", DocumentChange::Structure));
    const ComponentEdit with_light =
        added_component(*find_entity(document.content(), node),
                        *types.find(component_keys::point_light), types);
    VOXEL_CHECK(with_light.ok());
    document.apply(std::make_unique<SetEntityCommand>(
        *find_entity(document.content(), node), with_light.entity,
        "Add Component", DocumentChange::Structure));

    VOXEL_CHECK(components().size() == 2);
    const Guid camera = components()[0].id;
    const Guid light = components()[1].id;

    // The enabled flag is real data, and toggling it is one undo entry.
    VOXEL_CHECK(components()[0].enabled);
    set_component_enabled(document, ComponentTarget{node, camera}, false);
    VOXEL_CHECK(!components()[0].enabled);
    document.undo();
    VOXEL_CHECK(components()[0].enabled);

    // Reset restores the descriptor defaults but keeps the component's id.
    EntityRecord edited = *find_entity(document.content(), node);
    edited.components[0].set("fov_degrees", make_float(12.0F));
    document.apply(std::make_unique<SetEntityCommand>(
        *find_entity(document.content(), node), edited, "Edit",
        DocumentChange::Structure));
    VOXEL_CHECK(property_float(components()[0], "fov_degrees") == 12.0F);
    reset_component(document, types, ComponentTarget{node, camera});
    VOXEL_CHECK(property_float(components()[0], "fov_degrees") == 75.0F);
    VOXEL_CHECK(components()[0].id == camera);

    // Move Down and Move Up reorder within the entity.
    move_component(document, ComponentTarget{node, camera}, 1);
    VOXEL_CHECK(components()[0].id == light);
    VOXEL_CHECK(components()[1].id == camera);
    move_component(document, ComponentTarget{node, camera}, -1);
    VOXEL_CHECK(components()[0].id == camera);

    // Moving past either end clamps rather than dropping the component.
    move_component(document, ComponentTarget{node, camera}, -5);
    VOXEL_CHECK(components().size() == 2);
    VOXEL_CHECK(components()[0].id == camera);
    move_component(document, ComponentTarget{node, camera}, 9);
    VOXEL_CHECK(components().size() == 2);
    VOXEL_CHECK(components()[1].id == camera);
    move_component(document, ComponentTarget{node, camera}, -1);

    // Pasting values needs a matching type, and refuses rather than corrupts.
    ComponentRecord source = components()[0];
    source.set("fov_degrees", make_float(30.0F));
    VOXEL_CHECK(paste_component_values(document, ComponentTarget{node, camera},
                                       source, error));
    VOXEL_CHECK(property_float(components()[0], "fov_degrees") == 30.0F);

    error.clear();
    VOXEL_CHECK(!paste_component_values(document, ComponentTarget{node, light},
                                        source, error));
    VOXEL_CHECK(!error.empty());
    VOXEL_CHECK(property_float(components()[1], "energy") == 1.0F);
}

} // namespace voxel::editor::test
