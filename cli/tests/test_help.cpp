#include "command/dispatch.hpp"
#include "tests/check.hpp"

#include <filesystem>

namespace voxel::cli::test {
namespace {

[[nodiscard]] Execution run(std::vector<std::string> arguments) {
    return execute(arguments, std::filesystem::current_path(), false);
}

[[nodiscard]] const Value* row_named(const Value& table,
                                     std::string_view name) {
    for (const Value& row : table.items()) {
        const Value* found = row.find("command");
        if (found != nullptr && found->as_text() == name) {
            return &row;
        }
    }
    return nullptr;
}

} // namespace

void test_help() {
    const Execution all = run({"help"});
    VOXEL_CHECK(all.result.ok());
    VOXEL_CHECK(all.result.shape == Shape::Rows);
    VOXEL_CHECK(row_named(all.result.value, "scene tree") != nullptr);
    VOXEL_CHECK(row_named(all.result.value, "component types") != nullptr);
    VOXEL_CHECK(row_named(all.result.value, "validate") != nullptr);
    VOXEL_CHECK(row_named(all.result.value, "(global options)") != nullptr);

    const Value* globals = row_named(all.result.value, "(global options)");
    VOXEL_CHECK(globals != nullptr &&
                count_at(*globals, "options") == global_options().size());

    const std::string table = render(all.result, Format::Tsv);
    VOXEL_CHECK(contains(table, "command\tsummary\tmutating"));

    const Execution one = run({"help", "scene", "tree"});
    VOXEL_CHECK(one.result.ok());
    VOXEL_CHECK(one.result.shape == Shape::Fields);
    VOXEL_CHECK(text_at(one.result.value, "command") == "scene tree");
    const Value& arguments = at(one.result.value, "arguments");
    VOXEL_CHECK(arguments.items().size() == 1);
    if (arguments.items().size() == 1) {
        VOXEL_CHECK(text_at(arguments.items()[0], "type") == "address");
        VOXEL_CHECK(flag_at(arguments.items()[0], "required"));
    }

    const Execution family = run({"help", "asset"});
    VOXEL_CHECK(family.result.ok());
    VOXEL_CHECK(family.result.value.items().size() ==
                commands_for("asset").size());

    const Execution missing = run({"help", "nonsense"});
    VOXEL_CHECK(!missing.result.ok());
    VOXEL_CHECK(missing.result.code() == ExitCode::Usage);
    VOXEL_CHECK(missing.result.error_key() == "unknown_command");

    const Execution empty = run({});
    VOXEL_CHECK(empty.result.ok());
    VOXEL_CHECK(empty.result.shape == Shape::Rows);

    const Execution version = run({"--version"});
    VOXEL_CHECK(version.result.ok());
    VOXEL_CHECK(!text_at(version.result.value, "version").empty());

    const Execution flagged = run({"scene", "tree", "--help"});
    VOXEL_CHECK(flagged.result.ok());
    VOXEL_CHECK(text_at(flagged.result.value, "command") == "scene tree");
}

void test_usage_errors() {
    const Execution unknown = run({"nonsense"});
    VOXEL_CHECK(!unknown.result.ok());
    VOXEL_CHECK(unknown.result.code() == ExitCode::Usage);

    const Execution verbless = run({"scene"});
    VOXEL_CHECK(!verbless.result.ok());
    VOXEL_CHECK(verbless.result.code() == ExitCode::Usage);
    VOXEL_CHECK(contains(verbless.result.error_message(), "tree"));

    const Execution bad_option = run({"help", "--nonsense"});
    VOXEL_CHECK(!bad_option.result.ok());
    VOXEL_CHECK(bad_option.result.error_key() == "unknown_option");

    const Execution bad_format = run({"help", "--format", "yaml"});
    VOXEL_CHECK(!bad_format.result.ok());
    VOXEL_CHECK(bad_format.result.error_key() == "bad_option_value");

    const Execution no_value = run({"help", "--format"});
    VOXEL_CHECK(!no_value.result.ok());
    VOXEL_CHECK(no_value.result.error_key() == "missing_option_value");

    const Execution chosen = run({"help", "--format", "json"});
    VOXEL_CHECK(chosen.result.ok());
    VOXEL_CHECK(chosen.options.format == Format::Json);

    const Execution piped = run({"help"});
    VOXEL_CHECK(piped.options.format == Format::Tsv);
    const Execution terminal = execute(std::vector<std::string>{"help"},
                                       std::filesystem::current_path(), true);
    VOXEL_CHECK(terminal.options.format == Format::Human);
}

} // namespace voxel::cli::test
