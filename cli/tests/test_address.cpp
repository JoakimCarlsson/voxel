#include "command/address.hpp"
#include "tests/check.hpp"

namespace voxel::cli::test {

void test_address() {
    const Guid entity = generate_guid();
    const Guid instance = generate_guid();

    Address parsed;
    VOXEL_CHECK(parse_address("Levels/arena.scene", parsed));
    VOXEL_CHECK(parsed.document == "Levels/arena.scene");
    VOXEL_CHECK(!parsed.entity.valid());
    VOXEL_CHECK(!parsed.instance.valid());

    const std::string with_entity = "Levels/arena.scene#" + to_string(entity);
    VOXEL_CHECK(parse_address(with_entity, parsed));
    VOXEL_CHECK(parsed.document == "Levels/arena.scene");
    VOXEL_CHECK(parsed.entity == entity);
    VOXEL_CHECK(!parsed.instance.valid());

    const std::string with_instance = with_entity + "@" + to_string(instance);
    VOXEL_CHECK(parse_address(with_instance, parsed));
    VOXEL_CHECK(parsed.document == "Levels/arena.scene");
    VOXEL_CHECK(parsed.entity == entity);
    VOXEL_CHECK(parsed.instance == instance);

    const Guid asset = generate_guid();
    VOXEL_CHECK(
        parse_address(to_string(asset) + "#" + to_string(entity), parsed));
    VOXEL_CHECK(parsed.document == to_string(asset));
    VOXEL_CHECK(parsed.entity == entity);

    VOXEL_CHECK(parse_address(to_string(entity), parsed));
    VOXEL_CHECK(parsed.document.empty());
    VOXEL_CHECK(parsed.entity == entity);

    VOXEL_CHECK(!parse_address("", parsed));
    VOXEL_CHECK(!parse_address("Levels/arena.scene#not-a-guid", parsed));
    VOXEL_CHECK(!parse_address(
        "Levels/arena.scene#" + to_string(entity) + "@nope", parsed));

    VOXEL_CHECK(format_address("Levels/arena.scene", entity) == with_entity);
    VOXEL_CHECK(format_address("Levels/arena.scene", entity, instance) ==
                with_instance);
    VOXEL_CHECK(format_address("Levels/arena.scene", {}) ==
                "Levels/arena.scene");
}

} // namespace voxel::cli::test
