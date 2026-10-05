#include "renderer/ui_bridge.hpp"

#include <vector>

namespace voxel {

bool ui_sync_atlas(std::uint64_t renderer, ui::FontAtlas& font) {
    if (!font.dirty()) {
        return true;
    }
    const Image& image = font.image();
    if (image.empty() || image.pixels.size() < image.expected_bytes()) {
        return false;
    }
    const std::int32_t status =
        voxel_ui_set_atlas(renderer, image.width, image.height,
                           image.pixels.data(), image.expected_bytes());
    if (status == 0) {
        font.clear_dirty();
    }
    return status == 0;
}

ui::TextureId ui_create_texture(std::uint64_t renderer, const Image& image) {
    if (image.empty() || image.pixels.size() < image.expected_bytes()) {
        return ui::no_texture;
    }
    std::uint64_t id = 0;
    const std::int32_t status = voxel_ui_create_texture(
        renderer, image.width, image.height, image.pixels.data(),
        image.expected_bytes(), &id);
    return status == 0 ? id : ui::no_texture;
}

void ui_destroy_texture(std::uint64_t renderer, ui::TextureId texture) {
    if (texture != ui::no_texture) {
        static_cast<void>(voxel_ui_destroy_texture(renderer, texture));
    }
}

bool ui_submit_draw_data(std::uint64_t renderer, const ui::DrawData& data,
                         std::uint32_t width, std::uint32_t height) {
    std::vector<UiWireCommand> commands;
    commands.reserve(data.commands.size());
    for (const ui::DrawCommand& draw : data.commands) {
        commands.push_back(
            UiWireCommand{draw.texture,
                          {draw.clip.left(), draw.clip.top(), draw.clip.right(),
                           draw.clip.bottom()},
                          draw.first_index,
                          draw.index_count});
    }
    const UiWireFrame frame{data.vertices.data(),
                            data.indices.data(),
                            commands.data(),
                            static_cast<std::uint32_t>(data.vertices.size()),
                            static_cast<std::uint32_t>(data.indices.size()),
                            static_cast<std::uint32_t>(commands.size()),
                            width,
                            height,
                            0};
    return voxel_ui_submit(renderer, &frame) == 0;
}

} // namespace voxel
