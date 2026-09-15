#include "document/document.hpp"
#include "document/document_edit.hpp"
#include "preview/preview.hpp"
#include "tests/check.hpp"
#include "tests/document_fixtures.hpp"

#include <array>
#include <filesystem>
#include <memory>
#include <system_error>
#include <utility>
#include <vector>
#include <voxel/document_file.hpp>
#include <voxel/scene.hpp>

namespace voxel::editor::test {
namespace {

[[nodiscard]] std::filesystem::path scratch(const char* name) {
    std::error_code failed;
    const std::filesystem::path directory =
        std::filesystem::temp_directory_path(failed) / "voxel_editor_tests";
    std::filesystem::create_directories(directory, failed);
    return directory / name;
}

[[nodiscard]] EntityRecord with_component(const EntityRecord& entity,
                                          std::string_view type) {
    const ComponentEdit edit =
        added_component(entity, *registry().find(type), registry());
    return edit.ok() ? edit.entity : entity;
}

} // namespace

void test_workflow() {
    AssetLibrary assets{std::filesystem::current_path()};
    Scene scene;
    Preview preview{assets, registry()};

    SceneAsset asset;
    EntityRecord lamp =
        with_component(make_entity("Lamp"), component_keys::point_light);
    EntityRecord eye =
        with_component(make_entity("Eye"), component_keys::camera);
    eye.parent = lamp.id;
    const Guid lamp_id = lamp.id;
    const Guid eye_id = eye.id;
    asset.content.entities.push_back(std::move(lamp));
    asset.content.entities.push_back(std::move(eye));

    Document document = Document::scene({}, std::move(asset));
    preview.rebuild(scene, document);
    VOXEL_CHECK(preview.error().empty());
    VOXEL_CHECK(preview.built());

    const EntityHandle lamp_entity = preview.entity_for(lamp_id);
    const EntityHandle eye_entity = preview.entity_for(eye_id);
    VOXEL_CHECK(lamp_entity.valid() && eye_entity.valid());
    VOXEL_CHECK(preview.node_for(lamp_entity) == lamp_id);
    VOXEL_CHECK(scene.find_point_light(lamp_entity).valid());
    VOXEL_CHECK(scene.find_camera(eye_entity).valid());
    VOXEL_CHECK(scene.entity(eye_entity).parent() == lamp_entity);

    EntityRecord edited = *find_entity(document.content(), lamp_id);
    ComponentRecord& light = edited.components.front();
    light.set("range", make_float(12.5F));
    light.set("color", make_color(Color{0.25F, 0.5F, 0.75F}));
    document.apply(std::make_unique<SetEntityCommand>(
        *find_entity(document.content(), lamp_id), edited, "Light",
        DocumentChange::Node));
    preview.sync_node(scene, document, lamp_id);
    VOXEL_CHECK(approx(
        scene.point_light(scene.find_point_light(lamp_entity)).range(), 12.5F));

    EntityRecord moved = *find_entity(document.content(), lamp_id);
    moved.transform.origin = Vec3{3.0F, 0.0F, 0.0F};
    document.preview_entity(lamp_id, moved);
    preview.sync_node(scene, document, lamp_id);
    scene.resolve_transforms();
    VOXEL_CHECK(approx(scene.entity_global_transform(eye_entity).origin,
                       Vec3{3.0F, 0.0F, 0.0F}));

    DocumentState duplicated = document.state();
    const std::array<Guid, 1> roots{lamp_id};
    const EntityDocument fragment = extracted_nodes(document.content(), roots);
    const std::vector<Guid> copies =
        inserted_document(duplicated.content, fragment, Guid{});
    document.apply(std::make_unique<ReplaceStateCommand>(std::move(duplicated),
                                                         "Duplicate"));
    VOXEL_CHECK(copies.size() == 1);
    VOXEL_CHECK(document.content().entities.size() == 4);
    VOXEL_CHECK(copies.front() != lamp_id);

    preview.rebuild(scene, document);
    VOXEL_CHECK(preview.error().empty());
    VOXEL_CHECK(preview.entity_for(copies.front()).valid());
    VOXEL_CHECK(preview.entity_for(copies.front()) !=
                preview.entity_for(lamp_id));

    DocumentState reparented = document.state();
    set_node_parent(reparented.content, eye_id, Guid{}, true);
    document.apply(std::make_unique<ReplaceStateCommand>(std::move(reparented),
                                                         "Reparent", eye_id));
    VOXEL_CHECK(!node_parent(document.content(), eye_id).valid());
    VOXEL_CHECK(approx(node_transform(document.content(), eye_id).origin,
                       Vec3{3.0F, 0.0F, 0.0F}));

    document.undo();
    VOXEL_CHECK(node_parent(document.content(), eye_id) == lamp_id);
    document.redo();
    VOXEL_CHECK(!node_parent(document.content(), eye_id).valid());

    document.selection().set(copies.front());
    DocumentState removed = document.state();
    const std::array<Guid, 1> doomed{copies.front()};
    removed.content = removed_nodes(removed.content, doomed);
    document.apply(
        std::make_unique<ReplaceStateCommand>(std::move(removed), "Delete"));
    VOXEL_CHECK(document.selection().empty());
    VOXEL_CHECK(!has_node(document.content(), copies.front()));

    const std::filesystem::path path = scratch("workflow.scene");
    std::error_code failed;
    std::filesystem::remove(path, failed);
    std::filesystem::remove(asset_meta_path(path), failed);
    const Guid id = save_scene(document.as_scene(), path);
    document.set_asset(id);
    document.mark_saved();
    VOXEL_CHECK(!document.modified());

    const Document reopened = Document::scene(path, load_scene(path));
    VOXEL_CHECK(reopened.asset() == id);
    VOXEL_CHECK(reopened.content() == document.content());
    VOXEL_CHECK(reopened.settings() == document.settings());

    preview.clear(scene);
    VOXEL_CHECK(!preview.built());
    VOXEL_CHECK(scene.entities().empty());
}

} // namespace voxel::editor::test
