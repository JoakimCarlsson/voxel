#include "renderer/particle_pass_vulkan.hpp"

#include "renderer/shaders_vulkan.hpp"
#include "renderer/vulkan_pipelines.hpp"

#include <algorithm>
#include <array>

namespace voxel {
namespace {

constexpr std::uint32_t light_group_size = 64;
constexpr std::uint32_t minimum_particles = 256;
constexpr std::uint32_t minimum_styles = 16;
constexpr std::uint32_t minimum_density = 64;
constexpr std::uint32_t buffer_bindings = 4;

} // namespace

ParticlePassVulkan::ParticlePassVulkan(vk::Device device,
                                       VmaAllocator_T* allocator,
                                       vk::DescriptorSetLayout frame_layout,
                                       vk::Format depth_format)
    : device_{device}, allocator_{allocator} {
    try {
        const vk::ShaderStageFlags stages = vk::ShaderStageFlagBits::eCompute |
                                            vk::ShaderStageFlagBits::eVertex |
                                            vk::ShaderStageFlagBits::eFragment;
        const std::array bindings{
            vk::DescriptorSetLayoutBinding{
                0, vk::DescriptorType::eStorageBuffer, 1, stages},
            vk::DescriptorSetLayoutBinding{
                1, vk::DescriptorType::eStorageBuffer, 1, stages},
            vk::DescriptorSetLayoutBinding{
                2, vk::DescriptorType::eStorageBuffer, 1, stages},
            vk::DescriptorSetLayoutBinding{
                3, vk::DescriptorType::eStorageBuffer, 1, stages},
            vk::DescriptorSetLayoutBinding{4, vk::DescriptorType::eStorageImage,
                                           1, stages},
        };
        set_layout_ = device_.createDescriptorSetLayout(
            vk::DescriptorSetLayoutCreateInfo{{}, bindings});
        const std::array pool_sizes{
            vk::DescriptorPoolSize{vk::DescriptorType::eStorageBuffer,
                                   buffer_bindings},
            vk::DescriptorPoolSize{vk::DescriptorType::eStorageImage, 1},
        };
        pool_ = device_.createDescriptorPool(
            vk::DescriptorPoolCreateInfo{{}, 1, pool_sizes});
        set_ = device_
                   .allocateDescriptorSets(
                       vk::DescriptorSetAllocateInfo{pool_, 1, &set_layout_})
                   .front();

        const std::array set_layouts{frame_layout, set_layout_};
        const vk::PushConstantRange compute_push{
            vk::ShaderStageFlagBits::eCompute, 0, sizeof(ParticlePush)};
        compute_layout_ = device_.createPipelineLayout(
            vk::PipelineLayoutCreateInfo{{}, set_layouts, compute_push});
        const vk::PushConstantRange draw_push{
            vk::ShaderStageFlagBits::eVertex |
                vk::ShaderStageFlagBits::eFragment,
            0, sizeof(ParticlePush)};
        draw_layout_ = device_.createPipelineLayout(
            vk::PipelineLayoutCreateInfo{{}, set_layouts, draw_push});
        light_pipeline_ = create_compute_pipeline(device_, compute_layout_,
                                                  shaders::particle_light_comp);
        draw_pipeline_ = create_particle_pipeline(
            device_, ParticlePipelineDesc{draw_layout_, shaders::particle_vert,
                                          shaders::particle_frag,
                                          RenderTargetsVulkan::particle_format,
                                          depth_format});

        particles_buffer_ = create_host_buffer(
            allocator_, sizeof(GpuParticle) * minimum_particles,
            vk::BufferUsageFlagBits::eStorageBuffer);
        styles_buffer_ = create_host_buffer(
            allocator_, sizeof(GpuParticleStyle) * minimum_styles,
            vk::BufferUsageFlagBits::eStorageBuffer);
        lighting_buffer_ = create_host_buffer(
            allocator_, sizeof(GpuParticleLighting) * minimum_particles,
            vk::BufferUsageFlagBits::eStorageBuffer);
        density_buffer_ =
            create_host_buffer(allocator_, sizeof(float) * minimum_density,
                               vk::BufferUsageFlagBits::eStorageBuffer);
        write_buffers();
    } catch (...) {
        cleanup();
        throw;
    }
}

ParticlePassVulkan::~ParticlePassVulkan() {
    cleanup();
}

void ParticlePassVulkan::cleanup() noexcept {
    destroy_host_buffer(allocator_, density_buffer_);
    destroy_host_buffer(allocator_, lighting_buffer_);
    destroy_host_buffer(allocator_, styles_buffer_);
    destroy_host_buffer(allocator_, particles_buffer_);
    for (vk::Pipeline* pipeline : {&draw_pipeline_, &light_pipeline_}) {
        if (device_ && *pipeline) {
            device_.destroyPipeline(*pipeline);
        }
        *pipeline = nullptr;
    }
    for (vk::PipelineLayout* layout : {&draw_layout_, &compute_layout_}) {
        if (device_ && *layout) {
            device_.destroyPipelineLayout(*layout);
        }
        *layout = nullptr;
    }
    if (device_ && pool_) {
        device_.destroyDescriptorPool(pool_);
    }
    pool_ = nullptr;
    set_ = nullptr;
    if (device_ && set_layout_) {
        device_.destroyDescriptorSetLayout(set_layout_);
    }
    set_layout_ = nullptr;
}

bool ParticlePassVulkan::grow(HostBuffer& buffer, VkDeviceSize required) {
    if (buffer.size >= required) {
        return false;
    }
    VkDeviceSize size = std::max(buffer.size, VkDeviceSize{1});
    while (size < required) {
        size += size / 2 + 1;
    }
    destroy_host_buffer(allocator_, buffer);
    buffer = create_host_buffer(allocator_, size,
                                vk::BufferUsageFlagBits::eStorageBuffer);
    return true;
}

void ParticlePassVulkan::write_buffers() {
    const std::array infos{
        vk::DescriptorBufferInfo{vk::Buffer{particles_buffer_.buffer}, 0,
                                 VK_WHOLE_SIZE},
        vk::DescriptorBufferInfo{vk::Buffer{styles_buffer_.buffer}, 0,
                                 VK_WHOLE_SIZE},
        vk::DescriptorBufferInfo{vk::Buffer{lighting_buffer_.buffer}, 0,
                                 VK_WHOLE_SIZE},
        vk::DescriptorBufferInfo{vk::Buffer{density_buffer_.buffer}, 0,
                                 VK_WHOLE_SIZE},
    };
    std::array<vk::WriteDescriptorSet, buffer_bindings> writes{};
    for (std::uint32_t binding = 0; binding < buffer_bindings; ++binding) {
        writes[binding] = vk::WriteDescriptorSet{
            set_,    binding,        0, 1, vk::DescriptorType::eStorageBuffer,
            nullptr, &infos[binding]};
    }
    device_.updateDescriptorSets(writes, {});
}

void ParticlePassVulkan::bind_targets(const RenderTargetsVulkan& targets) {
    const vk::DescriptorImageInfo position{nullptr, targets.position().view,
                                           vk::ImageLayout::eGeneral};
    device_.updateDescriptorSets(
        vk::WriteDescriptorSet{set_, 4, 0, 1, vk::DescriptorType::eStorageImage,
                               &position},
        {});
}

void ParticlePassVulkan::upload(const RenderFrame& frame) {
    build_particle_batch(frame, batch_);
    count_ = static_cast<std::uint32_t>(batch_.particles.size());
    push_ = make_particle_push(batch_);
    if (count_ == 0) {
        return;
    }
    bool changed = grow(particles_buffer_, sizeof(GpuParticle) * count_);
    changed =
        grow(lighting_buffer_, sizeof(GpuParticleLighting) * count_) || changed;
    changed =
        grow(styles_buffer_, sizeof(GpuParticleStyle) * batch_.styles.size()) ||
        changed;
    changed =
        grow(density_buffer_, sizeof(float) * batch_.volume.density.size()) ||
        changed;
    if (changed) {
        write_buffers();
    }
    write_host_buffer(allocator_, particles_buffer_, batch_.particles.data(),
                      sizeof(GpuParticle) * count_);
    write_host_buffer(allocator_, styles_buffer_, batch_.styles.data(),
                      sizeof(GpuParticleStyle) * batch_.styles.size());
    write_host_buffer(allocator_, density_buffer_, batch_.volume.density.data(),
                      sizeof(float) * batch_.volume.density.size());
}

void ParticlePassVulkan::record(const OffscreenContext& context,
                                const RenderTargetsVulkan& targets,
                                vk::DescriptorSet frame_set) {
    const vk::CommandBuffer command_buffer = context.command_buffer;
    const std::array sets{frame_set, set_};
    if (count_ > 0) {
        command_buffer.bindPipeline(vk::PipelineBindPoint::eCompute,
                                    light_pipeline_);
        command_buffer.bindDescriptorSets(vk::PipelineBindPoint::eCompute,
                                          compute_layout_, 0, sets, {});
        command_buffer.pushConstants(compute_layout_,
                                     vk::ShaderStageFlagBits::eCompute, 0,
                                     sizeof(ParticlePush), &push_);
        command_buffer.dispatch(group_count(count_, light_group_size), 1, 1);
    }
    command_buffer.pipelineBarrier(
        vk::PipelineStageFlagBits::eComputeShader |
            vk::PipelineStageFlagBits::eLateFragmentTests,
        vk::PipelineStageFlagBits::eVertexShader |
            vk::PipelineStageFlagBits::eFragmentShader |
            vk::PipelineStageFlagBits::eEarlyFragmentTests,
        {},
        vk::MemoryBarrier{vk::AccessFlagBits::eShaderWrite |
                              vk::AccessFlagBits::eDepthStencilAttachmentWrite,
                          vk::AccessFlagBits::eShaderRead |
                              vk::AccessFlagBits::eDepthStencilAttachmentRead},
        {}, {});

    const TargetImage& target = targets.particles();
    image_barrier(
        command_buffer,
        ImageBarrier{vk::Image{target.image}, vk::ImageLayout::eGeneral,
                     vk::ImageLayout::eColorAttachmentOptimal,
                     vk::PipelineStageFlagBits::eFragmentShader,
                     vk::AccessFlagBits::eShaderRead,
                     vk::PipelineStageFlagBits::eColorAttachmentOutput,
                     vk::AccessFlagBits::eColorAttachmentWrite |
                         vk::AccessFlagBits::eColorAttachmentRead});
    const vk::ClearValue clear{
        vk::ClearColorValue{std::array{0.0F, 0.0F, 0.0F, 1.0F}}};
    const vk::RenderingAttachmentInfo color{
        target.view,
        vk::ImageLayout::eColorAttachmentOptimal,
        vk::ResolveModeFlagBits::eNone,
        {},
        vk::ImageLayout::eUndefined,
        vk::AttachmentLoadOp::eClear,
        vk::AttachmentStoreOp::eStore,
        clear};
    const vk::RenderingAttachmentInfo depth{
        context.depth_view,
        vk::ImageLayout::eDepthAttachmentOptimal,
        vk::ResolveModeFlagBits::eNone,
        {},
        vk::ImageLayout::eUndefined,
        vk::AttachmentLoadOp::eLoad,
        vk::AttachmentStoreOp::eStore,
        {}};
    command_buffer.beginRendering(vk::RenderingInfo{
        {}, vk::Rect2D{{0, 0}, context.extent}, 1, 0, 1, &color, &depth});
    if (count_ > 0) {
        command_buffer.bindPipeline(vk::PipelineBindPoint::eGraphics,
                                    draw_pipeline_);
        command_buffer.setViewport(
            0, vk::Viewport{
                   0.0F, 0.0F, static_cast<float>(context.extent.width),
                   static_cast<float>(context.extent.height), 0.0F, 1.0F});
        command_buffer.setScissor(0, vk::Rect2D{{0, 0}, context.extent});
        command_buffer.bindDescriptorSets(vk::PipelineBindPoint::eGraphics,
                                          draw_layout_, 0, sets, {});
        command_buffer.pushConstants(draw_layout_,
                                     vk::ShaderStageFlagBits::eVertex |
                                         vk::ShaderStageFlagBits::eFragment,
                                     0, sizeof(ParticlePush), &push_);
        command_buffer.draw(count_ * 6, 1, 0, 0);
    }
    command_buffer.endRendering();
    image_barrier(
        command_buffer,
        ImageBarrier{vk::Image{target.image},
                     vk::ImageLayout::eColorAttachmentOptimal,
                     vk::ImageLayout::eGeneral,
                     vk::PipelineStageFlagBits::eColorAttachmentOutput,
                     vk::AccessFlagBits::eColorAttachmentWrite,
                     vk::PipelineStageFlagBits::eFragmentShader,
                     vk::AccessFlagBits::eShaderRead});
}

} // namespace voxel
