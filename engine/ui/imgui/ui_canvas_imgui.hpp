#pragma once

#include "drivers/vulkan/renderer_vulkan.hpp"

#include <unordered_map>
#include <vector>
#include <voxel/ui_canvas.hpp>

namespace voxel {

class UiCanvasImgui final : public ui::Canvas {
  public:
    explicit UiCanvasImgui(const RendererVulkanInterop& renderer);
    ~UiCanvasImgui() override;

    UiCanvasImgui(const UiCanvasImgui&) = delete;
    UiCanvasImgui& operator=(const UiCanvasImgui&) = delete;

    void push_clip(const Rect2& rect) override;
    void pop_clip() override;

    void fill_rect(const Rect2& rect, ui::Color4 color,
                   float corner_radius) override;
    void stroke_rect(const Rect2& rect, ui::Color4 color,
                     ui::Stroke stroke) override;
    void fill_texture_rect(const Rect2& rect, ui::TextureId texture,
                           const Rect2& uv, ui::Color4 modulate) override;
    void draw_line(ui::Segment segment, ui::Color4 color, float width) override;
    void draw_text(Vec2 position, std::string_view text, float font_size,
                   ui::Color4 color) override;

    [[nodiscard]] Vec2 measure_text(std::string_view text,
                                    float font_size) const override;
    [[nodiscard]] ui::FontMetrics metrics(float font_size) const override;

    [[nodiscard]] ui::TextureId create_texture(const Image& image) override;
    void destroy_texture(ui::TextureId texture) override;

  private:
    struct Texture {
        vk::Image image;
        vk::ImageView view;
        vk::Sampler sampler;
        VmaAllocation_T* allocation{};
        vk::DescriptorSet descriptor;
    };

    void destroy(Texture& texture) noexcept;

    vk::Device device_{};
    vk::PhysicalDevice physical_device_{};
    vk::Queue queue_{};
    std::uint32_t queue_family_{};
    VmaAllocator_T* allocator_{};
    vk::CommandPool pool_{};
    std::unordered_map<ui::TextureId, Texture> textures_;
};

} // namespace voxel
