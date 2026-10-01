#include <chrono>
#include <cstdio>
#include <exception>
#include <string>
#include <vector>
#include <voxel/scene.hpp>

namespace {

using Clock = std::chrono::steady_clock;

/** @brief Returns an otherwise identity transform at @p origin. */
[[nodiscard]] voxel::Transform translation(voxel::Vec3 origin) {
    voxel::Transform result{};
    result.origin = origin;
    return result;
}

/** @brief Returns the milliseconds elapsed since @p start. */
[[nodiscard]] double milliseconds_since(Clock::time_point start) {
    return std::chrono::duration<double, std::milli>(Clock::now() - start)
        .count();
}

/** @brief Computes an entity's global transform by recursively composing
 * parents without any caching. */
[[nodiscard]] voxel::Transform naive_global(const voxel::Scene& scene,
                                            voxel::EntityHandle entity) {
    const voxel::Entity& value = scene.entity(entity);
    if (!value.parent().valid()) {
        return value.transform();
    }
    return naive_global(scene, value.parent()) * value.transform();
}

/** @brief Accumulates the uncached global origin of @p entity and all
 * descendants into @p sink. */
void naive_propagate(const voxel::Scene& scene, voxel::EntityHandle entity,
                     voxel::Vec3& sink) {
    sink = sink + naive_global(scene, entity).origin;
    for (const voxel::EntityHandle child : scene.entity(entity).children()) {
        naive_propagate(scene, child, sink);
    }
}

/** Entities of a benchmark hierarchy with its root and deepest or last leaf. */
struct Hierarchy {
    std::vector<voxel::EntityHandle> entities;
    voxel::EntityHandle root{};
    voxel::EntityHandle leaf{};
};

/** @brief Creates a single chain of @p depth linked entities. */
[[nodiscard]] Hierarchy build_chain(voxel::Scene& scene, std::size_t depth) {
    Hierarchy result{};
    voxel::EntityHandle parent{};
    for (std::size_t i = 0; i < depth; ++i) {
        parent = scene.create_entity(
            {"Link" + std::to_string(i),
             translation(voxel::Vec3{0.0F, 0.1F, 0.0F}), parent});
        result.entities.push_back(parent);
    }
    result.root = result.entities.front();
    result.leaf = result.entities.back();
    return result;
}

/** Branching width and depth of a fan hierarchy. */
struct FanShape {
    std::size_t width{};
    std::size_t depth{};
};

/** @brief Creates a tree where every entity has @p shape.width children for @p
 * shape.depth levels. */
[[nodiscard]] Hierarchy build_fan(voxel::Scene& scene, FanShape shape) {
    Hierarchy result{};
    result.root = scene.create_entity({"Fan"});
    result.entities.push_back(result.root);
    std::vector<voxel::EntityHandle> level{result.root};
    for (std::size_t d = 0; d < shape.depth; ++d) {
        std::vector<voxel::EntityHandle> next;
        for (const voxel::EntityHandle parent : level) {
            for (std::size_t i = 0; i < shape.width; ++i) {
                const voxel::EntityHandle child = scene.create_entity(
                    {"Node" + std::to_string(result.entities.size()),
                     translation(voxel::Vec3{0.2F, 0.0F, 0.1F}), parent});
                result.entities.push_back(child);
                next.push_back(child);
            }
        }
        level = next;
    }
    result.leaf = result.entities.back();
    return result;
}

/** @brief Prints one hierarchy result line with timings and transform
 * statistics. */
void report(const char* name, std::size_t entities, double cached_ms,
            double naive_ms, double settled_ms, double query_ms,
            const voxel::TransformStats& stats) {
    std::printf("%-18s entities=%-6zu cached_ms=%.4f naive_ms=%.4f "
                "settled_ms=%.4f query_ms=%.4f dirty=%zu invalidated=%llu "
                "resolved=%llu synchronized=%llu\n",
                name, entities, cached_ms, naive_ms, settled_ms, query_ms,
                stats.dirty, static_cast<unsigned long long>(stats.invalidated),
                static_cast<unsigned long long>(stats.resolved),
                static_cast<unsigned long long>(stats.synchronized));
}

/** @brief Compares cached resolution against naive recomputation for @p
 * iterations root moves, then times settled resolves and leaf queries. */
void run_hierarchy(const char* name, voxel::Scene& scene,
                   const Hierarchy& hierarchy, int iterations) {
    scene.resolve_transforms();

    const Clock::time_point cached_start = Clock::now();
    for (int i = 0; i < iterations; ++i) {
        scene.set_entity_transform(
            hierarchy.root,
            translation(voxel::Vec3{static_cast<float>(i), 0.0F, 0.0F}));
        scene.resolve_transforms();
    }
    const double cached_ms = milliseconds_since(cached_start);
    const voxel::TransformStats stats = scene.transform_stats();

    voxel::Vec3 sink{};
    const Clock::time_point naive_start = Clock::now();
    for (int i = 0; i < iterations; ++i) {
        scene.set_entity_transform(
            hierarchy.root,
            translation(voxel::Vec3{static_cast<float>(i), 0.0F, 0.0F}));
        naive_propagate(scene, hierarchy.root, sink);
    }
    const double naive_ms = milliseconds_since(naive_start);
    scene.resolve_transforms();

    const Clock::time_point settled_start = Clock::now();
    for (int i = 0; i < iterations; ++i) {
        scene.resolve_transforms();
    }
    const double settled_ms = milliseconds_since(settled_start);

    const Clock::time_point query_start = Clock::now();
    for (int i = 0; i < iterations; ++i) {
        sink = sink + scene.entity_global_transform(hierarchy.leaf).origin;
    }
    const double query_ms = milliseconds_since(query_start);

    report(name, hierarchy.entities.size(), cached_ms, naive_ms, settled_ms,
           query_ms, stats);
    if (sink.x == 12345.678F) {
        std::printf("unreachable %f\n", static_cast<double>(sink.x));
    }
}

/** @brief Times @p steps physics steps over dynamic cubes and the transform
 * interpolation pass, and prints the totals. */
void run_interpolation(int steps) {
    voxel::Scene scene;
    const auto floor = scene.create_static_body();
    voxel::BoxShape slab{};
    slab.half_extents = {20.0F, 0.5F, 20.0F};
    slab.transform.origin = {0.0F, -0.5F, 0.0F};
    scene.static_body(floor).add_box(slab);

    constexpr std::uint32_t side = 4;
    constexpr std::size_t cubes = 64;
    const float half =
        0.5F * static_cast<float>(side) * voxel::VoxelGrid::voxel_size_meters;
    const voxel::MaterialId material =
        voxel::material_band_first(voxel::MaterialType::HardMetal);
    for (std::size_t i = 0; i < cubes; ++i) {
        const auto offset = static_cast<float>(i);
        const voxel::EntityHandle entity = scene.create_entity(
            {"Cube" + std::to_string(i),
             translation(voxel::Vec3{offset * 0.5F - 16.0F,
                                     4.0F + offset * 0.3F, 0.0F})});
        const voxel::VoxelBodyHandle body =
            scene.create_voxel_body(entity, {voxel::GridDims{side, side, side},
                                             {},
                                             voxel::VoxelBodyKind::Dynamic,
                                             -1});
        voxel::VoxelGrid& grid = scene.voxel_grid(scene.voxel_body_grid(body));
        grid.set_material(material, voxel::default_material(material));
        grid.fill({{0, 0, 0}, {side - 1, side - 1, side - 1}}, material);
        static_cast<void>(half);
    }

    double step_ms{};
    double interpolate_ms{};
    for (int i = 0; i < steps; ++i) {
        const Clock::time_point step_start = Clock::now();
        scene.step_physics();
        scene.resolve_transforms();
        step_ms += milliseconds_since(step_start);
        const Clock::time_point interpolate_start = Clock::now();
        scene.apply_transform_interpolation(0.5F);
        interpolate_ms += milliseconds_since(interpolate_start);
    }
    std::printf("interpolation      bodies=%-6zu step_ms=%.4f "
                "interpolate_ms=%.4f interpolated=%zu\n",
                cubes, step_ms, interpolate_ms,
                scene.transform_stats().interpolated);
}

} // namespace

/** @brief Runs the chain, fan and interpolation benchmarks, returning nonzero
 * when an exception escapes. */
int main() {
    try {
        for (int repeat = 0; repeat < 3; ++repeat) {
            {
                voxel::Scene scene;
                const Hierarchy chain = build_chain(scene, 512);
                run_hierarchy("deep chain", scene, chain, 200);
            }
            {
                voxel::Scene scene;
                const Hierarchy fan = build_fan(scene, FanShape{64, 2});
                run_hierarchy("wide fan", scene, fan, 200);
            }
            run_interpolation(300);
        }
    } catch (const std::exception& error) {
        std::printf("transform benchmark failed: %s\n", error.what());
        return 1;
    }
    return 0;
}
