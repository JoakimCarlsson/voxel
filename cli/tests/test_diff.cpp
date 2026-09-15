#include "ops/process.hpp"
#include "tests/check.hpp"
#include "tests/project_fixture.hpp"

#include <fstream>
#include <voxel/document_file.hpp>

namespace voxel::cli::test {
namespace {

[[nodiscard]] const Value* change_named(const Value& table,
                                        const std::string& kind) {
    for (const Value& row : table.items()) {
        const Value* found = row.find("change");
        if (found != nullptr && found->as_text() == kind) {
            return &row;
        }
    }
    return nullptr;
}

} // namespace

void test_document_diff() {
    const TempProject project;
    const std::string light =
        "scenes/main.scene#" + to_string(project.sample().light);
    const std::string child =
        "scenes/main.scene#" + to_string(project.sample().child);

    SceneAsset copy = load_scene(project.scene_path());
    save_scene(copy, project.root() / "scenes" / "before.scene");

    VOXEL_CHECK(
        project.run({"entity", "rename", child, "Renamed"}).result.ok());
    VOXEL_CHECK(
        project.run({"component", "set", light, "voxel.point_light.range=9"})
            .result.ok());
    VOXEL_CHECK(
        project
            .run({"entity", "create", "scenes/main.scene", "--name", "Extra"})
            .result.ok());

    const Execution diff =
        project.run({"diff", "scenes/before.scene", "scenes/main.scene"});
    VOXEL_CHECK(diff.result.ok());
    VOXEL_CHECK(diff.result.shape == Shape::Rows);
    VOXEL_CHECK(change_named(diff.result.value, "renamed") != nullptr);
    VOXEL_CHECK(change_named(diff.result.value, "added") != nullptr);
    const Value* property = change_named(diff.result.value, "property");
    VOXEL_CHECK(property != nullptr);
    if (property != nullptr) {
        VOXEL_CHECK(contains(text_at(*property, "detail"), "Range"));
        VOXEL_CHECK(text_at(*property, "after") == "9.0");
    }

    const Execution reversed =
        project.run({"diff", "scenes/main.scene", "scenes/before.scene"});
    VOXEL_CHECK(reversed.result.ok());
    VOXEL_CHECK(change_named(reversed.result.value, "removed") != nullptr);

    const Execution same =
        project.run({"diff", "scenes/main.scene", "scenes/main.scene"});
    VOXEL_CHECK(same.result.ok());
    VOXEL_CHECK(same.result.value.items().empty());

    const Execution missing =
        project.run({"diff", "scenes/nothing.scene", "scenes/main.scene"});
    VOXEL_CHECK(!missing.result.ok());
    VOXEL_CHECK(missing.result.error_key() == "no_such_document");
}

void test_revision_diff() {
    const TempProject project;
    if (!run_git(project.root(), {"init"}).ok()) {
        const Execution without = project.run({"status"});
        VOXEL_CHECK(!without.result.ok());
        VOXEL_CHECK(without.result.error_key() == "no_git");
        return;
    }
    static_cast<void>(
        run_git(project.root(), {"config", "user.email", "test@example.com"}));
    static_cast<void>(run_git(project.root(), {"config", "user.name", "Test"}));
    VOXEL_CHECK(run_git(project.root(), {"add", "-A"}).ok());
    VOXEL_CHECK(
        run_git(project.root(), {"commit", "-m", "first", "--no-gpg-sign"})
            .ok());

    const std::string child =
        "scenes/main.scene#" + to_string(project.sample().child);
    VOXEL_CHECK(
        project.run({"entity", "rename", child, "Renamed"}).result.ok());

    const Execution diff = project.run({"diff", "scenes/main.scene"});
    VOXEL_CHECK(diff.result.ok());
    VOXEL_CHECK(change_named(diff.result.value, "renamed") != nullptr);

    const Execution status = project.run({"status"});
    VOXEL_CHECK(status.result.ok());
    VOXEL_CHECK(change_named(status.result.value, "renamed") != nullptr);
    for (const Value& row : status.result.value.items()) {
        if (text_at(row, "path") == "scenes/main.scene") {
            VOXEL_CHECK(text_at(row, "meta") == "paired");
        }
    }

    const Execution conflicts = project.run({"conflicts"});
    VOXEL_CHECK(conflicts.result.ok());
    VOXEL_CHECK(conflicts.result.value.items().empty());

    const Execution unknown =
        project.run({"diff", "scenes/main.scene", "--revision", "nothing"});
    VOXEL_CHECK(!unknown.result.ok());
    VOXEL_CHECK(unknown.result.error_key() == "revision_unreadable");
}

void test_launch_failures() {
    const TempProject project;

    const Execution game = project.run({"run"});
    VOXEL_CHECK(!game.result.ok());
    VOXEL_CHECK(game.result.error_key() == "no_game_executable");
    VOXEL_CHECK(game.result.code() == ExitCode::Operation);

    const Execution exported = project.run({"schema", "export"});
    VOXEL_CHECK(!exported.result.ok());
    VOXEL_CHECK(exported.result.error_key() == "no_game_executable");

    const Execution shown = project.run({"schema", "show"});
    VOXEL_CHECK(!shown.result.ok());
    VOXEL_CHECK(shown.result.error_key() == "no_schema");

    const Execution compared = project.run({"schema", "diff"});
    VOXEL_CHECK(!compared.result.ok());
    VOXEL_CHECK(compared.result.error_key() == "schema_stale");

    const Execution tested = project.run({"test"});
    VOXEL_CHECK(!tested.result.ok());
    VOXEL_CHECK(tested.result.error_key() == "not_built");

    const Execution built = project.run({"project", "build"});
    VOXEL_CHECK(!built.result.ok());
    VOXEL_CHECK(built.result.error_key() == "no_cmake_project");

    const Execution planned = project.run({"run", "--dry-run"});
    VOXEL_CHECK(!planned.result.ok());
}

void test_sessions() {
    const TempProject project;

    const Execution listed = project.run({"session", "list"});
    VOXEL_CHECK(listed.result.ok());
    VOXEL_CHECK(listed.result.value.items().empty());

    const Execution status = project.run({"session", "status"});
    VOXEL_CHECK(status.result.ok());
    VOXEL_CHECK(number_at(status.result.value, "sessions") == 0);

    const Execution attached = project.run({"session", "attach"});
    VOXEL_CHECK(!attached.result.ok());
    VOXEL_CHECK(attached.result.code() == ExitCode::NoSession);
    VOXEL_CHECK(attached.result.error_key() == "no_session");

    const Execution undone = project.run({"undo"});
    VOXEL_CHECK(!undone.result.ok());
    VOXEL_CHECK(undone.result.code() == ExitCode::NoSession);

    const Execution forwarded =
        project.run({"entity", "rename",
                     "scenes/main.scene#" + to_string(project.sample().child),
                     "Nope", "--attach"});
    VOXEL_CHECK(!forwarded.result.ok());
    VOXEL_CHECK(forwarded.result.code() == ExitCode::NoSession);
}

} // namespace voxel::cli::test
