#include "renderer/ui_renderer_vulkan.hpp"

#include "core/profiling.hpp"
#include "renderer/shaders_vulkan.hpp"
#include "renderer/vulkan_pipelines.hpp"

#include <algorithm>
#include <array>
#include <vk_mem_alloc.h>

namespace voxel {
namespace {

constexpr std::uint32_t max_textures = 256;

/** Colour and depth attachment formats the interface pipeline renders to. */
struct PipelineFormats {
    vk::Format color{vk::Format::eUndefined};
    vk::Format depth{vk::Format::eUndefined};
};

/** Vertex push constants mapping pixel coordinates to clip space. */
struct ScreenPush {
    float scale[2]{};
    float translate[2]{};
};

/** @brief Creates the interface pipeline: alpha blended triangles, no culling
 * or depth, dynamic viewport and scissor; throws on failure. */
[[nodiscard]] vk::Pipeline create_ui_pipeline(vk::Device device,
                                              vk::PipelineLayout layout,
                                              PipelineFormats formats) {
    const vk::ShaderModuleCreateInfo vertex_info{
        {}, sizeof(shaders::ui_vert), shaders::ui_vert};
    const vk::ShaderModuleCreateInfo fragment_info{
        {}, sizeof(shaders::ui_frag), shaders::ui_frag};
    const vk::ShaderModule vertex = device.createShaderModule(vertex_info);
    const vk::ShaderModule fragment = device.createShaderModule(fragment_info);

    const std::array stages{
        vk::PipelineShaderStageCreateInfo{
            {}, vk::ShaderStageFlagBits::eVertex, vertex, "main"},
        vk::PipelineShaderStageCreateInfo{
            {}, vk::ShaderStageFlagBits::eFragment, fragment, "main"}};

    const vk::VertexInputBindingDescription binding{
        0, sizeof(ui::DrawVertex), vk::VertexInputRate::eVertex};
    const std::array attributes{
        vk::VertexInputAttributeDescription{0, 0, vk::Format::eR32G32Sfloat,
                                            offsetof(ui::DrawVertex, position)},
        vk::VertexInputAttributeDescription{1, 0, vk::Format::eR32G32Sfloat,
                                            offsetof(ui::DrawVertex, uv)},
        vk::VertexInputAttributeDescription{
            2, 0, vk::Format::eR32G32Sfloat,
            offsetof(ui::DrawVertex, rect_center)},
        vk::VertexInputAttributeDescription{
            3, 0, vk::Format::eR32G32Sfloat,
            offsetof(ui::DrawVertex, rect_half)},
        vk::VertexInputAttributeDescription{4, 0, vk::Format::eR8G8B8A8Unorm,
                                            offsetof(ui::DrawVertex, color)},
        vk::VertexInputAttributeDescription{5, 0, vk::Format::eR32G32Sfloat,
                                            offsetof(ui::DrawVertex, radius)},
        vk::VertexInputAttributeDescription{6, 0, vk::Format::eR32Uint,
                                            offsetof(ui::DrawVertex, mode)}};

    const vk::PipelineVertexInputStateCreateInfo vertex_input{
        {}, binding, attributes};
    const vk::PipelineInputAssemblyStateCreateInfo assembly{
        {}, vk::PrimitiveTopology::eTriangleList};
    const vk::PipelineViewportStateCreateInfo viewport{
        {}, 1, nullptr, 1, nullptr};
    vk::PipelineRasterizationStateCreateInfo raster{};
    raster.polygonMode = vk::PolygonMode::eFill;
    raster.cullMode = vk::CullModeFlagBits::eNone;
    raster.frontFace = vk::FrontFace::eCounterClockwise;
    raster.lineWidth = 1.0F;
    const vk::PipelineMultisampleStateCreateInfo multisample{
        {}, vk::SampleCountFlagBits::e1};

    vk::PipelineColorBlendAttachmentState blend{};
    blend.blendEnable = VK_TRUE;
    blend.srcColorBlendFactor = vk::BlendFactor::eOne;
    blend.dstColorBlendFactor = vk::BlendFactor::eOneMinusSrcAlpha;
    blend.colorBlendOp = vk::BlendOp::eAdd;
    blend.srcAlphaBlendFactor = vk::BlendFactor::eOne;
    blend.dstAlphaBlendFactor = vk::BlendFactor::eOneMinusSrcAlpha;
    blend.alphaBlendOp = vk::BlendOp::eAdd;
    blend.colorWriteMask =
        vk::ColorComponentFlagBits::eR | vk::ColorComponentFlagBits::eG |
        vk::ColorComponentFlagBits::eB | vk::ColorComponentFlagBits::eA;
    const vk::PipelineColorBlendStateCreateInfo blending{
        {}, VK_FALSE, vk::LogicOp::eClear, blend};

    const std::array dynamic_states{vk::DynamicState::eViewport,
                                    vk::DynamicState::eScissor};
    const vk::PipelineDynamicStateCreateInfo dynamic{{}, dynamic_states};

    const std::array color_formats{formats.color};
    vk::PipelineRenderingCreateInfo rendering{};
    rendering.colorAttachmentCount = 1;
    rendering.pColorAttachmentFormats = color_formats.data();
    rendering.depthAttachmentFormat = formats.depth;

    vk::PipelineDepthStencilStateCreateInfo depth{};
    depth.depthTestEnable = VK_FALSE;
    depth.depthWriteEnable = VK_FALSE;

    vk::GraphicsPipelineCreateInfo info{};
    info.pNext = &rendering;
    info.setStages(stages);
    info.pVertexInputState = &vertex_input;
    info.pInputAssemblyState = &assembly;
    info.pViewportState = &viewport;
    info.pRasterizationState = &raster;
    info.pMultisampleState = &multisample;
    info.pDepthStencilState = &depth;
    info.pColorBlendState = &blending;
    info.pDynamicState = &dynamic;
    info.layout = layout;

    const vk::ResultValue<vk::Pipeline> made =
        device.createGraphicsPipeline(nullptr, info);
    device.destroyShaderModule(vertex);
    device.destroyShaderModule(fragment);
    if (made.result != vk::Result::eSuccess) {
        throw std::runtime_error{"failed to create the interface pipeline"};
    }
    return made.value;
}

} // namespace

UiRendererVulkan::UiRendererVulkan(const RendererVulkanInterop& renderer)
    : device_{renderer.device}, queue_{renderer.queue},
      queue_family_{renderer.queue_family}, allocator_{renderer.allocator},
      target_format_{renderer.color_format},
      depth_format_{renderer.depth_format} {
    try {
        pool_ = device_.createCommandPool(vk::CommandPoolCreateInfo{
            vk::CommandPoolCreateFlagBits::eTransient, queue_family_});

        vk::SamplerCreateInfo sampler_info{};
        sampler_info.magFilter = vk::Filter::eLinear;
        sampler_info.minFilter = vk::Filter::eLinear;
        sampler_info.addressModeU = vk::SamplerAddressMode::eClampToEdge;
        sampler_info.addressModeV = vk::SamplerAddressMode::eClampToEdge;
        sampler_info.addressModeW = vk::SamplerAddressMode::eClampToEdge;
        sampler_ = device_.createSampler(sampler_info);

        const vk::DescriptorSetLayoutBinding binding{
            0, vk::DescriptorType::eCombinedImageSampler, 1,
            vk::ShaderStageFlagBits::eFragment};
        set_layout_ = device_.createDescriptorSetLayout(
            vk::DescriptorSetLayoutCreateInfo{{}, binding});

        const vk::DescriptorPoolSize size{
            vk::DescriptorType::eCombinedImageSampler, max_textures};
        descriptors_ =
            device_.createDescriptorPool(vk::DescriptorPoolCreateInfo{
                vk::DescriptorPoolCreateFlagBits::eFreeDescriptorSet,
                max_textures, size});

        const vk::PushConstantRange push{vk::ShaderStageFlagBits::eVertex, 0,
                                         sizeof(ScreenPush)};
        layout_ = device_.createPipelineLayout(
            vk::PipelineLayoutCreateInfo{{}, set_layout_, push});
    } catch (...) {
        cleanup();
        throw;
    }
}

UiRendererVulkan::~UiRendererVulkan() {
    cleanup();
}

void UiRendererVulkan::cleanup() noexcept {
    if (!device_) {
        return;
    }
    static_cast<void>(vkDeviceWaitIdle(device_));
    for (auto& entry : textures_) {
        destroy(entry.second);
    }
    textures_.clear();
    destroy(atlas_);
    destroy_host_buffer(allocator_, vertices_);
    destroy_host_buffer(allocator_, indices_);
    if (pipeline_) {
        device_.destroyPipeline(pipeline_);
        pipeline_ = nullptr;
    }
    if (layout_) {
        device_.destroyPipelineLayout(layout_);
        layout_ = nullptr;
    }
    if (descriptors_) {
        device_.destroyDescriptorPool(descriptors_);
        descriptors_ = nullptr;
    }
    if (set_layout_) {
        device_.destroyDescriptorSetLayout(set_layout_);
        set_layout_ = nullptr;
    }
    if (sampler_) {
        device_.destroySampler(sampler_);
        sampler_ = nullptr;
    }
    if (pool_) {
        device_.destroyCommandPool(pool_);
        pool_ = nullptr;
    }
}

void UiRendererVulkan::destroy(Texture& texture) noexcept {
    if (texture.set) {
        const VkDescriptorSet raw = texture.set;
        static_cast<void>(vkFreeDescriptorSets(device_, descriptors_, 1, &raw));
    }
    if (texture.view) {
        device_.destroyImageView(texture.view);
    }
    if (texture.image) {
        vmaDestroyImage(allocator_, texture.image, texture.allocation);
    }
    texture = Texture{};
}

UiRendererVulkan::Texture UiRendererVulkan::make_texture(const Image& image) {
    Texture made;
    made.width = image.width;
    made.height = image.height;

    const vk::ImageCreateInfo info{{},
                                   vk::ImageType::e2D,
                                   vk::Format::eR8G8B8A8Unorm,
                                   vk::Extent3D{image.width, image.height, 1},
                                   1,
                                   1,
                                   vk::SampleCountFlagBits::e1,
                                   vk::ImageTiling::eOptimal,
                                   vk::ImageUsageFlagBits::eTransferDst |
                                       vk::ImageUsageFlagBits::eSampled,
                                   vk::SharingMode::eExclusive};
    VmaAllocationCreateInfo allocation{};
    allocation.usage = VMA_MEMORY_USAGE_AUTO;
    VkImage raw{};
    const auto native = static_cast<VkImageCreateInfo>(info);
    require_vk(vmaCreateImage(allocator_, &native, &allocation, &raw,
                              &made.allocation, nullptr),
               "failed to allocate an interface texture");
    made.image = raw;

    const vk::ImageSubresourceRange range{vk::ImageAspectFlagBits::eColor, 0, 1,
                                          0, 1};
    made.view = device_.createImageView(
        vk::ImageViewCreateInfo{{},
                                made.image,
                                vk::ImageViewType::e2D,
                                vk::Format::eR8G8B8A8Unorm,
                                {},
                                range});

    made.set = device_
                   .allocateDescriptorSets(
                       vk::DescriptorSetAllocateInfo{descriptors_, set_layout_})
                   .front();
    const vk::DescriptorImageInfo binding{
        sampler_, made.view, vk::ImageLayout::eShaderReadOnlyOptimal};
    device_.updateDescriptorSets(
        vk::WriteDescriptorSet{
            made.set, 0, 0, vk::DescriptorType::eCombinedImageSampler, binding},
        {});
    return made;
}

void UiRendererVulkan::upload(Texture& texture, const Image& image) {
    const auto bytes = static_cast<vk::DeviceSize>(image.expected_bytes());
    HostBuffer staging = create_host_buffer(
        allocator_, bytes, vk::BufferUsageFlagBits::eTransferSrc);
    write_host_buffer(allocator_, staging, image.pixels.data(), bytes);

    const vk::CommandBuffer command =
        device_
            .allocateCommandBuffers(vk::CommandBufferAllocateInfo{
                pool_, vk::CommandBufferLevel::ePrimary, 1})
            .front();
    command.begin(vk::CommandBufferBeginInfo{
        vk::CommandBufferUsageFlagBits::eOneTimeSubmit});

    const vk::ImageSubresourceRange range{vk::ImageAspectFlagBits::eColor, 0, 1,
                                          0, 1};
    image_barrier(command, ImageBarrier{texture.image,
                                        vk::ImageLayout::eUndefined,
                                        vk::ImageLayout::eTransferDstOptimal,
                                        vk::PipelineStageFlagBits::eTopOfPipe,
                                        {},
                                        vk::PipelineStageFlagBits::eTransfer,
                                        vk::AccessFlagBits::eTransferWrite});

    vk::BufferImageCopy region{};
    region.imageSubresource =
        vk::ImageSubresourceLayers{vk::ImageAspectFlagBits::eColor, 0, 0, 1};
    region.imageExtent = vk::Extent3D{image.width, image.height, 1};
    command.copyBufferToImage(staging.buffer, texture.image,
                              vk::ImageLayout::eTransferDstOptimal, region);

    image_barrier(command,
                  ImageBarrier{texture.image,
                               vk::ImageLayout::eTransferDstOptimal,
                               vk::ImageLayout::eShaderReadOnlyOptimal,
                               vk::PipelineStageFlagBits::eTransfer,
                               vk::AccessFlagBits::eTransferWrite,
                               vk::PipelineStageFlagBits::eFragmentShader,
                               vk::AccessFlagBits::eShaderRead});
    command.end();

    vk::SubmitInfo submit{};
    submit.commandBufferCount = 1;
    submit.pCommandBuffers = &command;
    queue_.submit(submit);
    queue_.waitIdle();
    device_.freeCommandBuffers(pool_, command);
    destroy_host_buffer(allocator_, staging);
}

ui::TextureId UiRendererVulkan::create_texture(const Image& image) {
    if (image.empty() || image.pixels.size() < image.expected_bytes()) {
        return ui::no_texture;
    }
    Texture made = make_texture(image);
    upload(made, image);
    const ui::TextureId id = next_texture_++;
    textures_.emplace(id, made);
    return id;
}

void UiRendererVulkan::destroy_texture(ui::TextureId texture) {
    const auto found = textures_.find(texture);
    if (found == textures_.end()) {
        return;
    }
    device_.waitIdle();
    destroy(found->second);
    textures_.erase(found);
}

void UiRendererVulkan::sync_atlas(ui::FontAtlas& font) {
    const Image& image = font.image();
    if (atlas_.image &&
        (atlas_.width != image.width || atlas_.height != image.height)) {
        device_.waitIdle();
        destroy(atlas_);
    }
    if (!atlas_.image) {
        atlas_ = make_texture(image);
        upload(atlas_, image);
        font.clear_dirty();
        return;
    }
    if (font.dirty()) {
        upload(atlas_, image);
        font.clear_dirty();
    }
}

void UiRendererVulkan::ensure_pipeline(vk::Format color_format) {
    if (pipeline_ && color_format_ == color_format) {
        return;
    }
    if (pipeline_) {
        device_.destroyPipeline(pipeline_);
        pipeline_ = nullptr;
    }
    pipeline_ = create_ui_pipeline(
        device_, layout_, PipelineFormats{color_format, depth_format_});
    color_format_ = color_format;
}

void UiRendererVulkan::record(vk::CommandBuffer command_buffer,
                              vk::Extent2D extent, const ui::DrawData& data,
                              ui::FontAtlas& font) {
    sync_atlas(font);
    if (data.empty()) {
        return;
    }
    VOXEL_PROFILE_FUNCTION;

    const auto vertex_bytes = static_cast<vk::DeviceSize>(
        data.vertices.size() * sizeof(ui::DrawVertex));
    const auto index_bytes = static_cast<vk::DeviceSize>(data.indices.size() *
                                                         sizeof(std::uint32_t));
    if (vertices_.size < vertex_bytes) {
        device_.waitIdle();
        destroy_host_buffer(allocator_, vertices_);
        vertices_ = create_host_buffer(allocator_, vertex_bytes * 2,
                                       vk::BufferUsageFlagBits::eVertexBuffer);
    }
    if (indices_.size < index_bytes) {
        device_.waitIdle();
        destroy_host_buffer(allocator_, indices_);
        indices_ = create_host_buffer(allocator_, index_bytes * 2,
                                      vk::BufferUsageFlagBits::eIndexBuffer);
    }
    write_host_buffer(allocator_, vertices_, data.vertices.data(),
                      vertex_bytes);
    write_host_buffer(allocator_, indices_, data.indices.data(), index_bytes);

    ensure_pipeline(target_format_);

    command_buffer.bindPipeline(vk::PipelineBindPoint::eGraphics, pipeline_);
    const vk::Viewport viewport{0.0F,
                                0.0F,
                                static_cast<float>(extent.width),
                                static_cast<float>(extent.height),
                                0.0F,
                                1.0F};
    command_buffer.setViewport(0, viewport);

    ScreenPush push{};
    push.scale[0] = 2.0F / static_cast<float>(extent.width);
    push.scale[1] = 2.0F / static_cast<float>(extent.height);
    push.translate[0] = -1.0F;
    push.translate[1] = -1.0F;
    command_buffer.pushConstants(layout_, vk::ShaderStageFlagBits::eVertex, 0,
                                 sizeof(ScreenPush), &push);

    const vk::DeviceSize zero = 0;
    command_buffer.bindVertexBuffers(0, vk::Buffer{vertices_.buffer}, zero);
    command_buffer.bindIndexBuffer(vk::Buffer{indices_.buffer}, 0,
                                   vk::IndexType::eUint32);

    for (const ui::DrawCommand& draw : data.commands) {
        if (draw.index_count == 0) {
            continue;
        }
        const Texture* bound = &atlas_;
        if (draw.texture != ui::no_texture) {
            const auto found = textures_.find(draw.texture);
            if (found != textures_.end()) {
                bound = &found->second;
            }
        }
        command_buffer.bindDescriptorSets(vk::PipelineBindPoint::eGraphics,
                                          layout_, 0, bound->set, {});

        const float left = std::max(draw.clip.left(), 0.0F);
        const float top = std::max(draw.clip.top(), 0.0F);
        const float right =
            std::min(draw.clip.right(), static_cast<float>(extent.width));
        const float bottom =
            std::min(draw.clip.bottom(), static_cast<float>(extent.height));
        if (right <= left || bottom <= top) {
            continue;
        }
        const vk::Rect2D scissor{
            vk::Offset2D{static_cast<std::int32_t>(left),
                         static_cast<std::int32_t>(top)},
            vk::Extent2D{static_cast<std::uint32_t>(right - left),
                         static_cast<std::uint32_t>(bottom - top)}};
        command_buffer.setScissor(0, scissor);
        command_buffer.drawIndexed(draw.index_count, 1, draw.first_index, 0, 0);
    }
}

UiCanvasVulkan::UiCanvasVulkan(ui::FontAtlas& font, UiRendererVulkan& renderer)
    : ui::DrawCanvas{font}, renderer_{&renderer} {}

ui::TextureId UiCanvasVulkan::create_texture(const Image& image) {
    return renderer_->create_texture(image);
}

void UiCanvasVulkan::destroy_texture(ui::TextureId texture) {
    renderer_->destroy_texture(texture);
}

} // namespace voxel
