#include "physics/aabb_tree.hpp"
#include "physics/broad_phase.hpp"
#include "tests/check.hpp"

#include <algorithm>
#include <cstdint>
#include <utility>
#include <vector>

namespace voxel::test {

namespace {

[[nodiscard]] float pseudo_random(std::uint32_t& state) noexcept {
    state = state * 1664525U + 1013904223U;
    return static_cast<float>(state >> 8U) / static_cast<float>(1U << 24U);
}

[[nodiscard]] Aabb random_box(std::uint32_t& state) noexcept {
    const Vec3 center{pseudo_random(state) * 20.0F - 10.0F,
                      pseudo_random(state) * 20.0F - 10.0F,
                      pseudo_random(state) * 20.0F - 10.0F};
    const Vec3 half{0.2F + pseudo_random(state) * 1.5F,
                    0.2F + pseudo_random(state) * 1.5F,
                    0.2F + pseudo_random(state) * 1.5F};
    return {center - half, center + half};
}

void test_tree_against_brute_force() {
    AabbTree tree;
    std::uint32_t state = 12345U;
    std::vector<Aabb> boxes;
    std::vector<AabbTree::NodeId> proxies;
    for (std::uint32_t i = 0; i < 200; ++i) {
        boxes.push_back(random_box(state));
        proxies.push_back(tree.create_proxy(boxes.back(), i));
    }
    VOXEL_CHECK(tree.proxy_count() == 200);
    VOXEL_CHECK(tree.height() < 40);

    for (std::uint32_t i = 0; i < 50; ++i) {
        boxes[i] = random_box(state);
        tree.move_proxy(proxies[i], boxes[i]);
    }
    for (std::uint32_t i = 150; i < 200; ++i) {
        tree.destroy_proxy(proxies[i]);
    }
    boxes.resize(150);
    VOXEL_CHECK(tree.proxy_count() == 150);

    bool all_match = true;
    for (std::uint32_t q = 0; q < 40; ++q) {
        const Aabb query = random_box(state);
        std::vector<std::uint32_t> expected;
        for (std::uint32_t i = 0; i < boxes.size(); ++i) {
            if (overlaps(query, boxes[i])) {
                expected.push_back(i);
            }
        }
        std::vector<std::uint32_t> found;
        tree.query(query, [&](AabbTree::NodeId node) {
            found.push_back(tree.user_data(node));
            return true;
        });
        std::sort(found.begin(), found.end());
        all_match = all_match && found == expected;
    }
    VOXEL_CHECK(all_match);

    std::uint32_t visits = 0;
    tree.query(
        Aabb{Vec3{-100.0F, -100.0F, -100.0F}, Vec3{100.0F, 100.0F, 100.0F}},
        [&](AabbTree::NodeId) {
            ++visits;
            return visits < 3;
        });
    VOXEL_CHECK(visits == 3);
}

void test_pairs() {
    BroadPhase broad_phase;
    const RigidBodyHandle body_a{0, 1};
    const RigidBodyHandle body_b{1, 1};
    const StaticBodyHandle floor{0, 1};
    const StaticBodyHandle wall{1, 1};

    const auto a = broad_phase.create_proxy(
        ShapeRef{body_a, {}, 0},
        Aabb{Vec3{0.0F, 0.0F, 0.0F}, Vec3{1.0F, 1.0F, 1.0F}});
    const auto b = broad_phase.create_proxy(
        ShapeRef{body_b, {}, 0},
        Aabb{Vec3{0.5F, 0.5F, 0.5F}, Vec3{2.0F, 2.0F, 2.0F}});
    const auto f = broad_phase.create_proxy(
        ShapeRef{{}, floor, 0},
        Aabb{Vec3{-5.0F, -1.0F, -5.0F}, Vec3{5.0F, 0.1F, 5.0F}});
    const auto w = broad_phase.create_proxy(
        ShapeRef{{}, wall, 0},
        Aabb{Vec3{-5.0F, -1.0F, -6.0F}, Vec3{5.0F, 5.0F, -5.0F}});
    static_cast<void>(w);

    std::vector<std::pair<BroadPhase::ProxyId, BroadPhase::ProxyId>> pairs;
    broad_phase.update_pairs([&](BroadPhase::ProxyId x, BroadPhase::ProxyId y) {
        pairs.emplace_back(x, y);
    });
    std::sort(pairs.begin(), pairs.end());
    VOXEL_CHECK(pairs.size() == 2);
    VOXEL_CHECK((pairs[0] == std::pair{a, b}));
    VOXEL_CHECK((pairs[1] == std::pair{a, f}));

    pairs.clear();
    broad_phase.update_pairs([&](BroadPhase::ProxyId x, BroadPhase::ProxyId y) {
        pairs.emplace_back(x, y);
    });
    VOXEL_CHECK(pairs.empty());

    broad_phase.move_proxy(
        b, Aabb{Vec3{0.5F, 0.0F, 0.5F}, Vec3{2.0F, 2.0F, 2.0F}});
    broad_phase.update_pairs([&](BroadPhase::ProxyId x, BroadPhase::ProxyId y) {
        pairs.emplace_back(x, y);
    });
    std::sort(pairs.begin(), pairs.end());
    VOXEL_CHECK(pairs.size() == 2);
    VOXEL_CHECK((pairs[0] == std::pair{a, b}));
    VOXEL_CHECK((pairs[1] == std::pair{b, f}));

    broad_phase.destroy_proxy(a);
    VOXEL_CHECK(broad_phase.proxy_count() == 3);
    VOXEL_CHECK(broad_phase.shape(b).rigid == body_b);
    VOXEL_CHECK(broad_phase.shape(f).is_static());

    VOXEL_CHECK(pair_key({ShapeRef{body_a, {}, 0}, ShapeRef{{}, floor, 0}}) ==
                pair_key({ShapeRef{{}, floor, 0}, ShapeRef{body_a, {}, 0}}));
    VOXEL_CHECK(pair_key({ShapeRef{body_a, {}, 0}, ShapeRef{{}, floor, 0}}) !=
                pair_key({ShapeRef{body_a, {}, 1}, ShapeRef{{}, floor, 0}}));
    VOXEL_CHECK(pack_shape_ref(ShapeRef{body_a, {}, 0}) !=
                pack_shape_ref(ShapeRef{{}, floor, 0}));
}

} // namespace

void test_broad_phase() {
    test_tree_against_brute_force();
    test_pairs();
}

} // namespace voxel::test
