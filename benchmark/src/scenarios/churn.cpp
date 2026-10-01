#include "scenario.hpp"
#include "scenarios/staging.hpp"

#include <algorithm>
#include <vector>
#include <voxel/scene_debug.hpp>

namespace voxel::bench {

namespace {

constexpr std::uint32_t ops_interval = 15;
constexpr std::uint32_t crates_per_op_batch = 240;
constexpr float arena_metres = 25.0F;

/**
 * Drops crates and applies random operations to them while a platform moves.
 */
class Churn final : public Scenario {
  public:
    /** Returns the scenario name, "churn". */
    [[nodiscard]] std::string_view name() const override {
        return "churn";
    }

    /** Returns the load unit, "crates". */
    [[nodiscard]] std::string_view unit() const override {
        return "crates";
    }

    /** Returns the load of the first stage: 240. */
    [[nodiscard]] std::uint32_t first_units() const override {
        return 240;
    }

    /**
     * Adds the arena and a kinematic platform with destruction disabled.
     */
    void build(Scene& scene) override {
        scene.destruction_settings().enabled = false;
        add_camera_and_sun(scene);
        add_arena(scene, {{0.0F, 0.0F, 0.0F},
                          max_grid_voxels,
                          max_grid_voxels,
                          2,
                          MaterialType::Unbreakable});
        platform_ = scene.create_static_body();
        BoxShape plate{};
        plate.half_extents = {2.0F, 0.2F, 2.0F};
        scene.static_body(platform_).add_box(plate);
        scene.static_body(platform_).set_kinematic(true);
    }

    /** Adds crates in random stacks. */
    void raise(Scene& scene, UnitRange range) override {
        units_ = range.to;
        for (std::uint32_t added = range.from; added < range.to;) {
            const float x = uniform(2.0F, arena_metres - 2.0F);
            const float z = uniform(2.0F, arena_metres - 2.0F);
            const std::uint32_t height = 2 + pick(5);
            for (std::uint32_t level = 0; level < height && added < range.to;
                 ++level, ++added) {
                add_crate(scene,
                          {x, 0.05F + 1.15F * static_cast<float>(level), z});
            }
        }
    }

    /**
     * Moves the platform and applies a number of random operations on a fixed
     * interval.
     */
    void tick(Scene& scene, std::uint64_t frame) override {
        scene.static_body(platform_).set_position(
            {12.5F + uniform(-0.05F, 0.05F) +
                 std::sin(0.01F * static_cast<float>(frame)) * 6.0F,
             1.0F, 12.5F});
        if (frame % ops_interval != 0 || crates_.empty()) {
            return;
        }
        const std::uint32_t ops = 1 + units_ / crates_per_op_batch;
        for (std::uint32_t op = 0; op < ops && !crates_.empty(); ++op) {
            apply_random_op(scene);
        }
    }

    /** Looks at the centre of the arena. */
    [[nodiscard]] CameraShot shot(std::uint32_t) const override {
        return {{12.5F, 1.0F, 12.5F}, 22.0F, 14.0F};
    }

  private:
    /** Advances the xorshift generator and returns its state. */
    [[nodiscard]] std::uint32_t next() {
        state_ ^= state_ << 13U;
        state_ ^= state_ >> 17U;
        state_ ^= state_ << 5U;
        return state_;
    }

    /** Returns a random float in [low, high). */
    [[nodiscard]] float uniform(float low, float high) {
        const float unit = static_cast<float>(next() >> 8U) / 16777216.0F;
        return low + (high - low) * unit;
    }

    /** Returns a random integer below the count. */
    [[nodiscard]] std::uint32_t pick(std::uint32_t count) {
        return next() % count;
    }

    /** Adds a crate at a position and tracks it. */
    void add_crate(Scene& scene, Vec3 at) {
        CrateSpawn spawn{};
        spawn.half_extent = 0.5F;
        spawn.count = 1;
        spawn.base = at;
        for (const RigidBodyHandle handle : spawn_debug_crates(scene, spawn)) {
            crates_.push_back(handle);
        }
    }

    /**
     * Applies a random operation to a random crate: impulse, destroy, respawn,
     * toggle simulation, sleep, toggle can-sleep, teleport or wake.
     */
    void apply_random_op(Scene& scene) {
        const std::uint32_t index =
            pick(static_cast<std::uint32_t>(crates_.size()));
        const RigidBodyHandle handle = crates_[index];
        RigidBody& body = scene.rigid_body(handle);
        switch (pick(9)) {
        case 0:
            body.apply_central_impulse({uniform(-30.0F, 30.0F),
                                        uniform(0.0F, 60.0F),
                                        uniform(-30.0F, 30.0F)});
            break;
        case 1:
            destroy_debug_crate(scene, handle);
            crates_[index] = crates_.back();
            crates_.pop_back();
            break;
        case 2:
            add_crate(scene, {uniform(2.0F, 23.0F), uniform(4.0F, 12.0F),
                              uniform(2.0F, 23.0F)});
            break;
        case 3:
            body.set_simulated(!body.simulated());
            break;
        case 4:
            body.set_sleeping(true);
            break;
        case 5:
            body.set_can_sleep(!body.can_sleep());
            break;
        case 6:
            body.set_position({uniform(2.0F, 23.0F), uniform(1.0F, 6.0F),
                               uniform(2.0F, 23.0F)});
            break;
        case 7:
            body.set_sleeping(false);
            break;
        default:
            body.apply_central_impulse({0.0F, 5.0F, 0.0F});
            break;
        }
    }

    std::uint32_t state_{2463534242U};
    std::vector<RigidBodyHandle> crates_;
    StaticBodyHandle platform_{};
    std::uint32_t units_{};
};

} // namespace

std::unique_ptr<Scenario> make_churn() {
    return std::make_unique<Churn>();
}

} // namespace voxel::bench
