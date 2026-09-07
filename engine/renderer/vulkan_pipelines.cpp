#include "renderer/vulkan_pipelines.hpp"

#include "core/debug_lines.hpp"
#include "renderer/shaders_vulkan.hpp"

#include <array>
#include <cstddef>
#include <stdexcept>
#include <vector>

namespace voxel {

namespace {

[[nodiscard]] vk::ShaderModule
create_module(vk::Device device, std::span<const std::uint32_t> spirv) {
    return device.createShaderModule(vk::ShaderModuleCreateInfo{
        {}, spirv.size() * sizeof(std::uint32_t), spirv.data()});
}

} // namespace

vk::Pipeline create_fullscreen_pipeline(vk::Device device,
                                        const FullscreenPipelineDesc& desc) {
    const vk::ShaderModule vertex_module =
        create_module(device, shaders::fullscreen_vert);
    const vk::ShaderModule fragment_module =
        create_module(device, desc.fragment_spirv);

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
    depth_stencil.depthTestEnable = desc.depth_test ? VK_TRUE : VK_FALSE;
    depth_stencil.depthWriteEnable = desc.depth_test ? VK_TRUE : VK_FALSE;
    depth_stencil.depthCompareOp = vk::CompareOp::eAlways;

    std::vector<vk::PipelineColorBlendAttachmentState> blend_attachments(
        desc.color_formats.size());
    for (auto& attachment : blend_attachments) {
        attachment.colorWriteMask =
            vk::ColorComponentFlagBits::eR | vk::ColorComponentFlagBits::eG |
            vk::ColorComponentFlagBits::eB | vk::ColorComponentFlagBits::eA;
    }
    const vk::PipelineColorBlendStateCreateInfo blend{
        {}, VK_FALSE, vk::LogicOp::eCopy, blend_attachments};
    const std::array dynamic_states{vk::DynamicState::eViewport,
                                    vk::DynamicState::eScissor};
    const vk::PipelineDynamicStateCreateInfo dynamic{{}, dynamic_states};
    const vk::PipelineRenderingCreateInfo rendering{0, desc.color_formats,
                                                    desc.depth_format};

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
                                                       desc.layout,
                                                       nullptr,
                                                       0,
                                                       nullptr,
                                                       -1,
                                                       &rendering};

    const auto result = device.createGraphicsPipeline(nullptr, pipeline_info);
    device.destroyShaderModule(vertex_module);
    device.destroyShaderModule(fragment_module);
    if (result.result != vk::Result::eSuccess) {
        throw std::runtime_error{"Could not create a fullscreen pipeline"};
    }
    return result.value;
}

vk::Pipeline create_line_pipeline(vk::Device device,
                                  const LinePipelineDesc& desc) {
    const vk::ShaderModule vertex_module =
        create_module(device, desc.vertex_spirv);
    const vk::ShaderModule fragment_module =
        create_module(device, desc.fragment_spirv);

    const std::array stages{
        vk::PipelineShaderStageCreateInfo{
            {}, vk::ShaderStageFlagBits::eVertex, vertex_module, "main"},
        vk::PipelineShaderStageCreateInfo{
            {}, vk::ShaderStageFlagBits::eFragment, fragment_module, "main"},
    };
    const vk::VertexInputBindingDescription binding{
        0, sizeof(DebugVertex), vk::VertexInputRate::eVertex};
    const std::array attributes{
        vk::VertexInputAttributeDescription{0, 0, vk::Format::eR32G32B32Sfloat,
                                            offsetof(DebugVertex, position)},
        vk::VertexInputAttributeDescription{1, 0, vk::Format::eR32G32B32Sfloat,
                                            offsetof(DebugVertex, color)},
    };
    const vk::PipelineVertexInputStateCreateInfo vertex_input{
        {}, binding, attributes};
    const vk::PipelineInputAssemblyStateCreateInfo input_assembly{
        {}, vk::PrimitiveTopology::eLineList};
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
    depth_stencil.depthWriteEnable = VK_FALSE;
    depth_stencil.depthCompareOp = vk::CompareOp::eGreater;

    std::vector<vk::PipelineColorBlendAttachmentState> blend_attachments(
        desc.color_formats.size());
    for (auto& attachment : blend_attachments) {
        attachment.colorWriteMask =
            vk::ColorComponentFlagBits::eR | vk::ColorComponentFlagBits::eG |
            vk::ColorComponentFlagBits::eB | vk::ColorComponentFlagBits::eA;
    }
    const vk::PipelineColorBlendStateCreateInfo blend{
        {}, VK_FALSE, vk::LogicOp::eCopy, blend_attachments};
    const std::array dynamic_states{vk::DynamicState::eViewport,
                                    vk::DynamicState::eScissor};
    const vk::PipelineDynamicStateCreateInfo dynamic{{}, dynamic_states};
    const vk::PipelineRenderingCreateInfo rendering{0, desc.color_formats,
                                                    desc.depth_format};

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
                                                       desc.layout,
                                                       nullptr,
                                                       0,
                                                       nullptr,
                                                       0,
                                                       &rendering};
    const vk::ResultValue<vk::Pipeline> result =
        device.createGraphicsPipeline(nullptr, pipeline_info);
    device.destroyShaderModule(fragment_module);
    device.destroyShaderModule(vertex_module);
    if (result.result != vk::Result::eSuccess) {
        throw std::runtime_error{"Could not create the debug line pipeline"};
    }
    return result.value;
}

vk::Pipeline create_grid_pipeline(vk::Device device,
                                  const GridPipelineDesc& desc) {
    const vk::ShaderModule vertex_module =
        create_module(device, desc.vertex_spirv);
    const vk::ShaderModule fragment_module =
        create_module(device, desc.fragment_spirv);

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
    rasterization.cullMode = vk::CullModeFlagBits::eFront;
    rasterization.frontFace = vk::FrontFace::eCounterClockwise;
    rasterization.lineWidth = 1.0F;
    const vk::PipelineMultisampleStateCreateInfo multisample{
        {}, vk::SampleCountFlagBits::e1};
    vk::PipelineDepthStencilStateCreateInfo depth_stencil{};
    depth_stencil.depthTestEnable = VK_TRUE;
    depth_stencil.depthWriteEnable = VK_TRUE;
    depth_stencil.depthCompareOp = vk::CompareOp::eGreater;

    std::vector<vk::PipelineColorBlendAttachmentState> blend_attachments(
        desc.color_formats.size());
    for (auto& attachment : blend_attachments) {
        attachment.colorWriteMask =
            vk::ColorComponentFlagBits::eR | vk::ColorComponentFlagBits::eG |
            vk::ColorComponentFlagBits::eB | vk::ColorComponentFlagBits::eA;
    }
    const vk::PipelineColorBlendStateCreateInfo blend{
        {}, VK_FALSE, vk::LogicOp::eCopy, blend_attachments};
    const std::array dynamic_states{vk::DynamicState::eViewport,
                                    vk::DynamicState::eScissor};
    const vk::PipelineDynamicStateCreateInfo dynamic{{}, dynamic_states};
    const vk::PipelineRenderingCreateInfo rendering{0, desc.color_formats,
                                                    desc.depth_format};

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
                                                       desc.layout,
                                                       nullptr,
                                                       0,
                                                       nullptr,
                                                       -1,
                                                       &rendering};

    const vk::ResultValue<vk::Pipeline> result =
        device.createGraphicsPipeline(nullptr, pipeline_info);
    device.destroyShaderModule(fragment_module);
    device.destroyShaderModule(vertex_module);
    if (result.result != vk::Result::eSuccess) {
        throw std::runtime_error{"Could not create the voxel grid pipeline"};
    }
    return result.value;
}

vk::Pipeline create_compute_pipeline(vk::Device device,
                                     vk::PipelineLayout layout,
                                     std::span<const std::uint32_t> spirv) {
    const vk::ShaderModule module = create_module(device, spirv);
    const vk::PipelineShaderStageCreateInfo stage{
        {}, vk::ShaderStageFlagBits::eCompute, module, "main"};
    const vk::ComputePipelineCreateInfo info{{}, stage, layout};
    const auto result = device.createComputePipeline(nullptr, info);
    device.destroyShaderModule(module);
    if (result.result != vk::Result::eSuccess) {
        throw std::runtime_error{"Could not create a compute pipeline"};
    }
    return result.value;
}

vk::DescriptorSetLayout
create_storage_image_layout(vk::Device device, std::uint32_t binding_count,
                            vk::ShaderStageFlags stages) {
    std::vector<vk::DescriptorSetLayoutBinding> bindings;
    bindings.reserve(binding_count);
    for (std::uint32_t binding = 0; binding < binding_count; ++binding) {
        bindings.emplace_back(binding, vk::DescriptorType::eStorageImage, 1,
                              stages);
    }
    return device.createDescriptorSetLayout(
        vk::DescriptorSetLayoutCreateInfo{{}, bindings});
}

vk::DescriptorPool create_storage_image_pool(vk::Device device,
                                             std::uint32_t set_count,
                                             std::uint32_t images_per_set) {
    const vk::DescriptorPoolSize size{vk::DescriptorType::eStorageImage,
                                      set_count * images_per_set};
    return device.createDescriptorPool(
        vk::DescriptorPoolCreateInfo{{}, set_count, 1, &size});
}

void write_storage_images(vk::Device device, vk::DescriptorSet set,
                          std::span<const vk::ImageView> views) {
    std::vector<vk::DescriptorImageInfo> infos;
    infos.reserve(views.size());
    for (const vk::ImageView view : views) {
        infos.emplace_back(nullptr, view, vk::ImageLayout::eGeneral);
    }
    std::vector<vk::WriteDescriptorSet> writes;
    writes.reserve(views.size());
    for (std::uint32_t binding = 0; binding < infos.size(); ++binding) {
        writes.emplace_back(set, binding, 0, 1,
                            vk::DescriptorType::eStorageImage, &infos[binding]);
    }
    device.updateDescriptorSets(writes, {});
}

void image_barrier(vk::CommandBuffer command_buffer,
                   const ImageBarrier& barrier) {
    const vk::ImageMemoryBarrier memory_barrier{
        barrier.src_access,
        barrier.dst_access,
        barrier.old_layout,
        barrier.new_layout,
        VK_QUEUE_FAMILY_IGNORED,
        VK_QUEUE_FAMILY_IGNORED,
        barrier.image,
        vk::ImageSubresourceRange{barrier.aspect, 0, 1, 0, 1}};
    command_buffer.pipelineBarrier(barrier.src_stage, barrier.dst_stage, {}, {},
                                   {}, memory_barrier);
}

std::uint32_t group_count(std::uint32_t size,
                          std::uint32_t local_size) noexcept {
    return (size + local_size - 1) / local_size;
}

} // namespace voxel
