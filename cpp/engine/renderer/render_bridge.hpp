#pragma once

#include "assets/vox_bridge.hpp"
#include "renderer/render_frame_bridge.hpp"

#include <cstddef>
#include <cstdint>

namespace voxel {

/*
 * The boundary to the Rust renderer. A renderer is named by a nonzero token,
 * never a pointer; the device, the swapchain or offscreen image, the world
 * passes, the interface pass and the Dear ImGui pass stay in Rust. Every call
 * takes scalars or pointers to caller-owned memory that Rust reads or fills
 * during the call and never keeps; variable-sized results come back through
 * caller-sized buffers. The structs mirror those in
 * `engine/rust/voxel_native/src/ffi/render.rs`.
 */

/** Statuses of the renderer calls. */
inline constexpr std::int32_t render_status_ok = 0;
inline constexpr std::int32_t render_status_ready = 1;
inline constexpr std::int32_t render_status_create_failed = 2;
inline constexpr std::int32_t render_status_refused = 3;
inline constexpr std::int32_t render_status_buffer_too_small = 4;
inline constexpr std::int32_t render_status_panic = 0xFF00;
inline constexpr std::int32_t render_status_no_renderer = 0xFF01;

/** What one frame draws, as `DrawC`. */
struct RenderBridgeDraw {
    const RenderBridgeFrame* frame;
    float clear[4];
    std::uint32_t pixel_width;
    std::uint32_t pixel_height;
    std::uint32_t profiled;
    std::uint32_t reserved;
    std::uint64_t profile_frame;
};

/** The header of one profiled frame, as `ProfileC`. */
struct RenderBridgeProfile {
    std::uint64_t frame;
    std::uint32_t zone_count;
    std::uint32_t counter_count;
};

/** One GPU zone, as `ZoneC`; the name is a range of the names buffer. */
struct RenderBridgeZone {
    std::uint32_t name_offset;
    std::uint32_t name_length;
    std::int32_t parent;
    std::uint32_t reserved;
    double begin_ms;
    double duration_ms;
};

/** One GPU counter, as `CounterC`; the name is a range of the names buffer. */
struct RenderBridgeCounter {
    std::uint32_t name_offset;
    std::uint32_t name_length;
    double value;
};

static_assert(sizeof(RenderBridgeDraw) == 48);
static_assert(sizeof(RenderBridgeProfile) == 16);
static_assert(sizeof(RenderBridgeZone) == 32);
static_assert(sizeof(RenderBridgeCounter) == 16);

extern "C" {

/**
 * @brief Creates a renderer presenting to a window.
 * @param window Token of the window, as voxel_window_create wrote it.
 * @param width Drawable width in pixels.
 * @param height Drawable height in pixels.
 * @param token Receives the renderer token.
 * @param message Receives the reason on render_status_create_failed.
 * @return A status.
 */
std::int32_t voxel_renderer_create_window(std::uint64_t window,
                                          std::uint32_t width,
                                          std::uint32_t height,
                                          std::uint64_t* token,
                                          VoxelVoxBuffer* message);
/**
 * @brief Creates a renderer drawing into an offscreen image.
 * @param width Image width in pixels.
 * @param height Image height in pixels.
 * @param token Receives the renderer token.
 * @param message Receives the reason on render_status_create_failed.
 * @return A status.
 */
std::int32_t voxel_renderer_create_headless(std::uint32_t width,
                                            std::uint32_t height,
                                            std::uint64_t* token,
                                            VoxelVoxBuffer* message);
/** @brief Waits for the GPU and destroys a renderer. */
void voxel_renderer_destroy(std::uint64_t token);
/** @brief Selects vsync for a window's swapchain. */
std::int32_t voxel_renderer_set_vsync(std::uint64_t token,
                                      std::uint32_t enabled);
/** @brief Sets the world's render resolution in a window; zero follows the
 * swapchain. */
std::int32_t voxel_renderer_set_render_extent(std::uint64_t token,
                                              std::uint32_t width,
                                              std::uint32_t height);
/** @brief Configures the swapchain again before the next frame. */
std::int32_t voxel_renderer_request_resize(std::uint64_t token);
/** @brief Reads the next drawn frame back. */
std::int32_t voxel_renderer_request_capture(std::uint64_t token);
/** @brief Returns 1 while a capture is requested and not yet drawn. */
std::uint32_t voxel_renderer_capture_pending(std::uint64_t token);
/**
 * @brief Takes the captured frame.
 * @return render_status_ready with the size and RGBA8 pixels written,
 * render_status_ok when none is ready, or render_status_buffer_too_small with
 * the size and pixels->length written and the frame kept.
 */
std::int32_t voxel_renderer_take_capture(std::uint64_t token,
                                         std::uint32_t* width,
                                         std::uint32_t* height,
                                         VoxelVoxBuffer* pixels);
/** @brief Draws, captures when asked and presents one frame. */
std::int32_t voxel_renderer_draw(std::uint64_t token,
                                 const RenderBridgeDraw* draw);
/**
 * @brief Reads the device's memory use.
 * @param allocated Receives the bytes the allocations use.
 * @param reserved Receives the bytes the memory blocks reserve.
 * @return render_status_ready when written, render_status_ok when the backend
 * does not report it.
 */
std::int32_t voxel_renderer_memory(std::uint64_t token,
                                   std::uint64_t* allocated,
                                   std::uint64_t* reserved);
/** @brief Waits for the profiled frames in flight and keeps their profiles. */
std::int32_t voxel_renderer_finish_profile(std::uint64_t token);
/**
 * @brief Takes the oldest GPU profile read back.
 * @return render_status_ready with everything written, render_status_ok when
 * none is waiting, or render_status_buffer_too_small with the header and
 * names->length giving the sizes needed and the profile kept.
 */
std::int32_t voxel_renderer_take_profile(
    std::uint64_t token, RenderBridgeProfile* out, RenderBridgeZone* zones,
    std::uint32_t zone_capacity, RenderBridgeCounter* counters,
    std::uint32_t counter_capacity, VoxelVoxBuffer* names);

} // extern "C"

} // namespace voxel
