#pragma once

#include "drivers/vulkan/renderer_vulkan.hpp"
#include "renderer/vulkan_buffers.hpp"
#include "ui/draw_list.hpp"

#include <cstdint>
#include <unordered_map>
#include <vulkan/vulkan.hpp>

struct VmaAllocator_T;
struct VmaAllocation_T;

namespace voxel {

class UiRendererVulkan final {
  public:
    explicit UiRendererVulkan(const RendererVulkanInterop& renderer);
    ~UiRendererVulkan();

    UiRendererVulkan(const UiRendererVulkan&) = delete;
    UiRendererVulkan& operator=(const UiRendererVulkan&) = delete;

    void record(vk::CommandBuffer command_buffer, vk::Extent2D extent,
                const ui::DrawData& data, ui::FontAtlas& font);

    [[nodiscard]] ui::TextureId create_texture(const Image& image);
    void destroy_texture(ui::TextureId texture);

  private:
    struct Texture {
        vk::Image image;
        vk::ImageView view;
        VmaAllocation_T* allocation{};
        vk::DescriptorSet set;
        std::uint32_t width{};
        std::uint32_t height{};
    };

    void cleanup() noexcept;
    void ensure_pipeline(vk::Format color_format);
    [[nodiscard]] Texture make_texture(const Image& image);
    void upload(Texture& texture, const Image& image);
    void destroy(Texture& texture) noexcept;
    void sync_atlas(ui::FontAtlas& font);

    vk::Device device_{};
    vk::Queue queue_{};
    std::uint32_t queue_family_{};
    VmaAllocator_T* allocator_{};
    vk::CommandPool pool_{};
    vk::Sampler sampler_{};
    vk::DescriptorSetLayout set_layout_{};
    vk::DescriptorPool descriptors_{};
    vk::PipelineLayout layout_{};
    vk::Pipeline pipeline_{};
    vk::Format color_format_{vk::Format::eUndefined};
    vk::Format target_format_{vk::Format::eUndefined};
    vk::Format depth_format_{vk::Format::eUndefined};
    HostBuffer vertices_{};
    HostBuffer indices_{};
    std::uint32_t vertex_capacity_{};
    std::uint32_t index_capacity_{};
    Texture atlas_{};
    std::unordered_map<ui::TextureId, Texture> textures_;
    ui::TextureId next_texture_{1};
};

class UiCanvasVulkan final : public ui::DrawCanvas {
  public:
    UiCanvasVulkan(ui::FontAtlas& font, UiRendererVulkan& renderer);

    [[nodiscard]] ui::TextureId create_texture(const Image& image) override;
    void destroy_texture(ui::TextureId texture) override;

  private:
    UiRendererVulkan* renderer_{};
};

} // namespace voxel
