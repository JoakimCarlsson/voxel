#include "physics/physics_world_impl.hpp"
#include "scene/scene_debug.hpp"

#include <algorithm>
#include <chrono>
#include <cstdio>
#include <exception>
#include <vector>

namespace {

void run(bool destruction, bool sleeping) {
    voxel::Scene scene;
    const auto floor = scene.create_static_body();
    voxel::BoxShape slab{};
    slab.half_extents = {20.0F, 0.5F, 20.0F};
    slab.transform.origin = {0.0F, -0.5F, 0.0F};
    scene.static_body(floor).add_box(slab);
    voxel::CrateSpawn spawn{};
    spawn.half_extent = 0.5F;
    spawn.count = 2;
    const auto crates = voxel::spawn_debug_crates(scene, spawn);
    static_cast<void>(crates);
    scene.destruction_settings().enabled = destruction;
    auto settings = scene.physics().settings();
    settings.sleeping_enabled = sleeping;
    scene.physics().set_settings(settings);
    std::vector<double> times;
    constexpr int steps = 600;
    times.reserve(steps);
    std::size_t peak_bodies{};
    std::uint32_t peak_contacts{};
    std::size_t peak_self_contacts{};
    double total{};
    for (int i = 0; i < steps; ++i) {
        const auto start = std::chrono::steady_clock::now();
        scene.step_physics();
        const double ms = std::chrono::duration<double, std::milli>(
                              std::chrono::steady_clock::now() - start)
                              .count();
        times.push_back(ms);
        total += ms;
        peak_bodies = std::max(peak_bodies, scene.rigid_bodies().size());
        peak_contacts =
            std::max(peak_contacts, scene.physics().stats().touching_contacts);
        std::size_t self_contacts{};
        for (const auto& contact :
             voxel::PhysicsWorldInternal::of(scene.physics()).contacts) {
            self_contacts +=
                !contact.shape_b.is_static() &&
                        contact.shape_a.rigid == contact.shape_b.rigid
                    ? 1U
                    : 0U;
        }
        peak_self_contacts = std::max(peak_self_contacts, self_contacts);
    }
    double checksum{};
    for (const auto handle : scene.rigid_bodies()) {
        const auto& body = scene.rigid_body(handle);
        const auto p = body.position();
        const auto q = body.rotation();
        checksum += static_cast<double>(handle.index + 1) *
                    (p.x + 3.0 * p.y + 7.0 * p.z + 11.0 * q.x + 13.0 * q.y +
                     17.0 * q.z + 19.0 * q.w);
    }
    std::ranges::sort(times);
    std::printf("destruction=%d sleeping=%d total_ms=%.3f median_ms=%.4f "
                "p95_ms=%.4f max_ms=%.4f peak_bodies=%zu peak_contacts=%u "
                "peak_self_contacts=%zu checksum=%.9f\n",
                destruction, sleeping, total, times[steps / 2],
                times[steps * 95 / 100], times.back(), peak_bodies,
                peak_contacts, peak_self_contacts, checksum);
}

} // namespace

int main() {
    try {
        for (int repeat = 0; repeat < 3; ++repeat) {
            run(false, false);
            run(true, false);
            run(true, true);
        }
    } catch (const std::exception& error) {
        std::printf("physics benchmark failed: %s\n", error.what());
        return 1;
    }
    return 0;
}
