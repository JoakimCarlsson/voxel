#pragma once

#include <cstddef>
#include <cstdint>

/**
 * The boundary to the Rust diagnostic crate: interned names, the frame
 * recorder, the zone scopes of the calling thread, and capture reading,
 * statistics and trace export. The structs mirror those in
 * `engine/rust/voxel_native/src/ffi/profile.rs`.
 */
extern "C" {

/** A caller-owned byte buffer Rust writes into. */
struct VoxelProfileBuffer {
    std::uint8_t* data;
    std::size_t capacity;
    std::size_t length;
};

/** A zone as the capture holds it. */
struct VoxelProfileZone {
    std::uint32_t name;
    std::int32_t parent;
    double begin_ms;
    double duration_ms;
};

/** A counter as the capture holds it. */
struct VoxelProfileCounter {
    std::uint32_t name;
    std::uint32_t padding;
    double value;
};

/** @brief Interns a name and returns its stable id. */
std::uint32_t voxel_profile_intern(const std::uint8_t* data,
                                   std::size_t length);

/** @brief Creates a capture file; a token, or zero with message set. */
std::uint64_t voxel_profiler_create(const std::uint8_t* path,
                                    std::size_t length,
                                    VoxelProfileBuffer* message);
/** @brief Finishes a recorder, unbinds it and drops it. */
void voxel_profiler_destroy(std::uint64_t profiler);
/** @brief Binds a recorder to the calling thread; zero unbinds. */
void voxel_profiler_bind(std::uint64_t profiler);
/** @brief Opens the startup frame. */
void voxel_profiler_begin_startup(std::uint64_t profiler);
/** @brief Opens a frame. */
void voxel_profiler_begin_frame(std::uint64_t profiler, std::uint64_t index,
                                std::uint32_t warmup);
/** @brief Closes the open frame. */
void voxel_profiler_end_frame(std::uint64_t profiler);
/** @brief Writes any frame waiting for GPU data and closes the file. */
void voxel_profiler_finish(std::uint64_t profiler);

/** @brief Begins a zone on this thread; returns the value to end it with. */
std::int32_t voxel_profile_scope_begin(std::uint32_t name);
/** @brief Ends a zone begun by voxel_profile_scope_begin. */
void voxel_profile_scope_end(std::int32_t zone);
/** @brief Reopens a suspended zone. */
void voxel_profile_zone_resume(std::int32_t zone);
/** @brief Closes a zone temporarily, adding to its duration. */
void voxel_profile_zone_suspend(std::int32_t zone, double elapsed_ms);
/** @brief Milliseconds since this thread's open frame began. */
double voxel_profile_now_ms();
/** @brief Reports whether a recorder has a frame open on this thread. */
std::uint32_t voxel_profile_recording();
/** @brief Reports whether a recorder is bound to this thread. */
std::uint32_t voxel_profile_bound();
/** @brief Records a counter in the open frame. */
void voxel_profile_counter(std::uint32_t name, double value);
/** @brief Labels this thread in captured worker zones. */
void voxel_profile_thread_name(std::uint32_t name);
/** @brief The most recent frame number of this thread's recorder. */
std::uint64_t voxel_profile_frame_index();
/** @brief Holds the open frame for GPU results. */
void voxel_profile_expect_gpu();
/** @brief Delivers GPU results to the frame awaiting them. */
void voxel_profile_submit_gpu(std::uint64_t frame,
                              const VoxelProfileZone* zones,
                              std::size_t zone_count,
                              const VoxelProfileCounter* counters,
                              std::size_t counter_count);

/** @brief Creates a capture reader keeping at most frame_limit frames. */
std::uint64_t voxel_profile_reader_create(std::size_t frame_limit);
/** @brief Drops a capture reader. */
void voxel_profile_reader_destroy(std::uint64_t reader);
/** @brief Parses appended capture bytes. */
void voxel_profile_reader_feed(std::uint64_t reader, const std::uint8_t* data,
                               std::size_t length);
/** @brief Discards the capture, pending text and error. */
void voxel_profile_reader_clear(std::uint64_t reader);
/** @brief Writes the parse error, empty when none. */
void voxel_profile_reader_error(std::uint64_t reader, VoxelProfileBuffer* out);
/** @brief Reports whether a valid header was read. */
std::uint32_t voxel_profile_reader_has_header(std::uint64_t reader);
/**
 * @brief Writes the changes made since they were last taken; they wait when
 * the buffer is too small.
 */
void voxel_profile_reader_events(std::uint64_t reader, VoxelProfileBuffer* out);
/** @brief Summarises an encoded capture; zero when it cannot be decoded. */
std::uint32_t voxel_profile_summarize(const std::uint8_t* capture,
                                      std::size_t length, std::size_t first,
                                      std::size_t count,
                                      VoxelProfileBuffer* out);
/** @brief Exports an encoded capture as trace JSON; zero when it cannot be
 * decoded. */
std::uint32_t voxel_profile_trace(const std::uint8_t* capture,
                                  std::size_t length, VoxelProfileBuffer* out);

} // extern "C"

static_assert(sizeof(VoxelProfileBuffer) == 24);
static_assert(sizeof(VoxelProfileZone) == 24);
static_assert(sizeof(VoxelProfileCounter) == 16);
