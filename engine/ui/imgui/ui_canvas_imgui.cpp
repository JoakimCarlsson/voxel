#include "ui/imgui/ui_canvas_imgui.hpp"

#include "renderer/vulkan_buffers.hpp"

#include <algorithm>
#include <cmath>
#include <cstring>
#include <imgui.h>
#include <imgui_impl_vulkan.h>
#include <vk_mem_alloc.h>

namespace voxel {
namespace {

ImU32 to_packed(ui::Color4 color) {
    const auto channel = [](float value) {
        return static_cast<int>(
            std::lround(std::clamp(value, 0.0F, 1.0F) * 255.0F));
    };
    return IM_COL32(channel(color.r), channel(color.g), channel(color.b),
                    channel(color.a));
}

ImVec2 to_imgui(Vec2 value) {
    return ImVec2{value.x, value.y};
}

ImDrawList* draw_list() {
    return ImGui::GetBackgroundDrawList();
}

} // namespace

UiCanvasImgui::UiCanvasImgui(const RendererVulkanInterop& renderer)
    : device_{renderer.device}, physical_device_{renderer.physical_device},
      queue_{renderer.queue}, queue_family_{renderer.queue_family},
      allocator_{renderer.allocator} {
    const vk::CommandPoolCreateInfo info{
        vk::CommandPoolCreateFlagBits::eTransient, queue_family_};
    pool_ = device_.createCommandPool(info);
}

UiCanvasImgui::~UiCanvasImgui() {
    for (auto& entry : textures_) {
        destroy(entry.second);
    }
    textures_.clear();
    if (pool_) {
        device_.destroyCommandPool(pool_);
    }
}

void UiCanvasImgui::destroy(Texture& texture) noexcept {
    if (texture.descriptor) {
        ImGui_ImplVulkan_RemoveTexture(texture.descriptor);
    }
    if (texture.view) {
        device_.destroyImageView(texture.view);
    }
    if (texture.sampler) {
        device_.destroySampler(texture.sampler);
    }
    if (texture.image) {
        vmaDestroyImage(allocator_, texture.image, texture.allocation);
    }
    texture = Texture{};
}

void UiCanvasImgui::push_clip(const Rect2& rect) {
    draw_list()->PushClipRect(to_imgui(rect.position), to_imgui(rect.end()),
                              true);
}

void UiCanvasImgui::pop_clip() {
    draw_list()->PopClipRect();
}

void UiCanvasImgui::fill_rect(const Rect2& rect, ui::Color4 color,
                              float corner_radius) {
    const Vec2 position = offset() + rect.position;
    draw_list()->AddRectFilled(to_imgui(position),
                               to_imgui(position + rect.size), to_packed(color),
                               corner_radius);
}

void UiCanvasImgui::stroke_rect(const Rect2& rect, ui::Color4 color,
                                ui::Stroke stroke) {
    const Vec2 position = offset() + rect.position;
    draw_list()->AddRect(to_imgui(position), to_imgui(position + rect.size),
                         to_packed(color), stroke.corner_radius, 0,
                         stroke.width);
}

void UiCanvasImgui::fill_texture_rect(const Rect2& rect, ui::TextureId texture,
                                      const Rect2& uv, ui::Color4 modulate) {
    if (texture == ui::no_texture) {
        return;
    }
    const Vec2 position = offset() + rect.position;
    draw_list()->AddImage(static_cast<ImTextureID>(texture), to_imgui(position),
                          to_imgui(position + rect.size), to_imgui(uv.position),
                          to_imgui(uv.end()), to_packed(modulate));
}

void UiCanvasImgui::draw_line(ui::Segment segment, ui::Color4 color,
                              float width) {
    draw_list()->AddLine(to_imgui(offset() + segment.from),
                         to_imgui(offset() + segment.to), to_packed(color),
                         width);
}

void UiCanvasImgui::draw_text(Vec2 position, std::string_view text,
                              float font_size, ui::Color4 color) {
    if (text.empty()) {
        return;
    }
    draw_list()->AddText(ImGui::GetFont(), font_size,
                         to_imgui(offset() + position), to_packed(color),
                         text.data(), text.data() + text.size());
}

Vec2 UiCanvasImgui::measure_text(std::string_view text, float font_size) const {
    ImFont* font = ImGui::GetFont();
    if (font == nullptr) {
        return {static_cast<float>(text.size()) * font_size * 0.5F, font_size};
    }
    const ImVec2 measured = font->CalcTextSizeA(
        font_size, FLT_MAX, 0.0F, text.data(), text.data() + text.size());
    return {measured.x, std::max(measured.y, font_size)};
}

ui::FontMetrics UiCanvasImgui::metrics(float font_size) const {
    ImFont* font = ImGui::GetFont();
    if (font == nullptr) {
        return {font_size, font_size * 0.25F, font_size * 1.25F};
    }
    const ImFontBaked* baked = font->GetFontBaked(font_size);
    if (baked == nullptr) {
        return {font_size, font_size * 0.25F, font_size * 1.25F};
    }
    return {baked->Ascent, -baked->Descent, baked->Ascent - baked->Descent};
}

ui::TextureId UiCanvasImgui::create_texture(const Image& image) {
    if (image.empty() || image.pixels.size() < image.expected_bytes()) {
        return ui::no_texture;
    }

    Texture texture;
    const vk::ImageCreateInfo image_info{
        {},
        vk::ImageType::e2D,
        vk::Format::eR8G8B8A8Unorm,
        vk::Extent3D{image.width, image.height, 1},
        1,
        1,
        vk::SampleCountFlagBits::e1,
        vk::ImageTiling::eOptimal,
        vk::ImageUsageFlagBits::eTransferDst | vk::ImageUsageFlagBits::eSampled,
        vk::SharingMode::eExclusive};
    VmaAllocationCreateInfo allocation_info{};
    allocation_info.usage = VMA_MEMORY_USAGE_AUTO;
    VkImage raw_image{};
    const auto native = static_cast<VkImageCreateInfo>(image_info);
    require_vk(vmaCreateImage(allocator_, &native, &allocation_info, &raw_image,
                              &texture.allocation, nullptr),
               "failed to allocate a user interface texture");
    texture.image = raw_image;

    const auto bytes = static_cast<vk::DeviceSize>(image.expected_bytes());
    HostBuffer staging = create_host_buffer(
        allocator_, bytes, vk::BufferUsageFlagBits::eTransferSrc);
    write_host_buffer(allocator_, staging, image.pixels.data(), bytes);

    const vk::CommandBufferAllocateInfo command_info{
        pool_, vk::CommandBufferLevel::ePrimary, 1};
    const vk::CommandBuffer command =
        device_.allocateCommandBuffers(command_info).front();
    command.begin(vk::CommandBufferBeginInfo{
        vk::CommandBufferUsageFlagBits::eOneTimeSubmit});

    const vk::ImageSubresourceRange range{vk::ImageAspectFlagBits::eColor, 0, 1,
                                          0, 1};
    vk::ImageMemoryBarrier to_transfer{};
    to_transfer.oldLayout = vk::ImageLayout::eUndefined;
    to_transfer.newLayout = vk::ImageLayout::eTransferDstOptimal;
    to_transfer.image = texture.image;
    to_transfer.subresourceRange = range;
    to_transfer.dstAccessMask = vk::AccessFlagBits::eTransferWrite;
    command.pipelineBarrier(vk::PipelineStageFlagBits::eTopOfPipe,
                            vk::PipelineStageFlagBits::eTransfer, {}, {}, {},
                            to_transfer);

    vk::BufferImageCopy region{};
    region.imageSubresource =
        vk::ImageSubresourceLayers{vk::ImageAspectFlagBits::eColor, 0, 0, 1};
    region.imageExtent = vk::Extent3D{image.width, image.height, 1};
    command.copyBufferToImage(staging.buffer, texture.image,
                              vk::ImageLayout::eTransferDstOptimal, region);

    vk::ImageMemoryBarrier to_shader{};
    to_shader.oldLayout = vk::ImageLayout::eTransferDstOptimal;
    to_shader.newLayout = vk::ImageLayout::eShaderReadOnlyOptimal;
    to_shader.image = texture.image;
    to_shader.subresourceRange = range;
    to_shader.srcAccessMask = vk::AccessFlagBits::eTransferWrite;
    to_shader.dstAccessMask = vk::AccessFlagBits::eShaderRead;
    command.pipelineBarrier(vk::PipelineStageFlagBits::eTransfer,
                            vk::PipelineStageFlagBits::eFragmentShader, {}, {},
                            {}, to_shader);
    command.end();

    vk::SubmitInfo submit{};
    submit.commandBufferCount = 1;
    submit.pCommandBuffers = &command;
    queue_.submit(submit);
    queue_.waitIdle();
    device_.freeCommandBuffers(pool_, command);
    destroy_host_buffer(allocator_, staging);

    const vk::ImageViewCreateInfo view_info{
        {}, texture.image, vk::ImageViewType::e2D, vk::Format::eR8G8B8A8Unorm,
        {}, range};
    texture.view = device_.createImageView(view_info);

    vk::SamplerCreateInfo sampler_info{};
    sampler_info.magFilter = vk::Filter::eLinear;
    sampler_info.minFilter = vk::Filter::eLinear;
    sampler_info.addressModeU = vk::SamplerAddressMode::eRepeat;
    sampler_info.addressModeV = vk::SamplerAddressMode::eRepeat;
    sampler_info.addressModeW = vk::SamplerAddressMode::eRepeat;
    texture.sampler = device_.createSampler(sampler_info);

    texture.descriptor = ImGui_ImplVulkan_AddTexture(
        texture.sampler, texture.view,
        static_cast<VkImageLayout>(vk::ImageLayout::eShaderReadOnlyOptimal));

    const auto id = static_cast<ui::TextureId>(reinterpret_cast<std::uintptr_t>(
        static_cast<VkDescriptorSet>(texture.descriptor)));
    textures_.emplace(id, texture);
    return id;
}

void UiCanvasImgui::destroy_texture(ui::TextureId texture) {
    const auto found = textures_.find(texture);
    if (found == textures_.end()) {
        return;
    }
    device_.waitIdle();
    destroy(found->second);
    textures_.erase(found);
}

} // namespace voxel
