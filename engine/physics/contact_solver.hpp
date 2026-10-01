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

/** Position and rotation change of a body over one solve. */
struct BodyDelta {
    Vec3 position{};
    Quat rotation{};
};

/** Step timing, gravity and softness parameters shared by all constraints in a
 * solve. */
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

/** Velocity and rotation centre of a static body that moves, such as a
 * kinematic platform. */
struct KinematicMotion {
    Vec3 velocity{};
    Vec3 angular_velocity{};
    Vec3 center{};
};

/** A dynamic body taking part in the solve and its slot in the body arrays. */
struct ActiveBody {
    RigidBody* body{};
    std::uint32_t slot{};
};

/** Everything one call to ContactSolver::solve reads and writes. */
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

/** Wall-clock time of each phase of the last solve, in milliseconds. */
struct SolverTimings {
    double prepare_ms{};
    double iterate_ms{};
    double store_ms{};
};

/** Soft step contact solver that bundles colour-graph contacts into SIMD lanes
 * and runs them in stages, optionally in parallel. */
class ContactSolver final {
  public:
    /**
     * @brief Solves all contacts for one step and writes velocities, poses,
     * impulses and deltas back.
     * @param inputs Contacts, bodies, colouring and parameters; contacts and
     * bodies are modified.
     */
    void solve(const SolverInputs& inputs);

    /**
     * @brief Reports the phase timings of the last solve.
     * @return Timings in milliseconds.
     */
    [[nodiscard]] const SolverTimings& timings() const noexcept {
        return timings_;
    }

    /**
     * @brief Sets the preferred SIMD width.
     * @param lanes Zero or at least 8 prefers eight lanes when the CPU supports
     * it; any other value selects four.
     */
    void set_lane_preference(std::uint32_t lanes) noexcept {
        lane_preference_ = lanes;
    }
    /**
     * @brief Reports the SIMD width used by the last solve.
     * @return Four or eight.
     */
    [[nodiscard]] std::uint32_t lanes() const noexcept {
        return lanes_;
    }

  private:
    /** Per-body integration inputs: pose, mass properties, applied loads and
     * damping factors. */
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

    /** The kinds of work a stage performs. */
    enum class StageKind : std::uint8_t {
        IntegrateVelocities,
        WarmStart,
        SolveBiased,
        IntegratePositions,
        SolveRelax,
        Restitution
    };

    /** A run of blocks of one kind over one colour or body range, executed
     * between barriers. */
    struct Stage {
        StageKind kind{};
        std::uint32_t color{};
        std::uint32_t begin{};
        std::uint32_t end{};
        std::uint32_t grain{};
        std::uint32_t blocks{};
    };

    /** Atomic counters tracking how many blocks of a stage have been claimed
     * and finished. */
    struct StageProgress {
        std::atomic<std::uint32_t> next{0};
        std::atomic<std::uint32_t> done{0};
    };

    /** A contact queued for preparation with its resolved body slots. */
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

    /**
     * @brief Fills the body state and property arrays from the active bodies.
     * @param inputs Solver inputs.
     */
    void build_bodies(const SolverInputs& inputs);
    /**
     * @brief Returns the slot of a static body, creating a read-only entry on
     * first use.
     * @param inputs Solver inputs holding the static motions.
     * @param fixed_index Index of the static body.
     * @return Its slot, or the dummy slot when the index is out of range.
     */
    [[nodiscard]] std::uint32_t read_only_static(const SolverInputs& inputs,
                                                 std::uint32_t fixed_index);
    /**
     * @brief Lists contacts colour by colour with their body slots.
     * @param inputs Solver inputs.
     */
    void collect_entries(const SolverInputs& inputs);
    /**
     * @brief Builds the scalar constraint of one contact and stores its
     * relative velocities in the manifold.
     * @param inputs Solver inputs.
     * @param entry Contact to prepare.
     * @param out Receives the constraint.
     */
    void prepare_entry(const SolverInputs& inputs, const Entry& entry,
                       ScalarConstraint& out) const;
    /**
     * @brief Prepares every constraint, in parallel when the pool is large
     * enough, and bundles them.
     * @param inputs Solver inputs.
     */
    void prepare_constraints(const SolverInputs& inputs);
    /**
     * @brief Sorts constraints by colour and packs each colour into SIMD
     * bundles; the overflow colour stays scalar.
     * @param inputs Solver inputs.
     */
    void bundle_colors(const SolverInputs& inputs);
    /**
     * @brief Builds the ordered stage list for every substep plus restitution
     * and resets stage progress.
     * @param context Step parameters.
     */
    void plan_stages(const SolverContext& context);
    /**
     * @brief Adds the overflow stage and one stage per colour for a constraint
     * kind.
     * @param kind Constraint stage kind.
     */
    void add_constraint_stages(StageKind kind);
    /**
     * @brief Appends a stage, ignoring empty ranges.
     * @param kind Kind of work.
     * @param color Colour index, or the overflow colour.
     * @param begin First item.
     * @param end One past the last item.
     * @param grain Items per block.
     */
    void add_stage(StageKind kind, std::uint32_t color, std::uint32_t begin,
                   std::uint32_t end, std::uint32_t grain);
#if defined(VOXEL_SIMD_WIDE8)
    /**
     * @brief Runs one constraint stage over eight-lane bundles with AVX2.
     * @param kind Constraint stage kind.
     * @param bundles Bundle storage.
     * @param begin First bundle.
     * @param end One past the last bundle.
     * @param states Body state array.
     * @param writable First slot that is not writable.
     * @param context Step parameters.
     */
    static void run_wide8(StageKind kind, Wide8Constraint* bundles,
                          std::uint32_t begin, std::uint32_t end,
                          solver::BodyState* states, std::uint32_t writable,
                          const SolverContext& context);
#endif
    /** Chooses four or eight lanes from the preference and CPU support. */
    void select_lanes() noexcept;
    /**
     * @brief Executes one block of a stage.
     * @param stage Stage to run.
     * @param block Block index within the stage.
     * @param context Step parameters.
     */
    void run_block(const Stage& stage, std::uint32_t block,
                   const SolverContext& context);
    /**
     * @brief Runs all stages, spread over the pool when there are enough
     * contacts.
     * @param context Step parameters.
     * @param pool Worker pool, or null to run on the calling thread.
     */
    void run_stages(const SolverContext& context, TaskPool* pool);
    /**
     * @brief Writes impulses, velocities, poses and deltas back to contacts and
     * bodies.
     * @param inputs Solver inputs.
     */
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
