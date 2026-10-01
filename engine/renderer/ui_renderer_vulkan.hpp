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

/** Draws interface draw data with the engine's 2D pipeline, owning its
 * textures, the font atlas image and the vertex and index buffers. */
class UiRendererVulkan final {
  public:
    /** @brief Creates the command pool, sampler, descriptor pool and pipeline
     * layout from the renderer's device; cleans up and rethrows on failure. */
    explicit UiRendererVulkan(const RendererVulkanInterop& renderer);
    /** @brief Waits for the device to idle and releases every owned object. */
    ~UiRendererVulkan();

    /** Not copyable: owns Vulkan handles. */
    UiRendererVulkan(const UiRendererVulkan&) = delete;
    /** Not copy-assignable: owns Vulkan handles. */
    UiRendererVulkan& operator=(const UiRendererVulkan&) = delete;

    /**
     * @brief Uploads the draw data and records its clipped indexed draws,
     * binding each command's texture or the font atlas. The font atlas is
     * synchronised first; empty draw data records nothing.
     */
    void record(vk::CommandBuffer command_buffer, vk::Extent2D extent,
                const ui::DrawData& data, ui::FontAtlas& font);

    /**
     * @brief Uploads an RGBA image as a sampled texture.
     * @return Its id, or ui::no_texture when the image is empty or has too few
     * pixels.
     */
    [[nodiscard]] ui::TextureId create_texture(const Image& image);
    /** @brief Waits for the device to idle and releases the texture; unknown
     * ids are ignored. */
    void destroy_texture(ui::TextureId texture);

  private:
    /** A sampled RGBA image with its view, allocation, descriptor set and size.
     */
    struct Texture {
        vk::Image image;
        vk::ImageView view;
        VmaAllocation_T* allocation{};
        vk::DescriptorSet set;
        std::uint32_t width{};
        std::uint32_t height{};
    };

    /** @brief Waits for the device to idle and destroys every texture, buffer,
     * pipeline and descriptor object that exists. */
    void cleanup() noexcept;
    /** @brief Creates the interface pipeline, or recreates it when the colour
     * format differs from the current one. */
    void ensure_pipeline(vk::Format color_format);
    /** @brief Creates the image, view and descriptor set for a texture of the
     * image's size without uploading pixels. */
    [[nodiscard]] Texture make_texture(const Image& image);
    /** @brief Copies the image pixels into the texture through a staging buffer
     * and waits for the transfer to finish. */
    void upload(Texture& texture, const Image& image);
    /** @brief Frees the texture's descriptor set, view and image and resets it
     * to empty. */
    void destroy(Texture& texture) noexcept;
    /** @brief Recreates the atlas texture when the font image size changed and
     * uploads it when missing or dirty. */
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

/** A draw canvas that creates and destroys textures through a UiRendererVulkan.
 */
class UiCanvasVulkan final : public ui::DrawCanvas {
  public:
    /** @brief Creates a canvas drawing with the font atlas and backed by the
     * renderer, which must outlive it. */
    UiCanvasVulkan(ui::FontAtlas& font, UiRendererVulkan& renderer);

    /** @brief Forwards to UiRendererVulkan::create_texture. */
    [[nodiscard]] ui::TextureId create_texture(const Image& image) override;
    /** @brief Forwards to UiRendererVulkan::destroy_texture. */
    void destroy_texture(ui::TextureId texture) override;

  private:
    UiRendererVulkan* renderer_{};
};

} // namespace voxel
