#include "output/value.hpp"
#include "output/writer.hpp"
#include "tests/check.hpp"

#include <utility>

namespace voxel::cli::test {

void test_value() {
    Value object = Value::object();
    object.set("name", std::string{"Key light"});
    object.set("count", static_cast<std::int64_t>(3));
    object.set("range", 6.5);
    object.set("enabled", true);
    Value list = Value::array();
    list.push(Value::text("a"));
    list.push(Value::text("b"));
    object.set("tags", std::move(list));

    const std::string text = write_json(object);
    VOXEL_CHECK(contains(text, "\"name\":\"Key light\""));
    VOXEL_CHECK(contains(text, "\"count\":3"));
    VOXEL_CHECK(contains(text, "\"enabled\":true"));
    VOXEL_CHECK(contains(text, "\"tags\":[\"a\",\"b\"]"));

    const std::optional<Value> parsed = read_json(text);
    VOXEL_CHECK(parsed.has_value());
    if (!parsed.has_value()) {
        return;
    }
    VOXEL_CHECK(text_at(*parsed, "name") == "Key light");
    VOXEL_CHECK(number_at(*parsed, "count") == 3);
    VOXEL_CHECK(flag_at(*parsed, "enabled"));
    VOXEL_CHECK(count_at(*parsed, "tags") == 2);
    VOXEL_CHECK(write_json(*parsed) == text);

    VOXEL_CHECK(!read_json("{\"broken\":").has_value());
    VOXEL_CHECK(!read_json("").has_value());
    VOXEL_CHECK(read_json("  [1, 2, 3] ").has_value());

    Value escaped = Value::object();
    escaped.set("text", std::string{"tab\there\nline\"quote\""});
    const std::optional<Value> round = read_json(write_json(escaped));
    VOXEL_CHECK(round.has_value());
    if (round.has_value()) {
        VOXEL_CHECK(text_at(*round, "text") == "tab\there\nline\"quote\"");
    }

    Format format = Format::Human;
    VOXEL_CHECK(format_from_key("json", format) && format == Format::Json);
    VOXEL_CHECK(format_from_key("ndjson", format) && format == Format::Ndjson);
    VOXEL_CHECK(format_from_key("tsv", format) && format == Format::Tsv);
    VOXEL_CHECK(!format_from_key("yaml", format));
    VOXEL_CHECK(format == Format::Tsv);
    VOXEL_CHECK(format_key(Format::Human) == "human");
}

void test_writer_shapes() {
    Value table = Value::array();
    Value first = Value::object();
    first.set("path", std::string{"scenes/main.scene"});
    first.set("kind", std::string{"scene"});
    Value nested = Value::array();
    nested.push(Value::text("ignored"));
    first.set("children", std::move(nested));
    table.push(std::move(first));

    const OpResult result = rows(std::move(table));
    const std::string tsv = render(result, Format::Tsv);
    VOXEL_CHECK(contains(tsv, "path\tkind"));
    VOXEL_CHECK(!contains(tsv, "children"));
    VOXEL_CHECK(contains(tsv, "scenes/main.scene\tscene"));

    const std::string human = render(result, Format::Human);
    VOXEL_CHECK(contains(human, "scenes/main.scene"));

    const std::string json = render(result, Format::Json);
    VOXEL_CHECK(contains(json, "children"));

    Value nodes = Value::array();
    Value root = Value::object();
    root.set("label", std::string{"Root"});
    root.set("detail", std::string{""});
    Value children = Value::array();
    Value leaf = Value::object();
    leaf.set("label", std::string{"Child"});
    leaf.set("detail", std::string{"voxel.point_light"});
    children.push(std::move(leaf));
    root.set("children", std::move(children));
    nodes.push(std::move(root));

    const OpResult as_tree = tree(std::move(nodes));
    const std::string drawn = render(as_tree, Format::Human);
    VOXEL_CHECK(contains(drawn, "Root\n"));
    VOXEL_CHECK(contains(drawn, "  Child  voxel.point_light"));
    const std::string flat = render(as_tree, Format::Tsv);
    VOXEL_CHECK(contains(flat, "depth"));
    VOXEL_CHECK(contains(flat, "1\tChild"));

    const Failure problem{ExitCode::Validation, "property_out_of_range",
                          "range is 0 to 50", "Levels/arena.scene#3f2a1c",
                          "voxel.point_light.range"};
    const std::string json_error = render_failure(problem, Format::Json);
    VOXEL_CHECK(contains(json_error, "\"code\":5"));
    VOXEL_CHECK(contains(json_error, "\"error\":\"property_out_of_range\""));
    VOXEL_CHECK(
        contains(json_error, "\"address\":\"Levels/arena.scene#3f2a1c\""));
    VOXEL_CHECK(
        contains(json_error, "\"property\":\"voxel.point_light.range\""));
    const std::string human_error = render_failure(problem, Format::Human);
    VOXEL_CHECK(contains(human_error, "range is 0 to 50"));
}

} // namespace voxel::cli::test
