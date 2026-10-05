#pragma once

#include "ui/draw_list.hpp"
#include "ui/font/font_atlas.hpp"

#include <cstddef>
#include <cstdint>
#include <voxel/image.hpp>

namespace voxel {

/*
 * The boundary to the Rust interface pass. The control tree, its draw list and
 * the font atlas stay in C++; each frame the draw data crosses as plain arrays
 * that Rust reads during the call and never keeps, and atlas and texture pixels
 * cross when they change. The structs mirror those in
 * `engine/rust/voxel_native/src/ffi/ui_wire.rs`. A renderer is named by the
 * nonzero token the Rust side handed out. Every call returns zero on success.
 */

/** One run of indices under one clip rectangle and texture, as
 * `UiCommandC`. */
struct UiWireCommand {
    std::uint64_t texture;
    float clip[4];
    std::uint32_t first_index;
    std::uint32_t index_count;
};

/** One frame of interface draw data, as `UiFrameC`. The vertices are the
 * `ui::DrawVertex` array itself. */
struct UiWireFrame {
    const ui::DrawVertex* vertices;
    const std::uint32_t* indices;
    const UiWireCommand* commands;
    std::uint32_t vertex_count;
    std::uint32_t index_count;
    std::uint32_t command_count;
    std::uint32_t width;
    std::uint32_t height;
    std::uint32_t reserved;
};

static_assert(sizeof(ui::DrawVertex) == 48);
static_assert(offsetof(ui::DrawVertex, position) == 0);
static_assert(offsetof(ui::DrawVertex, uv) == 8);
static_assert(offsetof(ui::DrawVertex, rect_center) == 16);
static_assert(offsetof(ui::DrawVertex, rect_half) == 24);
static_assert(offsetof(ui::DrawVertex, color) == 32);
static_assert(offsetof(ui::DrawVertex, radius) == 36);
static_assert(offsetof(ui::DrawVertex, stroke) == 40);
static_assert(offsetof(ui::DrawVertex, mode) == 44);
static_assert(sizeof(UiWireCommand) == 32);
static_assert(sizeof(UiWireFrame) == 48);

extern "C" {

/** Replaces the font atlas pixels with a `width` by `height` RGBA image of
 * `length` bytes, recreating the texture when its size changed. */
std::int32_t voxel_ui_set_atlas(std::uint64_t renderer, std::uint32_t width,
                                std::uint32_t height,
                                const std::uint8_t* pixels,
                                std::uint64_t length);
/** Uploads an RGBA image as a texture, writing its nonzero id to `id`. */
std::int32_t voxel_ui_create_texture(std::uint64_t renderer,
                                     std::uint32_t width, std::uint32_t height,
                                     const std::uint8_t* pixels,
                                     std::uint64_t length, std::uint64_t* id);
/** Releases a texture; unknown ids are ignored. */
std::int32_t voxel_ui_destroy_texture(std::uint64_t renderer, std::uint64_t id);
/** Hands over the frame's draw data, drawn in the swapchain pass after the tone
 * map. An empty frame draws nothing. */
std::int32_t voxel_ui_submit(std::uint64_t renderer, const UiWireFrame* frame);
}

/**
 * @brief Uploads the font atlas when it changed since the last call and marks
 * it uploaded.
 * @return False when the Rust side rejected the pixels.
 */
[[nodiscard]] bool ui_sync_atlas(std::uint64_t renderer, ui::FontAtlas& font);

/**
 * @brief Uploads an image as a texture of the renderer.
 * @return Its id, or ui::no_texture when the image is empty, has too few
 * pixels or the upload failed.
 */
[[nodiscard]] ui::TextureId ui_create_texture(std::uint64_t renderer,
                                              const Image& image);

/** @brief Releases a texture created by ui_create_texture. */
void ui_destroy_texture(std::uint64_t renderer, ui::TextureId texture);

/**
 * @brief Converts the draw data to the wire structs and submits it.
 * @param width Target width in window pixels, which the clip rectangles are in.
 * @param height Target height in window pixels.
 * @return False when the Rust side rejected the frame.
 */
[[nodiscard]] bool ui_submit_draw_data(std::uint64_t renderer,
                                       const ui::DrawData& data,
                                       std::uint32_t width,
                                       std::uint32_t height);

} // namespace voxel
