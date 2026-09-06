#include "core/debug_lines.hpp"
#include "tests/check.hpp"

#include <algorithm>
#include <cstdint>

namespace voxel::test {

namespace {

[[nodiscard]] bool has_vertex(const DebugLines& lines, Vec3 position) {
    const std::span<const DebugVertex> vertices = lines.vertices();
    return std::any_of(vertices.begin(), vertices.end(),
                       [position](const DebugVertex& vertex) {
                           return approx(vertex.position, position);
                       });
}

void test_line_and_counts() {
    DebugLines lines;
    VOXEL_CHECK(lines.empty());
    VOXEL_CHECK(lines.line_count() == 0);

    lines.line(DebugSegment{Vec3{}, Vec3{1.0F, 0.0F, 0.0F}},
               Color{1.0F, 0.0F, 0.0F});
    VOXEL_CHECK(lines.line_count() == 1);
    VOXEL_CHECK(lines.vertices().size() == 2);
    VOXEL_CHECK(approx(lines.vertices()[0].position, Vec3{}));
    VOXEL_CHECK(approx(lines.vertices()[1].position, Vec3{1.0F, 0.0F, 0.0F}));
    VOXEL_CHECK(approx(lines.vertices()[0].color.r, 1.0F));
    VOXEL_CHECK(approx(lines.vertices()[1].color.g, 0.0F));

    lines.clear();
    VOXEL_CHECK(lines.empty());
}

void test_box() {
    DebugLines lines;
    lines.box(Transform{}, Vec3{1.0F, 2.0F, 3.0F}, Color{});
    VOXEL_CHECK(lines.line_count() == 12);
    VOXEL_CHECK(has_vertex(lines, Vec3{-1.0F, -2.0F, -3.0F}));
    VOXEL_CHECK(has_vertex(lines, Vec3{1.0F, 2.0F, 3.0F}));
    VOXEL_CHECK(has_vertex(lines, Vec3{1.0F, -2.0F, 3.0F}));

    float total = 0.0F;
    const std::span<const DebugVertex> vertices = lines.vertices();
    for (std::size_t i = 0; i < vertices.size(); i += 2) {
        total += length(vertices[i + 1].position - vertices[i].position);
    }
    VOXEL_CHECK(approx(total, 4.0F * (2.0F + 4.0F + 6.0F), 1e-3F));

    DebugLines rotated;
    Transform pose{};
    pose.basis = basis_from_quat(
        quat_from_axis_angle(Vec3{0.0F, 1.0F, 0.0F}, radians(90.0F)));
    pose.origin = Vec3{5.0F, 0.0F, 0.0F};
    rotated.box(pose, Vec3{1.0F, 1.0F, 2.0F}, Color{});
    VOXEL_CHECK(rotated.line_count() == 12);
    VOXEL_CHECK(has_vertex(rotated, Vec3{3.0F, 1.0F, 1.0F}));
    VOXEL_CHECK(has_vertex(rotated, Vec3{7.0F, -1.0F, -1.0F}));
}

void test_bounds_cross_axes() {
    DebugLines lines;
    lines.bounds(Aabb{Vec3{0.0F, 0.0F, 0.0F}, Vec3{2.0F, 2.0F, 2.0F}}, Color{});
    VOXEL_CHECK(lines.line_count() == 12);
    VOXEL_CHECK(has_vertex(lines, Vec3{0.0F, 0.0F, 0.0F}));
    VOXEL_CHECK(has_vertex(lines, Vec3{2.0F, 2.0F, 2.0F}));

    lines.clear();
    lines.cross(Vec3{1.0F, 1.0F, 1.0F}, 0.5F, Color{});
    VOXEL_CHECK(lines.line_count() == 3);
    VOXEL_CHECK(has_vertex(lines, Vec3{0.5F, 1.0F, 1.0F}));
    VOXEL_CHECK(has_vertex(lines, Vec3{1.0F, 1.0F, 1.5F}));

    lines.clear();
    lines.axes(Transform{}, 2.0F);
    VOXEL_CHECK(lines.line_count() == 3);
    VOXEL_CHECK(has_vertex(lines, Vec3{2.0F, 0.0F, 0.0F}));
    VOXEL_CHECK(approx(lines.vertices()[1].color.r, 1.0F));
    VOXEL_CHECK(approx(lines.vertices()[3].color.g, 1.0F));
    VOXEL_CHECK(approx(lines.vertices()[5].color.b, 1.0F));
}

void test_hue_color() {
    bool all_in_range = true;
    bool any_distinct = false;
    const Color first = hue_color(0);
    for (std::uint32_t i = 0; i < 32; ++i) {
        const Color color = hue_color(i);
        all_in_range = all_in_range && color.r >= 0.0F && color.r <= 1.0F &&
                       color.g >= 0.0F && color.g <= 1.0F && color.b >= 0.0F &&
                       color.b <= 1.0F;
        if (i > 0 && !approx(color.r, first.r, 0.01F)) {
            any_distinct = true;
        }
    }
    VOXEL_CHECK(all_in_range);
    VOXEL_CHECK(any_distinct);
    VOXEL_CHECK(approx(hue_color(7).r, hue_color(7).r));
}

} // namespace

void test_debug_lines() {
    test_line_and_counts();
    test_box();
    test_bounds_cross_axes();
    test_hue_color();
}

} // namespace voxel::test
