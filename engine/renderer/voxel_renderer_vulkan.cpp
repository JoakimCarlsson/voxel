#include "renderer/voxel_renderer_vulkan.hpp"

#include "core/profiling.hpp"
#include "drivers/vulkan/profiling_vulkan.hpp"
#include "renderer/shaders_vulkan.hpp"
#include "renderer/vulkan_pipelines.hpp"

#include <array>
#include <cstdint>
#include <optional>

namespace voxel {

namespace {

constexpr std::uint32_t local_size = 8;
constexpr std::uint32_t cluster_images = 1;
constexpr std::uint32_t lighting_images = 5;
constexpr std::uint32_t visibility_images = 4;
constexpr std::uint32_t temporal_images = 8;
constexpr std::uint32_t atrous_images = 4;
constexpr std::uint32_t atrous_set_count = 2;
constexpr std::uint32_t composite_images = 3;
constexpr std::uint32_t composite_hdr_images = 13;
constexpr std::uint32_t reflection_images = 4;
constexpr std::uint32_t cloud_resolve_images = 8;
constexpr std::uint32_t taa_images = 8;
constexpr std::uint32_t exposure_meter_images = 1;
constexpr vk::Extent2D exposure_meter_extent{local_size, local_size};
constexpr std::uint32_t fog_march_images = 3;
constexpr std::uint32_t fog_resolve_images = 5;
constexpr std::array<std::int32_t, 2> atrous_steps{1, 2};

/** @brief Sets the viewport and scissor to cover the whole extent. */
void set_viewport(vk::CommandBuffer command_buffer, vk::Extent2D extent) {
    command_buffer.setViewport(
        0, vk::Viewport{0.0F, 0.0F, static_cast<float>(extent.width),
                        static_cast<float>(extent.height), 0.0F, 1.0F});
    command_buffer.setScissor(0, vk::Rect2D{{0, 0}, extent});
}

/** @brief Appends the shadow and ambient occlusion ray and step counts as
 * profile counters. */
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
        const vk::PushConstantRange first_grid{vk::ShaderStageFlagBits::eVertex,
                                               0, sizeof(std::uint32_t)};
        layout_ = device_.createPipelineLayout(
            vk::PipelineLayoutCreateInfo{{}, 1, &frame_layout, 1, &first_grid});
        const std::array color_formats{RenderTargetsVulkan::position_format,
                                       RenderTargetsVulkan::albedo_format,
                                       RenderTargetsVulkan::surface_format,
                                       RenderTargetsVulkan::material_format};
        pipeline_ = create_grid_pipeline(
            device_, GridPipelineDesc{layout_, shaders::grid_box_vert,
                                      shaders::primary_frag, color_formats,
                                      depth_format});
        front_pipeline_ = create_grid_pipeline(
            device_,
            GridPipelineDesc{layout_, shaders::grid_box_vert,
                             shaders::primary_front_frag, color_formats,
                             depth_format, vk::CullModeFlagBits::eBack});
    } catch (...) {
        cleanup();
        throw;
    }
}

PrimaryPassVulkan::~PrimaryPassVulkan() {
    cleanup();
}

void PrimaryPassVulkan::cleanup() noexcept {
    if (device_ && front_pipeline_) {
        device_.destroyPipeline(front_pipeline_);
    }
    front_pipeline_ = nullptr;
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
                               VisibleGrids grids) {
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
    set_viewport(command_buffer, context.extent);
    command_buffer.bindDescriptorSets(vk::PipelineBindPoint::eGraphics, layout_,
                                      0, frame_set, {});
    const auto draw_grids = [&](vk::Pipeline pipeline, std::uint32_t first,
                                std::uint32_t count) {
        if (count == 0) {
            return;
        }
        command_buffer.bindPipeline(vk::PipelineBindPoint::eGraphics, pipeline);
        command_buffer.pushConstants(layout_, vk::ShaderStageFlagBits::eVertex,
                                     0, sizeof(std::uint32_t), &first);
        command_buffer.draw(36, count, 0, 0);
    };
    draw_grids(front_pipeline_, 0, grids.front_faced);
    draw_grids(pipeline_, grids.front_faced, grids.back_faced);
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
            device_, composite_images, vk::ShaderStageFlagBits::eFragment);
        pool_ = create_storage_image_pool(device_, 1, composite_images);
        set_ = device_
                   .allocateDescriptorSets(
                       vk::DescriptorSetAllocateInfo{pool_, 1, &image_layout_})
                   .front();
        const std::array set_layouts{frame_layout, image_layout_};
        const vk::PushConstantRange present_range{
            vk::ShaderStageFlagBits::eFragment, 0, sizeof(PresentConstants)};
        layout_ = device_.createPipelineLayout(
            vk::PipelineLayoutCreateInfo{{}, set_layouts, present_range});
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
    const vk::Rect2D present = context.present_rect;
    command_buffer.setViewport(
        0, vk::Viewport{static_cast<float>(present.offset.x),
                        static_cast<float>(present.offset.y),
                        static_cast<float>(present.extent.width),
                        static_cast<float>(present.extent.height), 0.0F, 1.0F});
    command_buffer.setScissor(0, present);
    const PresentConstants constants{
        {static_cast<float>(present.offset.x),
         static_cast<float>(present.offset.y)},
        {static_cast<float>(present.extent.width),
         static_cast<float>(present.extent.height)}};
    command_buffer.pushConstants(layout_, vk::ShaderStageFlagBits::eFragment, 0,
                                 sizeof(constants), &constants);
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
      visibility_{renderer.device,          frame_resources_.layout(),
                  visibility_images,        1,
                  shaders::visibility_comp, 0},
      temporal_{renderer.device,        frame_resources_.layout(),
                temporal_images,        2,
                shaders::temporal_comp, 0},
      atrous_{renderer.device,      frame_resources_.layout(),
              atrous_images,        atrous_set_count,
              shaders::atrous_comp, sizeof(std::int32_t)},
      fog_volume_{renderer.device, renderer.allocator,
                  frame_resources_.layout()},
      fog_march_{renderer.device,         frame_resources_.layout(),
                 fog_march_images,        1,
                 shaders::fog_march_comp, sizeof(FogShadowConstants)},
      reflection_{renderer.device,          frame_resources_.layout(),
                  reflection_images,        1,
                  shaders::reflection_comp, 0},
      fog_resolve_{renderer.device,           frame_resources_.layout(),
                   fog_resolve_images,        2,
                   shaders::fog_resolve_comp, 0},
      clouds_{renderer.device, renderer.allocator, frame_resources_.layout()},
      cover_map_{renderer.device, renderer.allocator,
                 frame_resources_.layout()},
      cloud_resolve_{renderer.device,
                     frame_resources_.layout(),
                     cloud_resolve_images,
                     2,
                     shaders::cloud_resolve_comp,
                     0},
      particles_{renderer.device, renderer.allocator, frame_resources_.layout(),
                 renderer.depth_format},
      composite_hdr_{renderer.device,         frame_resources_.layout(),
                     composite_hdr_images,    1,
                     shaders::composite_comp, 0},
      taa_{renderer.device,   frame_resources_.layout(),
           taa_images,        2,
           shaders::taa_comp, 0},
      exposure_meter_{renderer.device,
                      frame_resources_.layout(),
                      exposure_meter_images,
                      2,
                      shaders::exposure_meter_comp,
                      0},
      bloom_down_{renderer.device,
                  frame_resources_.layout(),
                  2,
                  RenderTargetsVulkan::bloom_levels,
                  shaders::bloom_down_comp,
                  sizeof(BloomDownConstants)},
      bloom_up_{renderer.device,
                frame_resources_.layout(),
                3,
                RenderTargetsVulkan::bloom_levels - 1,
                shaders::bloom_up_comp,
                0},
      composite_{renderer.device, frame_resources_.layout()} {
    frame_resources_.set_cloud_shadow(clouds_.shadow_view());
    frame_resources_.set_cover_map(cover_map_.cover_view());
}

void VoxelRendererVulkan::bind_targets() {
    const vk::ImageView position = targets_.position().view;
    const vk::ImageView albedo = targets_.albedo().view;
    const vk::ImageView surface = targets_.surface().view;
    const vk::ImageView material = targets_.material().view;
    const vk::ImageView irradiance = targets_.irradiance().view;
    const vk::ImageView specular = targets_.specular().view;
    const vk::ImageView visibility = targets_.visibility_noisy().view;
    const vk::ImageView filter_a = targets_.filter_a().view;
    const vk::ImageView filter_b = targets_.filter_b().view;

    light_cluster_.bind_images(0, std::array{position});
    lighting_.bind_images(
        0, std::array{position, surface, material, irradiance, specular});
    visibility_.bind_images(
        0, std::array{position, surface, material, visibility});
    for (std::uint32_t parity = 0; parity < 2; ++parity) {
        const std::uint32_t previous = parity ^ 1U;
        temporal_.bind_images(
            parity, std::array{position, surface, visibility,
                               targets_.history_visibility(previous).view,
                               targets_.history_meta(previous).view,
                               targets_.history_visibility(parity).view,
                               targets_.history_meta(parity).view, filter_b});
    }
    atrous_.bind_images(0, std::array{filter_b, filter_a, position, surface});
    atrous_.bind_images(1, std::array{filter_a, filter_b, position, surface});
    const vk::ImageView filtered =
        atrous_steps.size() % 2 == 1 ? filter_a : filter_b;
    composite_hdr_.bind_images(
        0,
        std::array{position, albedo, material, irradiance, specular, filtered,
                   surface, targets_.particles().view,
                   targets_.fog_resolved().view, targets_.color_current().view,
                   targets_.cloud_resolved_light().view,
                   targets_.cloud_resolved_visibility().view,
                   targets_.reflection().view});
    reflection_.bind_images(
        0, std::array{position, surface, material, targets_.reflection().view});
    clouds_.bind_targets(targets_.cloud_light().view,
                         targets_.cloud_sky_visibility().view);
    for (std::uint32_t parity = 0; parity < 2; ++parity) {
        cloud_resolve_.bind_images(
            parity,
            std::array{targets_.cloud_light().view,
                       targets_.cloud_sky_visibility().view,
                       targets_.cloud_history_light(parity ^ 1U).view,
                       targets_.cloud_history_visibility(parity ^ 1U).view,
                       targets_.cloud_history_light(parity).view,
                       targets_.cloud_history_visibility(parity).view,
                       targets_.cloud_resolved_light().view,
                       targets_.cloud_resolved_visibility().view});
    }
    for (std::uint32_t parity = 0; parity < 2; ++parity) {
        taa_.bind_images(
            parity, std::array{position, surface, targets_.color_current().view,
                               targets_.color_history(parity ^ 1U).view,
                               targets_.color_meta(parity ^ 1U).view,
                               targets_.color_history(parity).view,
                               targets_.color_meta(parity).view,
                               targets_.particles().view});
        exposure_meter_.bind_images(
            parity, std::array{targets_.color_history(parity).view});
    }
    fog_march_.bind_images(
        0, std::array{position, targets_.fog_noisy().view, fog_volume_.view()});
    for (std::uint32_t parity = 0; parity < 2; ++parity) {
        fog_resolve_.bind_images(
            parity, std::array{position, targets_.fog_noisy().view,
                               targets_.fog_history(parity ^ 1U).view,
                               targets_.fog_history(parity).view,
                               targets_.fog_resolved().view});
    }
    particles_.bind_targets(targets_);
    for (std::uint32_t level = 0; level < RenderTargetsVulkan::bloom_levels;
         ++level) {
        bloom_down_.bind_images(
            level, std::array{level == 0 ? targets_.color_history(0).view
                                         : targets_.bloom_down(level - 1).view,
                              targets_.bloom_down(level).view});
        if (level + 1 < RenderTargetsVulkan::bloom_levels) {
            bloom_up_.bind_images(
                level, std::array{level + 2 == RenderTargetsVulkan::bloom_levels
                                      ? targets_.bloom_down(level + 1).view
                                      : targets_.bloom_up(level + 1).view,
                                  targets_.bloom_down(level).view,
                                  targets_.bloom_up(level).view});
        }
    }
    bound_generation_ = targets_.generation();
    bound_fog_volume_ = fog_volume_.generation();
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

void VoxelRendererVulkan::adapt_exposure_to(const RenderFrame& frame) {
    const std::optional<float> metered = frame_resources_.take_exposure_meter();
    if (frame.environment.exposure_mode != ExposureMode::Auto) {
        history_.auto_exposure = 0.0F;
        return;
    }
    if (metered) {
        history_.auto_exposure =
            adapt_exposure(history_.auto_exposure,
                           ExposureSample{*metered, frame.delta_seconds},
                           frame.environment.auto_exposure);
    }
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
    adapt_exposure_to(frame);
    const bool clouds = frame.environment.clouds.enabled;
    const Vec3 cloud_offset =
        advance_cloud_offset(history_.cloud_offset, frame);
    history_.cloud_motion = cloud_offset - history_.cloud_offset;
    history_.cloud_offset = cloud_offset;
    history_.cloud_history_valid =
        clouds && clouds_rendered_ && targets_.extent() == context.extent;
    {
        VOXEL_PROFILE_ZONE("upload");
        particles_.prepare(frame);
        grid_count_ =
            frame_resources_.upload(frame, history_, particles_.volume());
    }
    {
        VOXEL_PROFILE_ZONE("world volume");
        VOXEL_PROFILE_GPU_ZONE(context.gpu_profiler, raw_command_buffer,
                               "world volume");
        frame_resources_.upload_world(command_buffer, frame);
    }

    targets_.ensure(context.extent);
    const FogShadowConstants fog_shadow = make_fog_shadow_constants(frame);
    fog_volume_.ensure(fog_shadow);
    if (bound_generation_ != targets_.generation() ||
        bound_fog_volume_ != fog_volume_.generation()) {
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
    clouds_.prepare(command_buffer, frame_set);
    clouds_.set_weather_map(command_buffer, frame_set,
                            frame.environment.cloud_weather_map);
    if (clouds) {
        VOXEL_PROFILE_GPU_ZONE(context.gpu_profiler, raw_command_buffer,
                               "cloud shadow");
        clouds_.record_shadow(command_buffer, frame_set);
    }

    cover_map_.prepare(command_buffer);
    const std::uint32_t weather = weather_flags(frame);
    if ((weather & weather_flag_cover) != 0U) {
        VOXEL_PROFILE_GPU_ZONE(context.gpu_profiler, raw_command_buffer,
                               "cover map");
        cover_map_.record_cover(command_buffer, frame_set);
    }

    for (const TargetImage* image : {&targets_.history_visibility(parity_ ^ 1U),
                                     &targets_.history_meta(parity_ ^ 1U),
                                     &targets_.color_history(parity_ ^ 1U),
                                     &targets_.color_meta(parity_ ^ 1U)}) {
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
        barrier_compute_to_compute(command_buffer, targets_.irradiance());
        barrier_compute_to_compute(command_buffer, targets_.specular());
    }

    const vk::Extent2D visibility_extent = targets_.visibility_extent();
    const vk::Extent2D fog_extent = targets_.fog_extent();
    {
        VOXEL_PROFILE_GPU_ZONE(context.gpu_profiler, raw_command_buffer,
                               "visibility");
        visibility_.dispatch(command_buffer, visibility_extent, frame_set, 0,
                             nullptr);
        barrier_compute_to_compute(command_buffer, targets_.visibility_noisy());
    }

    {
        VOXEL_PROFILE_GPU_ZONE(context.gpu_profiler, raw_command_buffer,
                               "temporal");
        temporal_.dispatch(command_buffer, visibility_extent, frame_set,
                           parity_, nullptr);
        barrier_compute_to_compute(command_buffer,
                                   targets_.history_visibility(parity_));
        barrier_compute_to_compute(command_buffer,
                                   targets_.history_meta(parity_));
        barrier_compute_to_compute(command_buffer, targets_.filter_b());
    }

    {
        VOXEL_PROFILE_GPU_ZONE(context.gpu_profiler, raw_command_buffer,
                               "atrous");
        for (std::size_t iteration = 0; iteration < atrous_steps.size();
             ++iteration) {
            const auto set = static_cast<std::uint32_t>(iteration & 1U);
            atrous_.dispatch(command_buffer, visibility_extent, frame_set, set,
                             &atrous_steps[iteration]);
            barrier_compute_to_compute(command_buffer,
                                       set == 0 ? targets_.filter_a()
                                                : targets_.filter_b());
        }
    }

    {
        VOXEL_PROFILE_GPU_ZONE(context.gpu_profiler, raw_command_buffer, "fog");
        {
            VOXEL_PROFILE_GPU_ZONE(context.gpu_profiler, raw_command_buffer,
                                   "fog sun shadows");
            fog_volume_.record(command_buffer, frame_set, fog_shadow);
        }
        {
            VOXEL_PROFILE_GPU_ZONE(context.gpu_profiler, raw_command_buffer,
                                   "fog march");
            fog_march_.dispatch(command_buffer, fog_extent, frame_set, 0,
                                &fog_shadow);
            barrier_compute_to_compute(command_buffer, targets_.fog_noisy());
        }
        {
            VOXEL_PROFILE_GPU_ZONE(context.gpu_profiler, raw_command_buffer,
                                   "fog resolve");
            barrier_compute_to_compute(command_buffer,
                                       targets_.fog_history(parity_ ^ 1U));
            fog_resolve_.dispatch(command_buffer, fog_extent, frame_set,
                                  parity_, nullptr);
            barrier_compute_to_compute(command_buffer,
                                       targets_.fog_history(parity_));
            barrier_compute_to_compute(command_buffer, targets_.fog_resolved());
        }
    }

    if (clouds) {
        VOXEL_PROFILE_GPU_ZONE(context.gpu_profiler, raw_command_buffer,
                               "clouds");
        barrier_compute_to_compute(command_buffer,
                                   targets_.cloud_history_light(parity_ ^ 1U));
        barrier_compute_to_compute(
            command_buffer, targets_.cloud_history_visibility(parity_ ^ 1U));
        clouds_.record_march(command_buffer, frame_set,
                             targets_.cloud_extent());
        barrier_compute_to_compute(command_buffer, targets_.cloud_light());
        barrier_compute_to_compute(command_buffer,
                                   targets_.cloud_sky_visibility());
        cloud_resolve_.dispatch(command_buffer, targets_.cloud_extent(),
                                frame_set, parity_, nullptr);
        barrier_compute_to_compute(command_buffer,
                                   targets_.cloud_history_light(parity_));
        barrier_compute_to_compute(command_buffer,
                                   targets_.cloud_history_visibility(parity_));
        barrier_compute_to_compute(command_buffer,
                                   targets_.cloud_resolved_light());
        barrier_compute_to_compute(command_buffer,
                                   targets_.cloud_resolved_visibility());
    }
    clouds_rendered_ = clouds;

    {
        VOXEL_PROFILE_ZONE("particles");
        VOXEL_PROFILE_GPU_ZONE(context.gpu_profiler, raw_command_buffer,
                               "particles");
        particles_.upload();
        particles_.record(context, targets_, frame_set);
    }

    if ((weather & weather_flag_surface) != 0U) {
        VOXEL_PROFILE_GPU_ZONE(context.gpu_profiler, raw_command_buffer,
                               "reflections");
        reflection_.dispatch(command_buffer, visibility_extent, frame_set, 0,
                             nullptr);
        barrier_compute_to_compute(command_buffer, targets_.reflection());
    }

    {
        VOXEL_PROFILE_GPU_ZONE(context.gpu_profiler, raw_command_buffer,
                               "composite hdr");
        composite_hdr_.dispatch(command_buffer, context.extent, frame_set, 0,
                                nullptr);
        barrier_compute_to_compute(command_buffer, targets_.color_current());
    }

    {
        VOXEL_PROFILE_GPU_ZONE(context.gpu_profiler, raw_command_buffer, "taa");
        taa_.dispatch(command_buffer, context.extent, frame_set, parity_,
                      nullptr);
        barrier_compute_to_compute(command_buffer,
                                   targets_.color_history(parity_));
        barrier_compute_to_compute(command_buffer,
                                   targets_.color_meta(parity_));
    }

    if (frame.environment.exposure_mode == ExposureMode::Auto) {
        VOXEL_PROFILE_GPU_ZONE(context.gpu_profiler, raw_command_buffer,
                               "exposure meter");
        exposure_meter_.dispatch(command_buffer, exposure_meter_extent,
                                 frame_set, parity_, nullptr);
        command_buffer.pipelineBarrier(
            vk::PipelineStageFlagBits::eComputeShader,
            vk::PipelineStageFlagBits::eHost, {},
            vk::MemoryBarrier{vk::AccessFlagBits::eShaderWrite,
                              vk::AccessFlagBits::eHostRead},
            {}, {});
    }

    if (frame.environment.bloom_enabled &&
        frame.environment.bloom_intensity > 0.0F) {
        VOXEL_PROFILE_GPU_ZONE(context.gpu_profiler, raw_command_buffer,
                               "bloom");
        bloom_down_.bind_images(0,
                                std::array{targets_.color_history(parity_).view,
                                           targets_.bloom_down(0).view});
        for (std::uint32_t level = 0; level < RenderTargetsVulkan::bloom_levels;
             ++level) {
            const BloomDownConstants constants{
                frame.environment.bloom_threshold /
                    auto_exposure_factor(frame.environment, history_),
                level == 0 ? 1U : 0U};
            bloom_down_.dispatch(command_buffer, targets_.bloom_extent(level),
                                 frame_set, level, &constants);
            barrier_compute_to_compute(command_buffer,
                                       targets_.bloom_down(level));
        }
        for (std::uint32_t level = RenderTargetsVulkan::bloom_levels - 1;
             level > 0; --level) {
            bloom_up_.dispatch(command_buffer, targets_.bloom_extent(level - 1),
                               frame_set, level - 1, nullptr);
            barrier_compute_to_compute(command_buffer,
                                       targets_.bloom_up(level - 1));
        }
    }

    if ((weather & weather_flag_sharp) != 0U) {
        VOXEL_PROFILE_GPU_ZONE(context.gpu_profiler, raw_command_buffer,
                               "sharp particles");
        particles_.record_sharp(context, targets_, frame_set);
    }

    composite_.bind_images(std::array{targets_.color_history(parity_).view,
                                      targets_.bloom_up(0).view,
                                      targets_.weather_layer().view});

    history_.view_projection = jittered_view_projection(frame, history_);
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
