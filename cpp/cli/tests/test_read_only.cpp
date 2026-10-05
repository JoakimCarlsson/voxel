#include "tests/check.hpp"
#include "tests/project_fixture.hpp"

namespace voxel::cli::test {
namespace {

[[nodiscard]] const Value* find_row(const Value& table, std::string_view key,
                                    const std::string& wanted) {
    for (const Value& row : table.items()) {
        const Value* found = row.find(key);
        if (found != nullptr && found->as_text() == wanted) {
            return &row;
        }
    }
    return nullptr;
}

} // namespace

void test_project_info() {
    const TempProject project;
    const Execution info = project.run({"project", "info"});
    VOXEL_CHECK(info.result.ok());
    VOXEL_CHECK(text_at(info.result.value, "name") == "Sample");
    VOXEL_CHECK(text_at(info.result.value, "startup_scene") ==
                "scenes/main.scene");
    VOXEL_CHECK(number_at(info.result.value, "component_types") > 0);

    const TempDirectory bare{"bare"};
    const Execution nowhere = execute(
        std::vector<std::string>{"project", "info"}, bare.path(), false);
    VOXEL_CHECK(!nowhere.result.ok());
    VOXEL_CHECK(nowhere.result.code() == ExitCode::NoProject);
    VOXEL_CHECK(nowhere.result.error_key() == "no_project");
}

void test_scene_reads() {
    const TempProject project;
    const Execution as_tree =
        project.run({"scene", "tree", "scenes/main.scene"});
    VOXEL_CHECK(as_tree.result.ok());
    VOXEL_CHECK(as_tree.result.shape == Shape::Tree);
    VOXEL_CHECK(as_tree.result.value.items().size() == 1);
    const Value& root = as_tree.result.value.items()[0];
    VOXEL_CHECK(text_at(root, "label") == "Root");
    VOXEL_CHECK(count_at(root, "children") == 2);
    VOXEL_CHECK(contains(text_at(root, "address"), "scenes/main.scene#"));

    const std::string light_address =
        "scenes/main.scene#" + to_string(project.sample().light);
    const Execution shown = project.run({"scene", "show", light_address});
    VOXEL_CHECK(shown.result.ok());
    VOXEL_CHECK(text_at(shown.result.value, "name") == "Key light");
    VOXEL_CHECK(count_at(shown.result.value, "components") == 1);
    const Value& components = at(shown.result.value, "components");
    if (components.items().size() == 1) {
        VOXEL_CHECK(text_at(components.items()[0], "type") ==
                    "voxel.point_light");
    }

    const Execution document =
        project.run({"scene", "show", "scenes/main.scene"});
    VOXEL_CHECK(document.result.ok());
    VOXEL_CHECK(number_at(document.result.value, "entities") == 3);
    VOXEL_CHECK(text_at(document.result.value, "kind") == "scene");

    const Execution missing =
        project.run({"scene", "tree", "scenes/nothing.scene"});
    VOXEL_CHECK(!missing.result.ok());
    VOXEL_CHECK(missing.result.error_key() == "no_such_document");

    const Execution not_a_document =
        project.run({"scene", "tree", "project.voxel"});
    VOXEL_CHECK(!not_a_document.result.ok());
    VOXEL_CHECK(not_a_document.result.error_key() == "not_a_document");

    const Execution bad =
        project.run({"scene", "show", "scenes/main.scene#nonsense"});
    VOXEL_CHECK(!bad.result.ok());
    VOXEL_CHECK(bad.result.error_key() == "bad_address");

    const Execution unknown_node = project.run(
        {"scene", "show", "scenes/main.scene#" + to_string(generate_guid())});
    VOXEL_CHECK(!unknown_node.result.ok());
    VOXEL_CHECK(unknown_node.result.error_key() == "unknown_entity");

    const Execution validated =
        project.run({"scene", "validate", "scenes/main.scene"});
    VOXEL_CHECK(validated.result.ok());
    VOXEL_CHECK(validated.result.value.items().empty());
}

void test_registry_reads() {
    const TempProject project;
    const Execution types = project.run({"component", "types"});
    VOXEL_CHECK(types.result.ok());
    VOXEL_CHECK(types.result.shape == Shape::Rows);
    const Value* light =
        find_row(types.result.value, "key", "voxel.point_light");
    VOXEL_CHECK(light != nullptr);
    if (light == nullptr) {
        return;
    }
    VOXEL_CHECK(text_at(*light, "source") == "engine");
    const Value& properties = at(*light, "properties");
    VOXEL_CHECK(!properties.items().empty());
    bool has_range = false;
    for (const Value& property : properties.items()) {
        if (text_at(property, "key") == "range") {
            has_range = true;
            VOXEL_CHECK(text_at(property, "type") == "float");
            VOXEL_CHECK(property.find("maximum") != nullptr);
        }
    }
    VOXEL_CHECK(has_range);

    const Execution filtered =
        project.run({"component", "types", "--source", "game"});
    VOXEL_CHECK(filtered.result.ok());
    VOXEL_CHECK(filtered.result.value.items().empty());

    const std::string light_address =
        "scenes/main.scene#" + to_string(project.sample().light);
    const Execution listed = project.run({"component", "list", light_address});
    VOXEL_CHECK(listed.result.ok());
    VOXEL_CHECK(listed.result.value.items().size() == 1);
}

void test_asset_reads() {
    const TempProject project;
    const Execution listed = project.run({"asset", "list"});
    VOXEL_CHECK(listed.result.ok());
    VOXEL_CHECK(find_row(listed.result.value, "path", "scenes/main.scene") !=
                nullptr);

    const Execution found = project.run({"asset", "find", "main"});
    VOXEL_CHECK(found.result.ok());
    VOXEL_CHECK(found.result.value.items().size() == 1);

    const Execution nothing = project.run({"asset", "find", "zzz"});
    VOXEL_CHECK(nothing.result.ok());
    VOXEL_CHECK(nothing.result.value.items().empty());

    const Execution shown = project.run({"asset", "show", "scenes/main.scene"});
    VOXEL_CHECK(shown.result.ok());
    VOXEL_CHECK(flag_at(shown.result.value, "has_meta"));
    VOXEL_CHECK(text_at(shown.result.value, "kind") == "scene");

    const std::string identity = text_at(shown.result.value, "asset");
    const Execution by_guid = project.run({"asset", "show", identity});
    VOXEL_CHECK(by_guid.result.ok());
    VOXEL_CHECK(text_at(by_guid.result.value, "path") == "scenes/main.scene");

    const Execution unknown = project.run({"asset", "show", "nope.vox"});
    VOXEL_CHECK(!unknown.result.ok());
    VOXEL_CHECK(unknown.result.error_key() == "unknown_asset");
}

void test_project_validate() {
    const TempProject project;
    const Execution validated = project.run({"validate"});
    VOXEL_CHECK(validated.result.ok());

    const Execution doctored = project.run({"doctor"});
    VOXEL_CHECK(find_row(doctored.result.value, "check", "project") != nullptr);
    const Value* identities =
        find_row(doctored.result.value, "check", "asset identities");
    VOXEL_CHECK(identities != nullptr && text_at(*identities, "state") == "ok");
}

} // namespace voxel::cli::test
