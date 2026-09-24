#include "renderer/voxel_renderer_vulkan.hpp"

#include "core/profiling.hpp"
#include "drivers/vulkan/profiling_vulkan.hpp"
#include "renderer/shaders_vulkan.hpp"
#include "renderer/vulkan_pipelines.hpp"

#include <array>
#include <cstdint>

namespace voxel {

namespace {

constexpr std::uint32_t local_size = 8;
constexpr std::uint32_t cluster_images = 1;
constexpr std::uint32_t lighting_images = 5;
constexpr std::uint32_t temporal_images = 10;
constexpr std::uint32_t atrous_images = 4;
constexpr std::uint32_t atrous_set_count = 8;
constexpr std::uint32_t specular_set_offset = 4;
constexpr std::array<std::int32_t, 3> atrous_steps{1, 2, 4};

void set_viewport(vk::CommandBuffer command_buffer, vk::Extent2D extent) {
    command_buffer.setViewport(
        0, vk::Viewport{0.0F, 0.0F, static_cast<float>(extent.width),
                        static_cast<float>(extent.height), 0.0F, 1.0F});
    command_buffer.setScissor(0, vk::Rect2D{{0, 0}, extent});
}

void record_ray_counters(const RayStats& stats,
                         std::vector<ProfileCounter>& counters) {
    static const ProfileName shadow_rays{"gpu/shadow rays"};
    static const ProfileName shadow_steps{"gpu/shadow steps"};
    static const ProfileName ao_rays{"gpu/ao rays"};
    static const ProfileName ao_steps{"gpu/ao steps"};
    counters.push_back(ProfileCounter{shadow_rays.id(),
                                      static_cast<double>(stats.shadow_rays)});
    counters.push_back(ProfileCounter{shadow_steps.id(),
                                      static_cast<double>(stats.shadow_steps)});
    counters.push_back(
        ProfileCounter{ao_rays.id(), static_cast<double>(stats.ao_rays)});
    counters.push_back(
        ProfileCounter{ao_steps.id(), static_cast<double>(stats.ao_steps)});
}

} // namespace

PrimaryPassVulkan::PrimaryPassVulkan(vk::Device device,
                                     vk::DescriptorSetLayout frame_layout,
                                     vk::Format depth_format)
    : device_{device} {
    try {
        layout_ = device_.createPipelineLayout(
            vk::PipelineLayoutCreateInfo{{}, 1, &frame_layout});
        const std::array color_formats{RenderTargetsVulkan::position_format,
                                       RenderTargetsVulkan::albedo_format,
                                       RenderTargetsVulkan::surface_format,
                                       RenderTargetsVulkan::material_format};
        pipeline_ = create_grid_pipeline(
            device_, GridPipelineDesc{layout_, shaders::grid_box_vert,
                                      shaders::primary_frag, color_formats,
                                      depth_format});
    } catch (...) {
        cleanup();
        throw;
    }
}

PrimaryPassVulkan::~PrimaryPassVulkan() {
    cleanup();
}

void PrimaryPassVulkan::cleanup() noexcept {
    if (device_ && pipeline_) {
        device_.destroyPipeline(pipeline_);
    }
    pipeline_ = nullptr;
    if (device_ && layout_) {
        device_.destroyPipelineLayout(layout_);
    }
    layout_ = nullptr;
}

void PrimaryPassVulkan::record(const OffscreenContext& context,
                               const RenderTargetsVulkan& targets,
                               vk::DescriptorSet frame_set,
                               std::uint32_t grid_count) {
    const vk::CommandBuffer command_buffer = context.command_buffer;
    for (const TargetImage* image : {&targets.position(), &targets.albedo(),
                                     &targets.surface(), &targets.material()}) {
        image_barrier(
            command_buffer,
            ImageBarrier{vk::Image{image->image}, vk::ImageLayout::eGeneral,
                         vk::ImageLayout::eColorAttachmentOptimal,
                         vk::PipelineStageFlagBits::eComputeShader |
                             vk::PipelineStageFlagBits::eFragmentShader,
                         vk::AccessFlagBits::eShaderRead,
                         vk::PipelineStageFlagBits::eColorAttachmentOutput,
                         vk::AccessFlagBits::eColorAttachmentWrite});
    }

    const vk::ClearValue zero{
        vk::ClearColorValue{std::array{0.0F, 0.0F, 0.0F, 0.0F}}};
    const std::array color_attachments{
        vk::RenderingAttachmentInfo{targets.position().view,
                                    vk::ImageLayout::eColorAttachmentOptimal,
                                    vk::ResolveModeFlagBits::eNone,
                                    {},
                                    vk::ImageLayout::eUndefined,
                                    vk::AttachmentLoadOp::eClear,
                                    vk::AttachmentStoreOp::eStore,
                                    zero},
        vk::RenderingAttachmentInfo{targets.albedo().view,
                                    vk::ImageLayout::eColorAttachmentOptimal,
                                    vk::ResolveModeFlagBits::eNone,
                                    {},
                                    vk::ImageLayout::eUndefined,
                                    vk::AttachmentLoadOp::eClear,
                                    vk::AttachmentStoreOp::eStore,
                                    zero},
        vk::RenderingAttachmentInfo{targets.surface().view,
                                    vk::ImageLayout::eColorAttachmentOptimal,
                                    vk::ResolveModeFlagBits::eNone,
                                    {},
                                    vk::ImageLayout::eUndefined,
                                    vk::AttachmentLoadOp::eClear,
                                    vk::AttachmentStoreOp::eStore,
                                    zero},
        vk::RenderingAttachmentInfo{targets.material().view,
                                    vk::ImageLayout::eColorAttachmentOptimal,
                                    vk::ResolveModeFlagBits::eNone,
                                    {},
                                    vk::ImageLayout::eUndefined,
                                    vk::AttachmentLoadOp::eClear,
                                    vk::AttachmentStoreOp::eStore,
                                    zero},
    };
    constexpr vk::ClearValue depth_clear{vk::ClearDepthStencilValue{0.0F, 0}};
    const vk::RenderingAttachmentInfo depth_attachment{
        context.depth_view,
        vk::ImageLayout::eDepthAttachmentOptimal,
        vk::ResolveModeFlagBits::eNone,
        {},
        vk::ImageLayout::eUndefined,
        vk::AttachmentLoadOp::eClear,
        vk::AttachmentStoreOp::eStore,
        depth_clear};
    const vk::RenderingInfo rendering_info{{},
                                           vk::Rect2D{{0, 0}, context.extent},
                                           1,
                                           0,
                                           color_attachments,
                                           &depth_attachment};

    command_buffer.beginRendering(rendering_info);
    command_buffer.bindPipeline(vk::PipelineBindPoint::eGraphics, pipeline_);
    set_viewport(command_buffer, context.extent);
    command_buffer.bindDescriptorSets(vk::PipelineBindPoint::eGraphics, layout_,
                                      0, frame_set, {});
    if (grid_count > 0) {
        command_buffer.draw(36, grid_count, 0, 0);
    }
    command_buffer.endRendering();

    for (const TargetImage* image : {&targets.position(), &targets.albedo(),
                                     &targets.surface(), &targets.material()}) {
        image_barrier(
            command_buffer,
            ImageBarrier{vk::Image{image->image},
                         vk::ImageLayout::eColorAttachmentOptimal,
                         vk::ImageLayout::eGeneral,
                         vk::PipelineStageFlagBits::eColorAttachmentOutput,
                         vk::AccessFlagBits::eColorAttachmentWrite,
                         vk::PipelineStageFlagBits::eComputeShader |
                             vk::PipelineStageFlagBits::eFragmentShader,
                         vk::AccessFlagBits::eShaderRead});
    }
}

ComputePassVulkan::ComputePassVulkan(vk::Device device,
                                     vk::DescriptorSetLayout frame_layout,
                                     std::uint32_t image_count,
                                     std::uint32_t set_count,
                                     std::span<const std::uint32_t> spirv,
                                     std::uint32_t push_constant_bytes)
    : device_{device}, push_constant_bytes_{push_constant_bytes} {
    try {
        image_layout_ = create_storage_image_layout(
            device_, image_count, vk::ShaderStageFlagBits::eCompute);
        pool_ = create_storage_image_pool(device_, set_count, image_count);
        const std::vector<vk::DescriptorSetLayout> layouts(set_count,
                                                           image_layout_);
        sets_ = device_.allocateDescriptorSets(
            vk::DescriptorSetAllocateInfo{pool_, layouts});
        const std::array set_layouts{frame_layout, image_layout_};
        std::vector<vk::PushConstantRange> push_ranges;
        if (push_constant_bytes > 0) {
            push_ranges.emplace_back(vk::ShaderStageFlagBits::eCompute, 0,
                                     push_constant_bytes);
        }
        layout_ = device_.createPipelineLayout(
            vk::PipelineLayoutCreateInfo{{}, set_layouts, push_ranges});
        pipeline_ = create_compute_pipeline(device_, layout_, spirv);
    } catch (...) {
        cleanup();
        throw;
    }
}

ComputePassVulkan::~ComputePassVulkan() {
    cleanup();
}

void ComputePassVulkan::cleanup() noexcept {
    if (device_ && pipeline_) {
        device_.destroyPipeline(pipeline_);
    }
    pipeline_ = nullptr;
    if (device_ && layout_) {
        device_.destroyPipelineLayout(layout_);
    }
    layout_ = nullptr;
    if (device_ && pool_) {
        device_.destroyDescriptorPool(pool_);
    }
    pool_ = nullptr;
    sets_.clear();
    if (device_ && image_layout_) {
        device_.destroyDescriptorSetLayout(image_layout_);
    }
    image_layout_ = nullptr;
}

void ComputePassVulkan::bind_images(std::uint32_t set_index,
                                    std::span<const vk::ImageView> views) {
    write_storage_images(device_, sets_[set_index], views);
}

void ComputePassVulkan::dispatch(vk::CommandBuffer command_buffer,
                                 vk::Extent2D extent,
                                 vk::DescriptorSet frame_set,
                                 std::uint32_t set_index,
                                 const void* push_constants) {
    command_buffer.bindPipeline(vk::PipelineBindPoint::eCompute, pipeline_);
    const std::array sets{frame_set, sets_[set_index]};
    command_buffer.bindDescriptorSets(vk::PipelineBindPoint::eCompute, layout_,
                                      0, sets, {});
    if (push_constant_bytes_ > 0 && push_constants != nullptr) {
        command_buffer.pushConstants(layout_, vk::ShaderStageFlagBits::eCompute,
                                     0, push_constant_bytes_, push_constants);
    }
    command_buffer.dispatch(group_count(extent.width, local_size),
                            group_count(extent.height, local_size), 1);
}

CompositePassVulkan::CompositePassVulkan(vk::Device device,
                                         vk::DescriptorSetLayout frame_layout)
    : device_{device} {
    try {
        image_layout_ = create_storage_image_layout(
            device_, 5, vk::ShaderStageFlagBits::eFragment);
        pool_ = create_storage_image_pool(device_, 1, 5);
        set_ = device_
                   .allocateDescriptorSets(
                       vk::DescriptorSetAllocateInfo{pool_, 1, &image_layout_})
                   .front();
        const std::array set_layouts{frame_layout, image_layout_};
        layout_ = device_.createPipelineLayout(
            vk::PipelineLayoutCreateInfo{{}, set_layouts});
    } catch (...) {
        cleanup();
        throw;
    }
}

CompositePassVulkan::~CompositePassVulkan() {
    cleanup();
}

void CompositePassVulkan::cleanup() noexcept {
    if (device_ && pipeline_) {
        device_.destroyPipeline(pipeline_);
    }
    pipeline_ = nullptr;
    if (device_ && layout_) {
        device_.destroyPipelineLayout(layout_);
    }
    layout_ = nullptr;
    if (device_ && pool_) {
        device_.destroyDescriptorPool(pool_);
    }
    pool_ = nullptr;
    set_ = nullptr;
    if (device_ && image_layout_) {
        device_.destroyDescriptorSetLayout(image_layout_);
    }
    image_layout_ = nullptr;
}

void CompositePassVulkan::bind_images(std::span<const vk::ImageView> views) {
    write_storage_images(device_, set_, views);
}

void CompositePassVulkan::record(const RecordContext& context,
                                 vk::DescriptorSet frame_set) {
    if (!pipeline_ || color_format_ != context.color_format ||
        depth_format_ != context.depth_format) {
        if (pipeline_) {
            device_.destroyPipeline(pipeline_);
            pipeline_ = nullptr;
        }
        const std::array color_formats{context.color_format};
        pipeline_ = create_fullscreen_pipeline(
            device_,
            FullscreenPipelineDesc{layout_, shaders::composite_frag,
                                   color_formats, context.depth_format, false});
        color_format_ = context.color_format;
        depth_format_ = context.depth_format;
    }
    const vk::CommandBuffer command_buffer = context.command_buffer;
    command_buffer.bindPipeline(vk::PipelineBindPoint::eGraphics, pipeline_);
    set_viewport(command_buffer, context.extent);
    const std::array sets{frame_set, set_};
    command_buffer.bindDescriptorSets(vk::PipelineBindPoint::eGraphics, layout_,
                                      0, sets, {});
    command_buffer.draw(3, 1, 0, 0);
}

VoxelRendererVulkan::VoxelRendererVulkan(const RendererVulkanInterop& renderer)
    : device_{renderer.device},
      frame_resources_{renderer.device, renderer.allocator},
      targets_{renderer.physical_device, renderer.device, renderer.allocator},
      primary_{renderer.device, frame_resources_.layout(),
               renderer.depth_format},
      light_cluster_{renderer.device,
                     frame_resources_.layout(),
                     cluster_images,
                     1,
                     shaders::light_cluster_comp,
                     0},
      lighting_{renderer.device,        frame_resources_.layout(),
                lighting_images,        1,
                shaders::lighting_comp, 0},
      temporal_{renderer.device,        frame_resources_.layout(),
                temporal_images,        2,
                shaders::temporal_comp, 0},
      atrous_{renderer.device,      frame_resources_.layout(),
              atrous_images,        atrous_set_count,
              shaders::atrous_comp, sizeof(std::int32_t)},
      composite_{renderer.device, frame_resources_.layout()} {}

void VoxelRendererVulkan::bind_targets() {
    const vk::ImageView position = targets_.position().view;
    const vk::ImageView albedo = targets_.albedo().view;
    const vk::ImageView surface = targets_.surface().view;
    const vk::ImageView material = targets_.material().view;
    const vk::ImageView noisy = targets_.irradiance_noisy().view;
    const vk::ImageView specular_noisy = targets_.specular_noisy().view;
    const vk::ImageView filter_a = targets_.filter_a().view;
    const vk::ImageView filter_b = targets_.filter_b().view;
    const vk::ImageView specular_a = targets_.specular_filter_a().view;
    const vk::ImageView specular_b = targets_.specular_filter_b().view;

    light_cluster_.bind_images(0, std::array{position});
    lighting_.bind_images(
        0, std::array{position, surface, material, noisy, specular_noisy});
    for (std::uint32_t parity = 0; parity < 2; ++parity) {
        const std::uint32_t previous = parity ^ 1U;
        temporal_.bind_images(
            parity,
            std::array{position, surface, noisy,
                       targets_.history_irradiance(previous).view,
                       targets_.history_meta(previous).view,
                       targets_.history_irradiance(parity).view,
                       targets_.history_meta(parity).view, specular_noisy,
                       targets_.history_specular(previous).view,
                       targets_.history_specular(parity).view});
        atrous_.bind_images(parity,
                            std::array{targets_.history_irradiance(parity).view,
                                       filter_a, position, surface});
        atrous_.bind_images(specular_set_offset + parity,
                            std::array{targets_.history_specular(parity).view,
                                       specular_a, position, surface});
    }
    atrous_.bind_images(2, std::array{filter_a, filter_b, position, surface});
    atrous_.bind_images(3, std::array{filter_b, filter_a, position, surface});
    atrous_.bind_images(specular_set_offset + 2,
                        std::array{specular_a, specular_b, position, surface});
    atrous_.bind_images(specular_set_offset + 3,
                        std::array{specular_b, specular_a, position, surface});
    composite_.bind_images(
        std::array{position, albedo, material, filter_a, specular_a});
    bound_generation_ = targets_.generation();
}

void VoxelRendererVulkan::barrier_compute_to_compute(
    vk::CommandBuffer command_buffer, const TargetImage& image) const {
    image_barrier(command_buffer,
                  ImageBarrier{vk::Image{image.image},
                               vk::ImageLayout::eGeneral,
                               vk::ImageLayout::eGeneral,
                               vk::PipelineStageFlagBits::eComputeShader,
                               vk::AccessFlagBits::eShaderWrite,
                               vk::PipelineStageFlagBits::eComputeShader |
                                   vk::PipelineStageFlagBits::eFragmentShader,
                               vk::AccessFlagBits::eShaderRead});
}

VoxelRendererVulkan::~VoxelRendererVulkan() {
    if (device_) {
        static_cast<void>(vkDeviceWaitIdle(static_cast<VkDevice>(device_)));
    }
}

void VoxelRendererVulkan::record_offscreen(const OffscreenContext& context,
                                           const RenderFrame& frame) {
    VOXEL_PROFILE_FUNCTION;
    const vk::CommandBuffer command_buffer = context.command_buffer;
    [[maybe_unused]] const auto raw_command_buffer =
        static_cast<VkCommandBuffer>(command_buffer);
    const bool profile_rays =
        context.gpu_profiler != nullptr && context.gpu_profiler->recording();
    frame_resources_.set_profile_rays(profile_rays);
    if (profile_rays) {
        context.gpu_profiler->read_after_frame(
            [this](std::vector<ProfileCounter>& counters) {
                record_ray_counters(frame_resources_.take_ray_stats(),
                                    counters);
            });
    }
    {
        VOXEL_PROFILE_ZONE("upload");
        const FrameUploadResult upload =
            frame_resources_.upload(frame, history_);
        grid_count_ = upload.grid_count;
    }
    {
        VOXEL_PROFILE_ZONE("world volume");
        VOXEL_PROFILE_GPU_ZONE(context.gpu_profiler, raw_command_buffer,
                               "world volume");
        frame_resources_.upload_world(command_buffer, frame);
    }

    targets_.ensure(context.extent);
    if (bound_generation_ != targets_.generation()) {
        VOXEL_PROFILE_ZONE("bind targets");
        bind_targets();
    }
    {
        VOXEL_PROFILE_GPU_ZONE(context.gpu_profiler, raw_command_buffer,
                               "prepare targets");
        targets_.prepare_frame(command_buffer);
    }
    parity_ = history_.frame_index & 1U;
    const vk::DescriptorSet frame_set = frame_resources_.set();

    for (const TargetImage* image : {&targets_.history_irradiance(parity_ ^ 1U),
                                     &targets_.history_meta(parity_ ^ 1U)}) {
        barrier_compute_to_compute(command_buffer, *image);
    }

    {
        VOXEL_PROFILE_GPU_ZONE(context.gpu_profiler, raw_command_buffer,
                               "primary");
        primary_.record(context, targets_, frame_set, grid_count_);
    }

    {
        VOXEL_PROFILE_GPU_ZONE(context.gpu_profiler, raw_command_buffer,
                               "light clusters");
        light_cluster_.dispatch(command_buffer, context.extent, frame_set, 0,
                                nullptr);
        command_buffer.pipelineBarrier(
            vk::PipelineStageFlagBits::eComputeShader,
            vk::PipelineStageFlagBits::eComputeShader, {},
            vk::MemoryBarrier{vk::AccessFlagBits::eShaderWrite,
                              vk::AccessFlagBits::eShaderRead},
            {}, {});
    }

    {
        VOXEL_PROFILE_GPU_ZONE(context.gpu_profiler, raw_command_buffer,
                               "lighting");
        lighting_.dispatch(command_buffer, context.extent, frame_set, 0,
                           nullptr);
        barrier_compute_to_compute(command_buffer, targets_.irradiance_noisy());
        barrier_compute_to_compute(command_buffer, targets_.specular_noisy());
    }

    {
        VOXEL_PROFILE_GPU_ZONE(context.gpu_profiler, raw_command_buffer,
                               "temporal");
        temporal_.dispatch(command_buffer, context.extent, frame_set, parity_,
                           nullptr);
        barrier_compute_to_compute(command_buffer,
                                   targets_.history_irradiance(parity_));
        barrier_compute_to_compute(command_buffer,
                                   targets_.history_specular(parity_));
        barrier_compute_to_compute(command_buffer,
                                   targets_.history_meta(parity_));
    }

    {
        VOXEL_PROFILE_GPU_ZONE(context.gpu_profiler, raw_command_buffer,
                               "atrous");
        const std::array<std::uint32_t, 3> atrous_sets{parity_, 2U, 3U};
        const std::array<const TargetImage*, 3> atrous_outputs{
            &targets_.filter_a(), &targets_.filter_b(), &targets_.filter_a()};
        const std::array<const TargetImage*, 3> specular_outputs{
            &targets_.specular_filter_a(), &targets_.specular_filter_b(),
            &targets_.specular_filter_a()};
        for (std::size_t iteration = 0; iteration < atrous_steps.size();
             ++iteration) {
            atrous_.dispatch(command_buffer, context.extent, frame_set,
                             atrous_sets[iteration], &atrous_steps[iteration]);
            barrier_compute_to_compute(command_buffer,
                                       *atrous_outputs[iteration]);
            atrous_.dispatch(command_buffer, context.extent, frame_set,
                             specular_set_offset + atrous_sets[iteration],
                             &atrous_steps[iteration]);
            barrier_compute_to_compute(command_buffer,
                                       *specular_outputs[iteration]);
        }
    }

    history_.view_projection =
        frame.camera ? frame.camera->view_projection : identity();
    history_.camera_position = frame.camera ? frame.camera->position : Vec3{};
    ++history_.frame_index;
}

void VoxelRendererVulkan::record_composite(const RecordContext& context) {
    VOXEL_PROFILE_FUNCTION;
    VOXEL_PROFILE_GPU_ZONE(context.gpu_profiler,
                           static_cast<VkCommandBuffer>(context.command_buffer),
                           "composite");
    composite_.record(context, frame_resources_.set());
}

} // namespace voxel
