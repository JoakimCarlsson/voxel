#include "tests/check.hpp"

#include <stdexcept>
#include <string>
#include <vector>
#include <voxel/prefab_file.hpp>

namespace voxel::test {

namespace {

[[nodiscard]] Prefab build_lamppost() {
    Prefab prefab;

    PrefabNode root{};
    root.name = "lamppost";
    root.kind = PrefabNodeKind::Group;
    const std::int32_t group = prefab.add_node(std::move(root));

    PrefabNode post{};
    post.name = "post";
    post.parent = group;
    post.kind = PrefabNodeKind::Vox;
    post.vox.file = "vox/lamppost.vox";
    post.vox.object = "post";
    post.vox.body = PrefabBodyKind::Static;
    post.vox.anchor_below = 0;
    post.transform.origin = Vec3{0.1F, 0.0F, -0.2F};
    static_cast<void>(prefab.add_node(std::move(post)));

    PrefabNode head{};
    head.name = "head";
    head.parent = group;
    head.kind = PrefabNodeKind::Vox;
    head.vox.file = "vox/lamppost.vox";
    head.vox.object = "head";
    head.vox.body = PrefabBodyKind::Dynamic;
    head.transform.origin = Vec3{0.0F, 3.2F, 0.0F};
    static_cast<void>(prefab.add_node(std::move(head)));

    PrefabNode lamp{};
    lamp.name = "lamp";
    lamp.parent = group;
    lamp.kind = PrefabNodeKind::Light;
    lamp.light.kind = PrefabLightKind::Point;
    lamp.light.color = Color{1.0F, 0.8F, 0.6F};
    lamp.light.energy = 0.75F;
    lamp.light.range = 6.5F;
    lamp.transform.origin = Vec3{0.0F, 3.0F, 0.0F};
    static_cast<void>(prefab.add_node(std::move(lamp)));

    PrefabNode muzzle{};
    muzzle.name = "attach";
    muzzle.parent = group;
    muzzle.kind = PrefabNodeKind::Location;
    muzzle.transform.origin = Vec3{0.0F, 1.0F, 0.5F};
    static_cast<void>(prefab.add_node(std::move(muzzle)));

    PrefabNode nested{};
    nested.name = "sign";
    nested.parent = group;
    nested.kind = PrefabNodeKind::Instance;
    nested.instance = "prefab/sign.fab";
    nested.transform.origin = Vec3{0.3F, 2.0F, 0.0F};
    static_cast<void>(prefab.add_node(std::move(nested)));

    PrefabNode view{};
    view.name = "view";
    view.parent = group;
    view.kind = PrefabNodeKind::Camera;
    view.camera.mode = ProjectionMode::Perspective;
    view.camera.keep_aspect = KeepAspect::Width;
    view.camera.fov_degrees = 52.5F;
    view.camera.z_near = 0.25F;
    view.camera.z_far = 900.0F;
    view.camera.h_offset = 0.125F;
    view.camera.current = true;
    view.transform.origin = Vec3{0.0F, 4.0F, 6.0F};
    static_cast<void>(prefab.add_node(std::move(view)));

    return prefab;
}

} // namespace

void test_prefab() {
    const Prefab lamppost = build_lamppost();
    VOXEL_CHECK(!lamppost.empty());
    VOXEL_CHECK(lamppost.nodes().size() == 7);
    VOXEL_CHECK(lamppost.find("lamppost") == 0);
    VOXEL_CHECK(lamppost.find("head") == 2);
    VOXEL_CHECK(lamppost.find("nothing") == -1);
    VOXEL_CHECK(lamppost.nodes()[1].vox.body == PrefabBodyKind::Static);
    VOXEL_CHECK(lamppost.nodes()[5].kind == PrefabNodeKind::Instance);

    bool parents_precede_children = true;
    for (std::size_t index = 0; index < lamppost.nodes().size(); ++index) {
        parents_precede_children =
            parents_precede_children &&
            lamppost.nodes()[index].parent < static_cast<std::int32_t>(index);
    }
    VOXEL_CHECK(parents_precede_children);

    VOXEL_CHECK(throws<std::out_of_range>([] {
        Prefab bad;
        PrefabNode orphan{};
        orphan.parent = 3;
        static_cast<void>(bad.add_node(std::move(orphan)));
    }));
    VOXEL_CHECK(throws<std::out_of_range>([] {
        Prefab bad;
        PrefabNode orphan{};
        orphan.parent = 0;
        static_cast<void>(bad.add_node(std::move(orphan)));
    }));

    const std::vector<std::byte> bytes = write_prefab(lamppost);
    const Prefab restored = read_prefab(bytes);
    VOXEL_CHECK(restored == lamppost);
    VOXEL_CHECK(restored.nodes().size() == 7);
    VOXEL_CHECK(restored.nodes()[3].light.range == 6.5F);
    VOXEL_CHECK(restored.nodes()[5].instance == "prefab/sign.fab");
    VOXEL_CHECK(restored.nodes()[6].kind == PrefabNodeKind::Camera);
    VOXEL_CHECK(restored.nodes()[6].camera.fov_degrees == 52.5F);
    VOXEL_CHECK(restored.nodes()[6].camera.z_far == 900.0F);
    VOXEL_CHECK(restored.nodes()[6].camera.keep_aspect == KeepAspect::Width);
    VOXEL_CHECK(restored.nodes()[6].camera.current);


    const std::vector<std::byte> again = write_prefab(restored);
    VOXEL_CHECK(again == bytes);

    Prefab cleared = build_lamppost();
    cleared.clear();
    VOXEL_CHECK(cleared.empty());
    VOXEL_CHECK(write_prefab(cleared) != bytes);
    VOXEL_CHECK(read_prefab(write_prefab(cleared)).empty());

    VOXEL_CHECK(throws<std::runtime_error>([&bytes] {
        std::vector<std::byte> broken = bytes;
        broken[0] = static_cast<std::byte>('X');
        static_cast<void>(read_prefab(broken));
    }));
    VOXEL_CHECK(throws<std::runtime_error>([&bytes] {
        std::vector<std::byte> broken = bytes;
        broken[4] = static_cast<std::byte>(9);
        static_cast<void>(read_prefab(broken));
    }));
    VOXEL_CHECK(throws<std::runtime_error>([&bytes] {
        const std::vector<std::byte> truncated{bytes.begin(),
                                               bytes.begin() + 16};
        static_cast<void>(read_prefab(truncated));
    }));

    const std::string shared = "vox/lamppost.vox";
    std::size_t occurrences = 0;
    for (std::size_t index = 0; index + shared.size() <= bytes.size();
         ++index) {
        bool matches = true;
        for (std::size_t offset = 0; offset < shared.size(); ++offset) {
            matches = matches && static_cast<char>(bytes[index + offset]) ==
                                     shared[offset];
        }
        occurrences += matches ? 1 : 0;
    }
    VOXEL_CHECK(occurrences == 1);
}

} // namespace voxel::test
