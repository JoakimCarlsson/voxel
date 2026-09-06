#include "renderer/voxel_pass_vulkan.hpp"

#include "renderer/shaders_vulkan.hpp"
#include "renderer/voxel_constants.hpp"

#if defined(__clang__)
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wnullability-completeness"
#pragma clang diagnostic ignored "-Wnullability-extension"
#pragma clang diagnostic ignored "-Wmissing-field-initializers"
#pragma clang diagnostic ignored "-Wunused-parameter"
#endif
#include <vk_mem_alloc.h>
#if defined(__clang__)
#pragma clang diagnostic pop
#endif

#include <algorithm>
#include <array>
#include <bit>
#include <cstddef>
#include <cstring>
#include <stdexcept>
#include <string>
#include <vector>

namespace voxel {

static_assert(std::endian::native == std::endian::little);

namespace {

constexpr std::uint32_t max_grids = 64;
constexpr VkDeviceSize palette_bytes =
    VoxelGrid::palette_size * sizeof(std::array<float, 4>);

void require(VkResult result, const char* message) {
    if (result != VK_SUCCESS) {
        throw std::runtime_error{std::string{message} + " (VkResult " +
                                 std::to_string(result) + ")"};
    }
}

[[nodiscard]] VkDeviceSize voxel_buffer_bytes(const VoxelGrid& grid) noexcept {
    const std::size_t count = grid.materials().size();
    return std::max<std::size_t>((count + 3) / 4 * 4, 4);
}

struct HostBuffer {
    VkBuffer buffer{};
    VmaAllocation allocation{};
};

[[nodiscard]] HostBuffer create_host_buffer(VmaAllocator allocator,
                                            VkDeviceSize size,
                                            vk::BufferUsageFlagBits usage) {
    const VkBufferCreateInfo buffer_info =
        vk::BufferCreateInfo{{}, size, usage, vk::SharingMode::eExclusive};

    VmaAllocationCreateInfo allocation_info{};
    allocation_info.usage = VMA_MEMORY_USAGE_AUTO;
    allocation_info.flags =
        VMA_ALLOCATION_CREATE_HOST_ACCESS_SEQUENTIAL_WRITE_BIT;

    HostBuffer result{};
    require(vmaCreateBuffer(allocator, &buffer_info, &allocation_info,
                            &result.buffer, &result.allocation, nullptr),
            "Could not create a voxel pass buffer");
    return result;
}

void write_host_buffer(VmaAllocator allocator, VmaAllocation allocation,
                       const void* data, VkDeviceSize size) {
    require(vmaCopyMemoryToAllocation(allocator, data, allocation, 0, size),
            "Could not upload to a voxel pass buffer");
}

} // namespace

VoxelPassVulkan::VoxelPassVulkan(const RendererVulkanInterop& renderer)
    : device_{renderer.device}, allocator_{renderer.allocator} {
    try {
        initialize();
    } catch (...) {
        cleanup();
        throw;
    }
}

VoxelPassVulkan::~VoxelPassVulkan() {
    cleanup();
}

void VoxelPassVulkan::initialize() {
    const std::array bindings{
        vk::DescriptorSetLayoutBinding{0, vk::DescriptorType::eUniformBuffer, 1,
                                       vk::ShaderStageFlagBits::eFragment},
        vk::DescriptorSetLayoutBinding{1, vk::DescriptorType::eStorageBuffer, 1,
                                       vk::ShaderStageFlagBits::eFragment},
        vk::DescriptorSetLayoutBinding{2, vk::DescriptorType::eStorageBuffer, 1,
                                       vk::ShaderStageFlagBits::eFragment},
    };
    set_layout_ = device_.createDescriptorSetLayout(
        vk::DescriptorSetLayoutCreateInfo{{}, bindings});

    const vk::PushConstantRange push_range{vk::ShaderStageFlagBits::eFragment,
                                           0, sizeof(GridPushConstants)};
    pipeline_layout_ = device_.createPipelineLayout(
        vk::PipelineLayoutCreateInfo{{}, 1, &set_layout_, 1, &push_range});

    const std::array pool_sizes{
        vk::DescriptorPoolSize{vk::DescriptorType::eUniformBuffer, max_grids},
        vk::DescriptorPoolSize{vk::DescriptorType::eStorageBuffer,
                               max_grids * 2},
    };
    descriptor_pool_ =
        device_.createDescriptorPool(vk::DescriptorPoolCreateInfo{
            vk::DescriptorPoolCreateFlagBits::eFreeDescriptorSet, max_grids,
            pool_sizes});

    const HostBuffer frame =
        create_host_buffer(allocator_, sizeof(FrameUniforms),
                           vk::BufferUsageFlagBits::eUniformBuffer);
    frame_buffer_ = frame.buffer;
    frame_allocation_ = frame.allocation;
}

void VoxelPassVulkan::create_pipeline(vk::Format color_format,
                                      vk::Format depth_format) {
    const vk::ShaderModule vertex_module =
        device_.createShaderModule(vk::ShaderModuleCreateInfo{
            {}, sizeof(shaders::fullscreen_vert), shaders::fullscreen_vert});
    const vk::ShaderModule fragment_module = device_.createShaderModule(
        vk::ShaderModuleCreateInfo{{},
                                   sizeof(shaders::voxel_raymarch_frag),
                                   shaders::voxel_raymarch_frag});

    const std::array stages{
        vk::PipelineShaderStageCreateInfo{
            {}, vk::ShaderStageFlagBits::eVertex, vertex_module, "main"},
        vk::PipelineShaderStageCreateInfo{
            {}, vk::ShaderStageFlagBits::eFragment, fragment_module, "main"},
    };
    const vk::PipelineVertexInputStateCreateInfo vertex_input{};
    const vk::PipelineInputAssemblyStateCreateInfo input_assembly{
        {}, vk::PrimitiveTopology::eTriangleList};
    const vk::PipelineViewportStateCreateInfo viewport{
        {}, 1, nullptr, 1, nullptr};
    vk::PipelineRasterizationStateCreateInfo rasterization{};
    rasterization.polygonMode = vk::PolygonMode::eFill;
    rasterization.cullMode = vk::CullModeFlagBits::eNone;
    rasterization.frontFace = vk::FrontFace::eCounterClockwise;
    rasterization.lineWidth = 1.0F;
    const vk::PipelineMultisampleStateCreateInfo multisample{
        {}, vk::SampleCountFlagBits::e1};
    vk::PipelineDepthStencilStateCreateInfo depth_stencil{};
    depth_stencil.depthTestEnable = VK_TRUE;
    depth_stencil.depthWriteEnable = VK_TRUE;
    depth_stencil.depthCompareOp = vk::CompareOp::eGreater;
    vk::PipelineColorBlendAttachmentState blend_attachment{};
    blend_attachment.colorWriteMask =
        vk::ColorComponentFlagBits::eR | vk::ColorComponentFlagBits::eG |
        vk::ColorComponentFlagBits::eB | vk::ColorComponentFlagBits::eA;
    const vk::PipelineColorBlendStateCreateInfo blend{
        {}, VK_FALSE, vk::LogicOp::eCopy, 1, &blend_attachment};
    const std::array dynamic_states{vk::DynamicState::eViewport,
                                    vk::DynamicState::eScissor};
    const vk::PipelineDynamicStateCreateInfo dynamic{{}, dynamic_states};
    const vk::PipelineRenderingCreateInfo rendering{0, 1, &color_format,
                                                    depth_format};

    const vk::GraphicsPipelineCreateInfo pipeline_info{{},
                                                       stages,
                                                       &vertex_input,
                                                       &input_assembly,
                                                       nullptr,
                                                       &viewport,
                                                       &rasterization,
                                                       &multisample,
                                                       &depth_stencil,
                                                       &blend,
                                                       &dynamic,
                                                       pipeline_layout_,
                                                       nullptr,
                                                       0,
                                                       nullptr,
                                                       -1,
                                                       &rendering};

    const auto result = device_.createGraphicsPipeline(nullptr, pipeline_info);
    device_.destroyShaderModule(vertex_module);
    device_.destroyShaderModule(fragment_module);
    if (result.result != vk::Result::eSuccess) {
        throw std::runtime_error{"Could not create the voxel pipeline"};
    }
    pipeline_ = result.value;
    pipeline_color_format_ = color_format;
    pipeline_depth_format_ = depth_format;
}

void VoxelPassVulkan::destroy_pipeline() noexcept {
    if (device_ && pipeline_) {
        device_.destroyPipeline(pipeline_);
    }
    pipeline_ = nullptr;
    pipeline_color_format_ = vk::Format::eUndefined;
    pipeline_depth_format_ = vk::Format::eUndefined;
}

VoxelPassVulkan::GridResources&
VoxelPassVulkan::acquire(VoxelGridHandle handle, const VoxelGrid& grid) {
    for (GridResources& resources : grids_) {
        if (resources.handle == handle) {
            return resources;
        }
    }
    if (grids_.size() >= max_grids) {
        throw std::runtime_error{"The voxel pass supports at most 64 grids"};
    }

    GridResources resources{};
    resources.handle = handle;
    const HostBuffer voxels =
        create_host_buffer(allocator_, voxel_buffer_bytes(grid),
                           vk::BufferUsageFlagBits::eStorageBuffer);
    resources.voxel_buffer = voxels.buffer;
    resources.voxel_allocation = voxels.allocation;
    const HostBuffer palette = create_host_buffer(
        allocator_, palette_bytes, vk::BufferUsageFlagBits::eStorageBuffer);
    resources.palette_buffer = palette.buffer;
    resources.palette_allocation = palette.allocation;
    resources.descriptor_set =
        device_
            .allocateDescriptorSets(vk::DescriptorSetAllocateInfo{
                descriptor_pool_, 1, &set_layout_})
            .front();

    const vk::DescriptorBufferInfo frame_info{vk::Buffer{frame_buffer_}, 0,
                                              sizeof(FrameUniforms)};
    const vk::DescriptorBufferInfo voxel_info{
        vk::Buffer{resources.voxel_buffer}, 0, VK_WHOLE_SIZE};
    const vk::DescriptorBufferInfo palette_info{
        vk::Buffer{resources.palette_buffer}, 0, VK_WHOLE_SIZE};
    const std::array writes{
        vk::WriteDescriptorSet{resources.descriptor_set, 0, 0, 1,
                               vk::DescriptorType::eUniformBuffer, nullptr,
                               &frame_info},
        vk::WriteDescriptorSet{resources.descriptor_set, 1, 0, 1,
                               vk::DescriptorType::eStorageBuffer, nullptr,
                               &voxel_info},
        vk::WriteDescriptorSet{resources.descriptor_set, 2, 0, 1,
                               vk::DescriptorType::eStorageBuffer, nullptr,
                               &palette_info},
    };
    device_.updateDescriptorSets(writes, {});

    grids_.push_back(resources);
    return grids_.back();
}

void VoxelPassVulkan::upload(GridResources& resources, const VoxelGrid& grid) {
    const std::span<const MaterialId> materials = grid.materials();
    std::vector<std::uint8_t> packed(voxel_buffer_bytes(grid), 0);
    std::memcpy(packed.data(), materials.data(), materials.size());
    write_host_buffer(allocator_, resources.voxel_allocation, packed.data(),
                      packed.size());

    std::array<std::array<float, 4>, VoxelGrid::palette_size> palette{};
    const std::span<const Material> source = grid.palette();
    for (std::size_t index = 0; index < palette.size(); ++index) {
        const Color color = source[index].color;
        palette[index] = {color.r, color.g, color.b, 1.0F};
    }
    write_host_buffer(allocator_, resources.palette_allocation, palette.data(),
                      palette_bytes);
    resources.uploaded_version = grid.version();
}

void VoxelPassVulkan::release(GridResources& resources) noexcept {
    if (device_ && resources.descriptor_set) {
        static_cast<void>(vkFreeDescriptorSets(
            static_cast<VkDevice>(device_),
            static_cast<VkDescriptorPool>(descriptor_pool_), 1,
            reinterpret_cast<const VkDescriptorSet*>(
                &resources.descriptor_set)));
    }
    if (allocator_ != nullptr && resources.voxel_buffer != nullptr) {
        vmaDestroyBuffer(allocator_, resources.voxel_buffer,
                         resources.voxel_allocation);
    }
    if (allocator_ != nullptr && resources.palette_buffer != nullptr) {
        vmaDestroyBuffer(allocator_, resources.palette_buffer,
                         resources.palette_allocation);
    }
    resources = GridResources{};
}

void VoxelPassVulkan::release_unused() noexcept {
    for (GridResources& resources : grids_) {
        if (!resources.used_this_frame) {
            release(resources);
        }
    }
    std::erase_if(grids_, [](const GridResources& resources) {
        return !resources.handle.valid();
    });
}

void VoxelPassVulkan::record(const RecordContext& context,
                             const RenderFrame& frame) {
    for (GridResources& resources : grids_) {
        resources.used_this_frame = false;
    }
    if (!frame.camera.has_value() || frame.grids.empty()) {
        release_unused();
        return;
    }
    if (context.color_format != pipeline_color_format_ ||
        context.depth_format != pipeline_depth_format_) {
        destroy_pipeline();
        create_pipeline(context.color_format, context.depth_format);
    }

    const FrameUniforms uniforms = make_frame_uniforms(frame);
    write_host_buffer(allocator_, frame_allocation_, &uniforms,
                      sizeof(uniforms));

    const vk::CommandBuffer command_buffer = context.command_buffer;
    command_buffer.bindPipeline(vk::PipelineBindPoint::eGraphics, pipeline_);
    command_buffer.setViewport(
        0, vk::Viewport{0.0F, 0.0F, static_cast<float>(context.extent.width),
                        static_cast<float>(context.extent.height), 0.0F, 1.0F});
    command_buffer.setScissor(0, vk::Rect2D{{0, 0}, context.extent});

    for (const RenderGrid& render_grid : frame.grids) {
        const VoxelGrid& grid = *render_grid.grid;
        GridResources& resources = acquire(render_grid.handle, grid);
        resources.used_this_frame = true;
        if (resources.uploaded_version != grid.version()) {
            upload(resources, grid);
        }
        const GridPushConstants constants = make_grid_push_constants(grid);
        command_buffer.bindDescriptorSets(vk::PipelineBindPoint::eGraphics,
                                          pipeline_layout_, 0,
                                          resources.descriptor_set, {});
        command_buffer.pushConstants(pipeline_layout_,
                                     vk::ShaderStageFlagBits::eFragment, 0,
                                     sizeof(constants), &constants);
        command_buffer.draw(3, 1, 0, 0);
    }
    release_unused();
}

void VoxelPassVulkan::cleanup() noexcept {
    if (device_) {
        static_cast<void>(vkDeviceWaitIdle(static_cast<VkDevice>(device_)));
    }
    for (GridResources& resources : grids_) {
        release(resources);
    }
    grids_.clear();
    if (allocator_ != nullptr && frame_buffer_ != nullptr) {
        vmaDestroyBuffer(allocator_, frame_buffer_, frame_allocation_);
    }
    frame_buffer_ = nullptr;
    frame_allocation_ = nullptr;
    destroy_pipeline();
    if (device_ && descriptor_pool_) {
        device_.destroyDescriptorPool(descriptor_pool_);
    }
    descriptor_pool_ = nullptr;
    if (device_ && pipeline_layout_) {
        device_.destroyPipelineLayout(pipeline_layout_);
    }
    pipeline_layout_ = nullptr;
    if (device_ && set_layout_) {
        device_.destroyDescriptorSetLayout(set_layout_);
    }
    set_layout_ = nullptr;
}

} // namespace voxel
