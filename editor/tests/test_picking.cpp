#include "document/document_edit.hpp"
#include "tests/check.hpp"
#include "tests/document_fixtures.hpp"
#include "viewport/picking.hpp"

#include <filesystem>
#include <utility>

namespace voxel::editor::test {
namespace {

[[nodiscard]] Aabb unit_box() noexcept {
    return Aabb{Vec3{-0.5F, -0.5F, -0.5F}, Vec3{0.5F, 0.5F, 0.5F}};
}

} // namespace

void test_picking() {
    const PickRay forward{Vec3{0.0F, 0.0F, 5.0F}, Vec3{0.0F, 0.0F, -1.0F}};
    const std::optional<float> hit =
        ray_box_distance(forward, Transform{}, unit_box());
    VOXEL_CHECK(hit.has_value() && approx(*hit, 4.5F));

    const PickRay away{Vec3{0.0F, 0.0F, 5.0F}, Vec3{0.0F, 1.0F, 0.0F}};
    VOXEL_CHECK(!ray_box_distance(away, Transform{}, unit_box()).has_value());

    const PickRay parallel{Vec3{0.0F, 9.0F, 5.0F}, Vec3{0.0F, 0.0F, -1.0F}};
    VOXEL_CHECK(
        !ray_box_distance(parallel, Transform{}, unit_box()).has_value());

    Transform moved;
    moved.origin = Vec3{0.0F, 0.0F, -10.0F};
    const std::optional<float> far_hit =
        ray_box_distance(forward, moved, unit_box());
    VOXEL_CHECK(far_hit.has_value() && approx(*far_hit, 14.5F));

    const std::optional<Vec3> plane =
        ray_plane_point(forward, Vec3{}, Vec3{0.0F, 0.0F, 1.0F});
    VOXEL_CHECK(plane.has_value() && approx(*plane, Vec3{}));
    VOXEL_CHECK(
        !ray_plane_point(forward, Vec3{}, Vec3{0.0F, 1.0F, 0.0F}).has_value());

    const Vec3 on_axis = closest_point_on_axis(
        PickRay{Vec3{2.0F, 3.0F, 0.0F}, Vec3{0.0F, 0.0F, -1.0F}}, Vec3{},
        Vec3{1.0F, 0.0F, 0.0F});
    VOXEL_CHECK(approx(on_axis, Vec3{2.0F, 0.0F, 0.0F}));

    AssetLibrary assets{std::filesystem::current_path()};
    ComponentRegistry& types = registry();
    EntityDocument document;
    EntityRecord near_entity = make_entity("near");
    EntityRecord far_entity = make_entity("far");
    far_entity.transform.origin = Vec3{0.0F, 0.0F, -4.0F};
    const Guid near_id = near_entity.id;
    document.entities.push_back(std::move(near_entity));
    document.entities.push_back(std::move(far_entity));

    const PickResult picked = pick_node(types, assets, document, forward);
    VOXEL_CHECK(picked.hit());
    VOXEL_CHECK(picked.node == near_id);

    const PickRay behind{Vec3{0.0F, 20.0F, 5.0F}, Vec3{0.0F, 1.0F, 0.0F}};
    VOXEL_CHECK(!pick_node(types, assets, document, behind).hit());

    const Aabb marker = node_local_bounds(types, assets, document, near_id);
    VOXEL_CHECK(approx(marker.max, Vec3{0.1F, 0.1F, 0.1F}));
}

} // namespace voxel::editor::test
