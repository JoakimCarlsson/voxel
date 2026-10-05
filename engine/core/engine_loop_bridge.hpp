#pragma once

#include <cstddef>
#include <cstdint>

/**
 * The boundary to the Rust core crate: the run options of a command line and
 * the frame clock of the engine loop. The structs mirror those in
 * `engine/rust/voxel_native/src/ffi/engine_loop.rs`.
 */
extern "C" {

/** A caller-owned byte buffer Rust writes into. */
struct VoxelLoopBuffer {
    std::uint8_t* data;
    std::size_t capacity;
    std::size_t length;
};

/** The timing of one frame. */
struct VoxelLoopFrameTiming {
    float delta_seconds;
    std::uint32_t padding;
    double elapsed_seconds;
    std::uint64_t frame_index;
};

/** The fixed steps a frame owes. */
struct VoxelLoopStepPlan {
    std::uint32_t steps;
    std::uint32_t consumed_single_steps;
    float alpha;
    std::uint32_t padding;
};

/**
 * @brief Parses length-prefixed command line arguments into encoded run
 * options; zero when the stream is malformed.
 */
std::uint32_t voxel_run_options_parse(const std::uint8_t* arguments,
                                      std::size_t length, VoxelLoopBuffer* out);
/** @brief Starts a frame clock; nonzero makes every frame a fixed delta. */
std::uint64_t voxel_frame_clock_create(std::uint32_t fixed);
/** @brief Drops a frame clock. */
void voxel_frame_clock_destroy(std::uint64_t clock);
/** @brief Begins a frame and writes its timing. */
void voxel_frame_clock_begin_frame(std::uint64_t clock,
                                   VoxelLoopFrameTiming* out);
/** @brief Returns the frames begun so far. */
std::uint64_t voxel_frame_clock_frames(std::uint64_t clock);
/**
 * @brief Decides how many fixed steps a frame owes; mode is 0 idle, 1 paused
 * with single_steps requested, 2 running.
 */
void voxel_frame_clock_plan_steps(std::uint64_t clock, float delta_seconds,
                                  float step, std::uint32_t max_steps,
                                  std::uint32_t mode,
                                  std::uint32_t single_steps,
                                  VoxelLoopStepPlan* out);

} // extern "C"

static_assert(sizeof(VoxelLoopBuffer) == 24);
static_assert(sizeof(VoxelLoopFrameTiming) == 24);
static_assert(sizeof(VoxelLoopStepPlan) == 16);
