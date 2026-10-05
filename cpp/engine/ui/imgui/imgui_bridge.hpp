#pragma once

#include <cstddef>
#include <cstdint>

struct ImDrawData;

namespace voxel {

/*
 * The boundary to the Rust Dear ImGui pass. Dear ImGui stays in C++; each frame
 * its draw lists cross as plain arrays that Rust reads during the call and
 * never keeps, and its textures cross through the `ImTextureData` protocol
 * (create, update the changed box, destroy). The structs mirror those in
 * `engine/rust/voxel_native/src/ffi/ui_wire.rs`. A renderer is named by the
 * nonzero token the Rust side handed out. Every call returns zero on success.
 * Texture ids are the `ImTextureID` values Dear ImGui stores in its commands.
 */

/** One triangle draw of a list, as `ImguiCommandC`. */
struct ImguiWireCommand {
    float clip[4];
    std::uint64_t texture;
    std::uint32_t vertex_offset;
    std::uint32_t index_offset;
    std::uint32_t element_count;
    std::uint32_t reserved;
};

/** One `ImDrawList`, as `ImguiListC`. */
struct ImguiWireList {
    const void* vertices;
    const void* indices;
    const ImguiWireCommand* commands;
    std::uint32_t vertex_count;
    std::uint32_t index_count;
    std::uint32_t command_count;
    std::uint32_t index_size;
};

/** One Dear ImGui frame, as `ImguiFrameC`. */
struct ImguiWireFrame {
    float display_pos[2];
    float display_size[2];
    float framebuffer_scale[2];
    const ImguiWireList* lists;
    std::uint32_t list_count;
    std::uint32_t width;
    std::uint32_t height;
    std::uint32_t reserved;
};

static_assert(sizeof(ImguiWireCommand) == 40);
static_assert(sizeof(ImguiWireList) == 40);
static_assert(sizeof(ImguiWireFrame) == 48);

extern "C" {

/** Creates a texture of `format` (0 RGBA32, 1 Alpha8) from all of `pixels`,
 * writing its nonzero id to `id`. */
std::int32_t
voxel_imgui_create_texture(std::uint64_t renderer, std::uint32_t width,
                           std::uint32_t height, std::uint32_t format,
                           const std::uint8_t* pixels, std::uint64_t length,
                           std::uint64_t* id);
/** Writes the box at (`x`, `y`) of `width` by `height` texels into texture
 * `id` from `pixels`, the whole texture's pixels in `format`. */
std::int32_t voxel_imgui_update_texture(
    std::uint64_t renderer, std::uint64_t id, std::uint32_t format,
    std::uint32_t x, std::uint32_t y, std::uint32_t width, std::uint32_t height,
    const std::uint8_t* pixels, std::uint64_t length);
/** Releases a texture; unknown ids are ignored. */
std::int32_t voxel_imgui_destroy_texture(std::uint64_t renderer,
                                         std::uint64_t id);
/** Hands over the frame's draw data, drawn in the swapchain pass after the
 * interface pass. */
std::int32_t voxel_imgui_submit(std::uint64_t renderer,
                                const ImguiWireFrame* frame);
}

/** @brief Declares the renderer backend to the current Dear ImGui context:
 * sets `ImGuiBackendFlags_RendererHasTextures` and `RendererHasVtxOffset`.
 * Does nothing when Dear ImGui is not compiled in. */
void imgui_bridge_init();

/**
 * @brief Services the texture requests of @p data, converts its draw lists to
 * the wire structs and submits them: the whole renderer side of a Dear ImGui
 * frame.
 * @param width Target width in window pixels.
 * @param height Target height in window pixels.
 * @return False when a texture request or the submit failed. Null or empty draw
 * data succeeds and draws nothing.
 */
[[nodiscard]] bool imgui_submit_draw_data(std::uint64_t renderer,
                                          ImDrawData* data, std::uint32_t width,
                                          std::uint32_t height);

/** @brief Destroys every texture Dear ImGui holds in the renderer and marks it
 * destroyed, for shutdown before the renderer goes. */
void imgui_bridge_shutdown(std::uint64_t renderer);

} // namespace voxel
