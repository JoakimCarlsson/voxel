#pragma once

#include "core/slot_map.hpp"
#include "core/task_pool.hpp"
#include "physics/constraint_graph.hpp"
#include "physics/contact.hpp"
#include "physics/solver_types.hpp"

#include <atomic>
#include <cstdint>
#include <memory>
#include <span>
#include <vector>
#include <voxel/math.hpp>
#include <voxel/rigid_body.hpp>

namespace voxel {

struct BodyDelta {
    Vec3 position{};
    Quat rotation{};
};

struct SolverContext {
    float dt{};
    float inv_dt{};
    float h{};
    float inv_h{};
    std::uint32_t substeps{};
    Vec3 gravity{};
    Softness contact_softness{};
    Softness static_softness{};
    float push_out_speed{};
    float restitution_threshold{};
    float linear_slop{};
};

struct KinematicMotion {
    Vec3 velocity{};
    Vec3 angular_velocity{};
    Vec3 center{};
};

struct ActiveBody {
    RigidBody* body{};
    std::uint32_t slot{};
};

struct SolverInputs {
    std::span<Contact> contacts;
    std::span<const std::span<const std::uint32_t>> colors;
    std::span<const std::uint32_t> body_local;
    std::span<const ActiveBody> active_bodies;
    std::span<const KinematicMotion> static_motions;
    std::span<BodyDelta> deltas;
    SolverContext context{};
    TaskPool* pool{};
};

struct SolverTimings {
    double prepare_ms{};
    double iterate_ms{};
    double store_ms{};
};

class ContactSolver final {
  public:
    void solve(const SolverInputs& inputs);

    [[nodiscard]] const SolverTimings& timings() const noexcept {
        return timings_;
    }

    void set_lane_preference(std::uint32_t lanes) noexcept {
        lane_preference_ = lanes;
    }
    [[nodiscard]] std::uint32_t lanes() const noexcept {
        return lanes_;
    }

  private:
    struct BodyProps {
        Vec3 center{};
        float inverse_mass{};
        Basis inverse_inertia{Basis{} * 0.0F};
        Quat rotation{};
        Vec3 force{};
        Vec3 torque{};
        float linear_damping{};
        float angular_damping{};
    };

    enum class StageKind : std::uint8_t {
        IntegrateVelocities,
        WarmStart,
        SolveBiased,
        IntegratePositions,
        SolveRelax,
        Restitution
    };

    struct Stage {
        StageKind kind{};
        std::uint32_t color{};
        std::uint32_t begin{};
        std::uint32_t end{};
        std::uint32_t grain{};
        std::uint32_t blocks{};
    };

    struct StageProgress {
        std::atomic<std::uint32_t> next{0};
        std::atomic<std::uint32_t> done{0};
    };

    struct Entry {
        std::uint32_t contact{};
        std::uint32_t body_a{};
        std::uint32_t body_b{};
        bool b_fixed{};
    };

    using Wide4Constraint = solver::ContactConstraint<simd::FloatW>;
#if defined(VOXEL_SIMD_WIDE8)
    using Wide8Constraint = solver::ContactConstraint<simd::FloatW8>;
#endif
    using ScalarConstraint = solver::ContactConstraint<float>;

    void build_bodies(const SolverInputs& inputs);
    [[nodiscard]] std::uint32_t read_only_static(const SolverInputs& inputs,
                                                 std::uint32_t fixed_index);
    void collect_entries(const SolverInputs& inputs);
    void prepare_entry(const SolverInputs& inputs, const Entry& entry,
                       ScalarConstraint& out) const;
    void prepare_constraints(const SolverInputs& inputs);
    void bundle_colors(const SolverInputs& inputs);
    void plan_stages(const SolverContext& context);
    void add_constraint_stages(StageKind kind);
    void add_stage(StageKind kind, std::uint32_t color, std::uint32_t begin,
                   std::uint32_t end, std::uint32_t grain);
#if defined(VOXEL_SIMD_WIDE8)
    static void run_wide8(StageKind kind, Wide8Constraint* bundles,
                          std::uint32_t begin, std::uint32_t end,
                          solver::BodyState* states, std::uint32_t writable,
                          const SolverContext& context);
#endif
    void select_lanes() noexcept;
    void run_block(const Stage& stage, std::uint32_t block,
                   const SolverContext& context);
    void run_stages(const SolverContext& context, TaskPool* pool);
    void store_results(const SolverInputs& inputs);

    std::vector<solver::BodyState> states_;
    std::vector<BodyProps> props_;
    std::vector<std::uint32_t> static_lookup_;
    std::uint32_t writable_count_{};
    std::uint32_t dummy_index_{};
    std::vector<Entry> entries_;
    std::vector<std::uint8_t> colors_;
    std::vector<ScalarConstraint> scalars_;
    std::vector<std::uint32_t> overflow_;
    std::vector<std::uint32_t> order_;
    std::vector<Wide4Constraint> wide4_;
#if defined(VOXEL_SIMD_WIDE8)
    std::vector<Wide8Constraint> wide8_;
#endif
    std::uint32_t lane_preference_{0};
    std::uint32_t lanes_{4};
    std::array<std::uint32_t, graph_color_count + 1> color_start_{};
    std::array<std::uint32_t, graph_color_count> color_begin_{};
    std::array<std::uint32_t, graph_color_count> color_end_{};
    std::vector<Stage> stages_;
    std::unique_ptr<StageProgress[]> progress_;
    std::size_t progress_capacity_{};
    SolverTimings timings_{};
};

} // namespace voxel
