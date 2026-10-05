#pragma once

#include <cstddef>
#include <cstdint>

/**
 * The boundary to the Rust core crate: the run options of a command line and
 * the frame loop. The structs mirror those in
 * `engine/rust/voxel_native/src/ffi/engine_loop.rs`.
 */
extern "C" {

/** A caller-owned byte buffer Rust writes into. */
struct VoxelLoopBuffer {
    std::uint8_t* data;
    std::size_t capacity;
    std::size_t length;
};

/** What Io::value holds when a poll found no event. */
inline constexpr std::uint32_t loop_no_event = 0xFFFFFFFFU;

/** The steps the Rust frame loop asks the host to perform. */
enum class VoxelLoopOp : std::uint8_t {
    begin_profile_frame = 0,
    end_profile_frame = 1,
    begin_input_frame = 2,
    poll_event = 3,
    pump_dialogs = 4,
    drawable_size = 5,
    wait_event = 6,
    window_size = 7,
    set_viewport = 8,
    mouse_mode = 9,
    apply_mouse_mode = 10,
    wants_text_input = 11,
    set_text_input = 12,
    process_ui_events = 13,
    render_resolution = 14,
    physics_settings = 15,
    consume_single_steps = 16,
    begin_fixed_step = 17,
    game_fixed_update = 18,
    runtime_fixed_update = 19,
    step_physics = 20,
    physics_events = 21,
    ui_begin = 22,
    game_update = 23,
    runtime_update = 24,
    ui_layout = 25,
    ui_draw = 26,
    snapshot_counts = 27,
    structural_boundary = 28,
    resolve_transforms = 29,
    submit_audio = 30,
    build_render_frame = 31,
    snapshot_ui_draw = 32,
    record_counters = 33,
    reset_allocations = 34,
    submit_interface = 35,
    capture_pending = 36,
    request_capture = 37,
    draw = 38,
    take_capture = 39,
    save_screenshot = 40,
    frame_mark = 41,
    wants_exit = 42,
    request_resize = 43,
    finish = 44,
};

/** What the loop and the host pass each other for one op; mirrors
 * `voxel_core::Io`. */
struct VoxelLoopIo {
    float delta_seconds;
    float step_seconds;
    float alpha;
    float aspect_ratio;
    double elapsed_seconds;
    std::uint64_t frame_index;
    std::uint32_t value;
    std::uint32_t physics_steps;
    std::int32_t width;
    std::int32_t height;
    std::int32_t extra_width;
    std::int32_t extra_height;
    std::uint32_t max_steps;
    std::uint32_t mode;
    std::uint32_t single_steps;
    std::uint32_t padding;
};

/** The run of the frame loop. */
struct VoxelLoopConfig {
    std::uint64_t screenshot_frame;
    std::uint64_t max_frames;
    std::uint64_t profile_warmup;
    std::int32_t width;
    std::int32_t height;
    std::uint32_t headless;
    std::uint32_t fixed_frame_time;
    std::uint32_t audible;
    std::uint32_t screenshot;
    std::uint32_t quit_after_screenshot;
    std::uint32_t padding;
};

/** Performs one op; returns nonzero when it failed. */
using VoxelLoopPerform = int (*)(void* user, std::uint32_t op, VoxelLoopIo* io);

/** The host of the frame loop. */
struct VoxelLoopHost {
    void* user;
    VoxelLoopPerform perform;
};

/**
 * @brief Parses length-prefixed command line arguments into encoded run
 * options; zero when the stream is malformed.
 */
std::uint32_t voxel_run_options_parse(const std::uint8_t* arguments,
                                      std::size_t length, VoxelLoopBuffer* out);
/**
 * @brief Runs the frame loop against a host. Returns 0 when it finished, 1
 * when the host failed an op and kept the reason, and 2 with message filled
 * when the loop failed itself.
 */
int voxel_frame_loop_run(const VoxelLoopConfig* config,
                         const VoxelLoopHost* host, VoxelLoopBuffer* message);

} // extern "C"

static_assert(sizeof(VoxelLoopBuffer) == 24);
static_assert(sizeof(VoxelLoopIo) == 72);
static_assert(sizeof(VoxelLoopConfig) == 56);
