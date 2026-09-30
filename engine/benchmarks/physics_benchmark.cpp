#include "physics/physics_world_impl.hpp"

#include <algorithm>
#include <charconv>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <exception>
#include <string_view>
#include <vector>
#include <voxel/scene_debug.hpp>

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

void add_floor(voxel::Scene& scene) {
    const auto floor = scene.create_static_body();
    voxel::BoxShape slab{};
    slab.half_extents = {60.0F, 0.5F, 60.0F};
    slab.transform.origin = {0.0F, -0.5F, 0.0F};
    scene.static_body(floor).add_box(slab);
}

void build_pyramid(voxel::Scene& scene) {
    add_floor(scene);
    voxel::CrateSpawn spawn{};
    spawn.half_extent = 0.5F;
    spawn.count = 30;
    spawn.base = {0.0F, 0.5F, 0.0F};
    static_cast<void>(voxel::spawn_debug_crate_pyramid(scene, spawn));
}

void build_pile(voxel::Scene& scene) {
    add_floor(scene);
    constexpr int side = 10;
    constexpr int height = 10;
    for (int x = 0; x < side; ++x) {
        for (int z = 0; z < side; ++z) {
            voxel::CrateSpawn spawn{};
            spawn.half_extent = 0.5F;
            spawn.count = height;
            spawn.base = {(static_cast<float>(x) - 0.5F * side) * 1.1F +
                              0.13F * static_cast<float>(z % 3),
                          1.0F,
                          (static_cast<float>(z) - 0.5F * side) * 1.1F +
                              0.11F * static_cast<float>(x % 3)};
            static_cast<void>(voxel::spawn_debug_crates(scene, spawn));
        }
    }
}

void build_big_pile(voxel::Scene& scene) {
    add_floor(scene);
    constexpr int side = 20;
    constexpr int height = 12;
    for (int x = 0; x < side; ++x) {
        for (int z = 0; z < side; ++z) {
            voxel::CrateSpawn spawn{};
            spawn.half_extent = 0.5F;
            spawn.count = height;
            spawn.base = {(static_cast<float>(x) - 0.5F * side) * 1.1F +
                              0.13F * static_cast<float>(z % 3),
                          1.0F,
                          (static_cast<float>(z) - 0.5F * side) * 1.1F +
                              0.11F * static_cast<float>(x % 3)};
            static_cast<void>(voxel::spawn_debug_crates(scene, spawn));
        }
    }
}

void run_bullets(bool continuous) {
    voxel::Scene scene;
    const auto floor = scene.create_static_body();
    voxel::BoxShape slab{};
    slab.half_extents = {60.0F, 0.05F, 60.0F};
    slab.transform.origin = {0.0F, -0.05F, 0.0F};
    scene.static_body(floor).add_box(slab);
    std::vector<voxel::RigidBodyHandle> bullets;
    for (int row = 0; row < 10; ++row) {
        for (int column = 0; column < 10; ++column) {
            voxel::CrateSpawn spawn{};
            spawn.half_extent = 0.15F;
            spawn.count = 1;
            spawn.base = {static_cast<float>(column), 6.0F,
                          static_cast<float>(row)};
            for (const auto handle : voxel::spawn_debug_crates(scene, spawn)) {
                scene.rigid_body(handle).set_linear_velocity(
                    {0.0F, -200.0F, 0.0F});
                bullets.push_back(handle);
            }
        }
    }
    scene.destruction_settings().enabled = false;
    auto settings = scene.physics().settings();
    settings.continuous_enabled = continuous;
    scene.physics().set_settings(settings);
    for (int i = 0; i < 120; ++i) {
        scene.step_physics();
    }
    int tunnelled = 0;
    for (const auto handle : bullets) {
        tunnelled += scene.rigid_body(handle).position().y < -0.1F ? 1 : 0;
    }
    std::printf("bullets continuous=%d tunnelled=%d of %zu\n", continuous,
                tunnelled, bullets.size());
}

void run_asleep(std::uint32_t threads) {
    voxel::Scene scene;
    build_big_pile(scene);
    scene.destruction_settings().enabled = false;
    auto settings = scene.physics().settings();
    settings.worker_threads = threads;
    scene.physics().set_settings(settings);
    constexpr int settle = 1500;
    constexpr int window = 100;
    double window_ms{};
    voxel::StepTimings sum{};
    for (int i = 0; i < settle + window; ++i) {
        const auto start = std::chrono::steady_clock::now();
        scene.step_physics();
        const double ms = std::chrono::duration<double, std::milli>(
                              std::chrono::steady_clock::now() - start)
                              .count();
        if (i >= settle) {
            window_ms += ms;
            const auto& t =
                voxel::PhysicsWorldInternal::of(scene.physics()).timings;
            sum.broad_phase_ms += t.broad_phase_ms;
            sum.pairs_ms += t.pairs_ms;
            sum.prune_ms += t.prune_ms;
            sum.collide_ms += t.collide_ms;
            sum.prepare_ms += t.prepare_ms;
            sum.solve_ms += t.solve_ms;
            sum.finish_ms += t.finish_ms;
            sum.sleep_ms += t.sleep_ms;
        }
    }
    const auto& stats = scene.physics().stats();
    const double n = window;
    std::printf("asleep t=%u awake=%u sleeping=%u mean_ms=%.3f | bounds=%.3f "
                "pairs=%.3f prune=%.3f collide=%.3f prepare=%.3f solve=%.3f "
                "finish=%.3f sleep=%.3f\n",
                threads, stats.awake_bodies, stats.sleeping_bodies,
                window_ms / n, sum.broad_phase_ms / n, sum.pairs_ms / n,
                sum.prune_ms / n, sum.collide_ms / n, sum.prepare_ms / n,
                sum.solve_ms / n, sum.finish_ms / n, sum.sleep_ms / n);
}

struct SceneSpec {
    const char* name{};
    void (*build)(voxel::Scene&){};
    int steps{};
};

void build_stacks(voxel::Scene& scene) {
    add_floor(scene);
    for (int x = 0; x < 20; ++x) {
        for (int z = 0; z < 20; ++z) {
            voxel::CrateSpawn spawn{};
            spawn.half_extent = 0.5F;
            spawn.count = 12;
            spawn.base = {(static_cast<float>(x) - 10.0F) * 2.5F, 1.0F,
                          (static_cast<float>(z) - 10.0F) * 2.5F};
            static_cast<void>(voxel::spawn_debug_crates(scene, spawn));
        }
    }
}

void run_sparse(std::uint32_t threads) {
    voxel::Scene scene;
    build_stacks(scene);
    scene.destruction_settings().enabled = false;
    auto settings = scene.physics().settings();
    settings.worker_threads = threads;
    scene.physics().set_settings(settings);
    for (int i = 0; i < 1500; ++i) {
        scene.step_physics();
    }
    for (int i = 0; i < 8; ++i) {
        voxel::CrateSpawn spawn{};
        spawn.half_extent = 0.5F;
        spawn.count = 3;
        spawn.base = {-25.0F + 0.1F * static_cast<float>(i), 20.0F, -25.0F};
        static_cast<void>(voxel::spawn_debug_crates(scene, spawn));
    }
    double total{};
    voxel::StepTimings sum{};
    constexpr int window = 200;
    for (int i = 0; i < window; ++i) {
        const auto start = std::chrono::steady_clock::now();
        scene.step_physics();
        total += std::chrono::duration<double, std::milli>(
                     std::chrono::steady_clock::now() - start)
                     .count();
        const auto& t =
            voxel::PhysicsWorldInternal::of(scene.physics()).timings;
        sum.step_ms += t.step_ms;
        sum.broad_phase_ms += t.broad_phase_ms;
        sum.pairs_ms += t.pairs_ms;
        sum.prune_ms += t.prune_ms;
        sum.collide_ms += t.collide_ms;
        sum.prepare_ms += t.prepare_ms;
        sum.solve_ms += t.solve_ms;
        sum.finish_ms += t.finish_ms;
        sum.sleep_ms += t.sleep_ms;
    }
    const auto& stats = scene.physics().stats();
    const double n = window;
    std::printf("world step alone: %.3f ms\n", sum.step_ms / n);
    std::printf("sparse t=%u awake=%u sleeping=%u mean_ms=%.3f | bounds=%.3f "
                "pairs=%.3f prune=%.3f collide=%.3f prepare=%.3f solve=%.3f "
                "finish=%.3f sleep=%.3f\n",
                threads, stats.awake_bodies, stats.sleeping_bodies, total / n,
                sum.broad_phase_ms / n, sum.pairs_ms / n, sum.prune_ms / n,
                sum.collide_ms / n, sum.prepare_ms / n, sum.solve_ms / n,
                sum.finish_ms / n, sum.sleep_ms / n);
}

void run_scene(const SceneSpec& spec, std::uint32_t threads) {
    const char* name = spec.name;
    const auto build = spec.build;
    const int steps = spec.steps;
    voxel::Scene scene;
    build(scene);
    scene.destruction_settings().enabled = false;
    auto settings = scene.physics().settings();
    settings.sleeping_enabled = false;
    settings.worker_threads = threads;
    scene.physics().set_settings(settings);
    std::vector<double> times;
    times.reserve(static_cast<std::size_t>(steps));
    voxel::StepTimings sum{};
    std::uint32_t peak_contacts{};
    for (int i = 0; i < steps; ++i) {
        const auto start = std::chrono::steady_clock::now();
        scene.step_physics();
        times.push_back(std::chrono::duration<double, std::milli>(
                            std::chrono::steady_clock::now() - start)
                            .count());
        const auto& t =
            voxel::PhysicsWorldInternal::of(scene.physics()).timings;
        sum.broad_phase_ms += t.broad_phase_ms;
        sum.pairs_ms += t.pairs_ms;
        sum.prune_ms += t.prune_ms;
        sum.collide_ms += t.collide_ms;
        sum.prepare_ms += t.prepare_ms;
        sum.solve_ms += t.solve_ms;
        sum.store_ms += t.store_ms;
        sum.continuous_ms += t.continuous_ms;
        sum.finish_ms += t.finish_ms;
        sum.sleep_ms += t.sleep_ms;
        peak_contacts =
            std::max(peak_contacts, scene.physics().stats().touching_contacts);
    }
    double checksum{};
    double max_speed{};
    double top{};
    for (const auto handle : scene.rigid_bodies()) {
        const auto& body = scene.rigid_body(handle);
        const auto p = body.position();
        top = std::max(top, static_cast<double>(p.y));
        const auto q = body.rotation();
        const auto v = body.linear_velocity();
        checksum += static_cast<double>(handle.index + 1) *
                    (p.x + 3.0 * p.y + 7.0 * p.z + 11.0 * q.x + 13.0 * q.y +
                     17.0 * q.z + 19.0 * q.w);
        max_speed = std::max(
            max_speed,
            static_cast<double>(std::sqrt(v.x * v.x + v.y * v.y + v.z * v.z)));
    }
    double total{};
    for (const double t : times) {
        total += t;
    }
    std::ranges::sort(times);
    const double n = static_cast<double>(steps);
    std::printf("%-8s t=%u bodies=%zu contacts=%u mean_ms=%.3f median_ms=%.3f "
                "| bounds=%.3f pairs=%.3f prune=%.3f collide=%.3f prepare=%.3f "
                "solve=%.3f "
                "store=%.3f ccd=%.3f finish=%.3f sleep=%.3f | max_speed=%.5f "
                "top_y=%.4f "
                "checksum=%.6f\n",
                name, threads, scene.rigid_bodies().size(), peak_contacts,
                total / n, times[times.size() / 2], sum.broad_phase_ms / n,
                sum.pairs_ms / n, sum.prune_ms / n, sum.collide_ms / n,
                sum.prepare_ms / n, sum.solve_ms / n, sum.store_ms / n,
                sum.continuous_ms / n, sum.finish_ms / n, sum.sleep_ms / n,
                max_speed, top, checksum);
}

} // namespace

int main(int argc, char** argv) {
    try {
        if (argc > 1 && std::string_view(argv[1]) == "sparse") {
            run_sparse(1);
            run_sparse(8);
            return 0;
        }
        if (argc > 1 && std::string_view(argv[1]) == "asleep") {
            run_asleep(1);
            run_asleep(8);
            return 0;
        }
        if (argc > 1 && std::string_view(argv[1]) == "bullets") {
            run_bullets(false);
            run_bullets(true);
            return 0;
        }
        if (argc > 1 && std::string_view(argv[1]) == "scenes") {
            std::vector<std::uint32_t> counts{1U, 2U, 4U, 8U};
            if (argc > 2) {
                std::uint32_t requested{};
                const std::string_view text = argv[2];
                std::from_chars(text.data(), text.data() + text.size(),
                                requested);
                counts = {requested};
            }
            for (const std::uint32_t threads : counts) {
                run_scene({"pyramid", build_pyramid, 300}, threads);
                run_scene({"pile", build_pile, 300}, threads);
                run_scene({"bigpile", build_big_pile, 200}, threads);
            }
            return 0;
        }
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
