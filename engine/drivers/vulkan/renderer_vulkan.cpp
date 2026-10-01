#include "drivers/vulkan/renderer_vulkan.hpp"

#include "core/profiling.hpp"

#include <SDL3/SDL.h>
#include <SDL3/SDL_vulkan.h>

#if defined(__clang__)
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wnullability-completeness"
#pragma clang diagnostic ignored "-Wnullability-extension"
#pragma clang diagnostic ignored "-Wmissing-field-initializers"
#pragma clang diagnostic ignored "-Wunused-parameter"
#pragma clang diagnostic ignored "-Wunused-private-field"
#pragma clang diagnostic ignored "-Wunused-variable"
#endif
#define VMA_IMPLEMENTATION
#include <vk_mem_alloc.h>
#if defined(__clang__)
#pragma clang diagnostic pop
#endif

#include "drivers/vulkan/profiling_vulkan.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstring>
#include <limits>
#include <optional>
#include <stdexcept>
#include <string>
#include <vector>

namespace voxel {
namespace {

constexpr std::array required_device_extensions{
    VK_KHR_SWAPCHAIN_EXTENSION_NAME};

constexpr const char* portability_subset_extension =
    "VK_KHR_portability_subset";

/**
 * @brief Throws if a Vulkan call did not succeed.
 * @param result The result to check.
 * @param message Text for the exception, followed by the result code.
 * @throws std::runtime_error If result is not VK_SUCCESS.
 */
void require(VkResult result, const char* message) {
    if (result != VK_SUCCESS) {
        throw std::runtime_error{std::string{message} + " (VkResult " +
                                 std::to_string(result) + ")"};
    }
}

#ifndef NDEBUG
/** @brief Validation layer callback: logs the message through SDL and never
 * aborts the call. */
VKAPI_ATTR vk::Bool32 VKAPI_CALL
debug_callback(vk::DebugUtilsMessageSeverityFlagBitsEXT severity,
               vk::DebugUtilsMessageTypeFlagsEXT,
               const vk::DebugUtilsMessengerCallbackDataEXT* data, void*) {
    const auto priority =
        severity >= vk::DebugUtilsMessageSeverityFlagBitsEXT::eError
            ? SDL_LOG_PRIORITY_ERROR
            : SDL_LOG_PRIORITY_WARN;
    SDL_LogMessage(SDL_LOG_CATEGORY_GPU, priority, "%s", data->pMessage);
    return vk::False;
}

/** @brief Reports whether the instance layer is available. */
bool has_layer(const char* wanted) {
    const auto layers = vk::enumerateInstanceLayerProperties();
    return std::ranges::any_of(layers, [wanted](const auto& layer) {
        return std::strcmp(layer.layerName, wanted) == 0;
    });
}
#endif

/** @brief Reports whether the instance extension is available. */
bool has_instance_extension(const char* wanted) {
    const auto extensions = vk::enumerateInstanceExtensionProperties();
    return std::ranges::any_of(extensions, [wanted](const auto& extension) {
        return std::strcmp(extension.extensionName, wanted) == 0;
    });
}

vk::PhysicalDeviceVulkan13Features
/** @brief Queries the Vulkan 1.3 features a physical device supports. */
supported_features13(vk::PhysicalDevice device) {
    return device
        .getFeatures2<vk::PhysicalDeviceFeatures2,
                      vk::PhysicalDeviceVulkan13Features>()
        .get<vk::PhysicalDeviceVulkan13Features>();
}

/** @brief Reports whether a physical device supports the extension. */
bool has_device_extension(vk::PhysicalDevice device, const char* wanted) {
    const auto extensions = device.enumerateDeviceExtensionProperties();
    return std::ranges::any_of(extensions, [wanted](const auto& extension) {
        return std::strcmp(extension.extensionName, wanted) == 0;
    });
}

/** @brief Returns the first graphics queue family index of a device, if any. */
std::optional<std::uint32_t> graphics_family(vk::PhysicalDevice device) {
    const auto families = device.getQueueFamilyProperties();
    for (std::uint32_t index = 0; index < families.size(); ++index) {
        if (families[index].queueFlags & vk::QueueFlagBits::eGraphics) {
            return index;
        }
    }
    return std::nullopt;
}

/** @brief Returns the first graphics queue family that can also present to the
 * surface, if any. */
std::optional<std::uint32_t> graphics_present_family(vk::PhysicalDevice device,
                                                     vk::SurfaceKHR surface) {
    const auto families = device.getQueueFamilyProperties();
    for (std::uint32_t index = 0; index < families.size(); ++index) {
        if ((families[index].queueFlags & vk::QueueFlagBits::eGraphics) &&
            device.getSurfaceSupportKHR(index, surface)) {
            return index;
        }
    }
    return std::nullopt;
}

vk::
    CompositeAlphaFlagBitsKHR
    /**
     * @brief Picks the preferred supported composite alpha mode.
     * @throws std::runtime_error If none of the candidate modes is supported.
     */
    choose_composite_alpha(vk::CompositeAlphaFlagsKHR supported) {
    constexpr std::array choices{
        vk::CompositeAlphaFlagBitsKHR::eOpaque,
        vk::CompositeAlphaFlagBitsKHR::ePreMultiplied,
        vk::CompositeAlphaFlagBitsKHR::ePostMultiplied,
        vk::CompositeAlphaFlagBitsKHR::eInherit,
    };
    for (const auto choice : choices) {
        if (supported & choice) {
            return choice;
        }
    }
    throw std::runtime_error{
        "Surface exposes no supported composite alpha mode"};
}

} // namespace

RendererVulkan::RendererVulkan(SDL_Window* window) {
    try {
        initialize(window);
    } catch (...) {
        cleanup();
        throw;
    }
}

RendererVulkan::RendererVulkan(std::uint32_t width, std::uint32_t height) {
    headless_ = true;
    swapchain_extent_ = vk::Extent2D{width, height};
    try {
        initialize(nullptr);
    } catch (...) {
        cleanup();
        throw;
    }
}

RendererVulkan::~RendererVulkan() {
    cleanup();
}

void RendererVulkan::initialize(SDL_Window* window) {
    window_ = window;

    std::vector<const char*> extensions;
    if (!headless_) {
        std::uint32_t extension_count{};
        const char* const* sdl_extensions =
            SDL_Vulkan_GetInstanceExtensions(&extension_count);
        if (sdl_extensions == nullptr) {
            throw std::runtime_error{SDL_GetError()};
        }
        extensions.assign(sdl_extensions, sdl_extensions + extension_count);
    }
    std::vector<const char*> layers;
#ifndef NDEBUG
    constexpr const char* validation_layer = "VK_LAYER_KHRONOS_validation";
    if (has_layer(validation_layer)) {
        layers.push_back(validation_layer);
        extensions.push_back(VK_EXT_DEBUG_UTILS_EXTENSION_NAME);
    } else {
        SDL_LogWarn(SDL_LOG_CATEGORY_GPU,
                    "Vulkan validation layer is unavailable");
    }
#endif

    vk::InstanceCreateFlags instance_flags{};
    if (has_instance_extension(VK_KHR_PORTABILITY_ENUMERATION_EXTENSION_NAME)) {
        extensions.push_back(VK_KHR_PORTABILITY_ENUMERATION_EXTENSION_NAME);
        instance_flags |= vk::InstanceCreateFlagBits::eEnumeratePortabilityKHR;
    }

    const vk::ApplicationInfo application_info{
        "Voxel", VK_MAKE_VERSION(0, 1, 0), "Voxel Engine",
        VK_MAKE_VERSION(0, 1, 0), VK_API_VERSION_1_3};
    const auto create_instance =
        [&application_info,
         instance_flags](const std::vector<const char*>& used_layers,
                         const std::vector<const char*>& used_extensions) {
            const vk::InstanceCreateInfo instance_info{
                instance_flags,
                &application_info,
                static_cast<std::uint32_t>(used_layers.size()),
                used_layers.data(),
                static_cast<std::uint32_t>(used_extensions.size()),
                used_extensions.data()};
            return vk::createInstance(instance_info);
        };

    if (!layers.empty()) {
        try {
            instance_ = create_instance(layers, extensions);
        } catch (const vk::LayerNotPresentError&) {
            SDL_LogWarn(SDL_LOG_CATEGORY_GPU,
                        "Vulkan validation layer could not be loaded");
            layers.clear();
            std::erase_if(extensions, [](const char* name) {
                return std::strcmp(name, VK_EXT_DEBUG_UTILS_EXTENSION_NAME) ==
                       0;
            });
        }
    }
    if (!instance_) {
        instance_ = create_instance(layers, extensions);
    }

#ifndef NDEBUG
    if (!layers.empty()) {
        const vk::DebugUtilsMessengerCreateInfoEXT messenger_info{
            {},
            vk::DebugUtilsMessageSeverityFlagBitsEXT::eWarning |
                vk::DebugUtilsMessageSeverityFlagBitsEXT::eError,
            vk::DebugUtilsMessageTypeFlagBitsEXT::eGeneral |
                vk::DebugUtilsMessageTypeFlagBitsEXT::eValidation |
                vk::DebugUtilsMessageTypeFlagBitsEXT::ePerformance,
            debug_callback};
        const auto info =
            static_cast<VkDebugUtilsMessengerCreateInfoEXT>(messenger_info);
        const auto create_debug =
            reinterpret_cast<PFN_vkCreateDebugUtilsMessengerEXT>(
                vkGetInstanceProcAddr(static_cast<VkInstance>(instance_),
                                      "vkCreateDebugUtilsMessengerEXT"));
        if (create_debug != nullptr) {
            VkDebugUtilsMessengerEXT messenger{};
            require(create_debug(static_cast<VkInstance>(instance_), &info,
                                 nullptr, &messenger),
                    "Could not create Vulkan debug messenger");
            debug_messenger_ = messenger;
        }
    }
#endif

    if (!headless_) {
        VkSurfaceKHR raw_surface{};
        if (!SDL_Vulkan_CreateSurface(window_,
                                      static_cast<VkInstance>(instance_),
                                      nullptr, &raw_surface)) {
            throw std::runtime_error{SDL_GetError()};
        }
        surface_ = raw_surface;
    }

    for (const auto candidate : instance_.enumeratePhysicalDevices()) {
        const auto properties = candidate.getProperties();
        const auto features = supported_features13(candidate);
        if (properties.apiVersion < VK_API_VERSION_1_3 ||
            !features.dynamicRendering || !features.synchronization2) {
            continue;
        }
        if (headless_) {
            const auto family = graphics_family(candidate);
            if (family) {
                physical_device_ = candidate;
                graphics_queue_family_ = *family;
                break;
            }
            continue;
        }
        const auto family = graphics_present_family(candidate, surface_);
        if (family &&
            has_device_extension(candidate, VK_KHR_SWAPCHAIN_EXTENSION_NAME)) {
            const auto capabilities =
                candidate.getSurfaceCapabilitiesKHR(surface_);
            if (capabilities.supportedUsageFlags &
                vk::ImageUsageFlagBits::eColorAttachment) {
                physical_device_ = candidate;
                graphics_queue_family_ = *family;
                break;
            }
        }
    }
    if (!physical_device_) {
        throw std::runtime_error{
            "No Vulkan 1.3 device supports graphics, presentation, color "
            "attachments, dynamic rendering, and synchronization2"};
    }

    std::vector<const char*> device_extensions;
    if (!headless_) {
        device_extensions.assign(required_device_extensions.begin(),
                                 required_device_extensions.end());
    }
    if (has_device_extension(physical_device_, portability_subset_extension)) {
        device_extensions.push_back(portability_subset_extension);
    }
    const bool memory_budget = has_device_extension(
        physical_device_, VK_EXT_MEMORY_BUDGET_EXTENSION_NAME);
    if (memory_budget) {
        device_extensions.push_back(VK_EXT_MEMORY_BUDGET_EXTENSION_NAME);
    }

    constexpr float queue_priority = 1.0F;
    const vk::DeviceQueueCreateInfo queue_info{
        {}, graphics_queue_family_, 1, &queue_priority};
    vk::PhysicalDeviceVulkan13Features features13{};
    features13.dynamicRendering = vk::True;
    features13.synchronization2 = vk::True;
    features13.shaderDemoteToHelperInvocation =
        supported_features13(physical_device_).shaderDemoteToHelperInvocation;
    vk::PhysicalDeviceFeatures features{};
    features.pipelineStatisticsQuery =
        physical_device_.getFeatures().pipelineStatisticsQuery;
    pipeline_statistics_ = features.pipelineStatisticsQuery == vk::True;
    const vk::DeviceCreateInfo device_info{
        {},
        1,
        &queue_info,
        0,
        nullptr,
        static_cast<std::uint32_t>(device_extensions.size()),
        device_extensions.data(),
        &features,
        &features13};
    device_ = physical_device_.createDevice(device_info);
    graphics_queue_ = device_.getQueue(graphics_queue_family_, 0);

    VmaAllocatorCreateInfo allocator_info{};
    allocator_info.vulkanApiVersion = VK_API_VERSION_1_3;
    allocator_info.instance = static_cast<VkInstance>(instance_);
    allocator_info.physicalDevice =
        static_cast<VkPhysicalDevice>(physical_device_);
    allocator_info.device = static_cast<VkDevice>(device_);
    if (memory_budget) {
        allocator_info.flags |= VMA_ALLOCATOR_CREATE_EXT_MEMORY_BUDGET_BIT;
    }
    require(vmaCreateAllocator(&allocator_info, &allocator_),
            "Could not create VMA allocator");

    command_pool_ = device_.createCommandPool(vk::CommandPoolCreateInfo{
        vk::CommandPoolCreateFlagBits::eResetCommandBuffer,
        graphics_queue_family_});
    command_buffer_ =
        device_
            .allocateCommandBuffers(vk::CommandBufferAllocateInfo{
                command_pool_, vk::CommandBufferLevel::ePrimary, 1})
            .front();
    image_available_ = device_.createSemaphore({});
    frame_fence_ = device_.createFence(
        vk::FenceCreateInfo{vk::FenceCreateFlagBits::eSignaled});

    if (headless_) {
        create_offscreen_target();
    } else {
        int pixel_width{};
        int pixel_height{};
        if (!SDL_GetWindowSizeInPixels(window_, &pixel_width, &pixel_height)) {
            throw std::runtime_error{SDL_GetError()};
        }
        create_swapchain(pixel_width, pixel_height);
    }

    gpu_profiler_ = std::make_unique<GpuProfilerVulkan>(GpuProfilerDevice{
        physical_device_, device_, graphics_queue_, graphics_queue_family_,
        command_buffer_, pipeline_statistics_});
}

RendererVulkanInterop RendererVulkan::interop() const noexcept {
    return RendererVulkanInterop{instance_,       physical_device_,
                                 device_,         graphics_queue_family_,
                                 graphics_queue_, swapchain_format_,
                                 depth_format,    min_image_count_,
                                 image_count_,    allocator_};
}

void RendererVulkan::request_resize() noexcept {
    resize_requested_ = true;
}

void RendererVulkan::set_vsync(bool enabled) noexcept {
    vsync_ = enabled;
    resize_requested_ = true;
}

void RendererVulkan::create_swapchain(int pixel_width, int pixel_height) {
    const auto capabilities =
        physical_device_.getSurfaceCapabilitiesKHR(surface_);
    const auto formats = physical_device_.getSurfaceFormatsKHR(surface_);
    if (formats.empty()) {
        throw std::runtime_error{"Vulkan surface exposes no image formats"};
    }

    auto chosen_format = formats.front();
    for (const auto& format : formats) {
        if (format.format == vk::Format::eB8G8R8A8Srgb &&
            format.colorSpace == vk::ColorSpaceKHR::eSrgbNonlinear) {
            chosen_format = format;
            break;
        }
    }

    swapchain_format_ = chosen_format.format;
    min_image_count_ = std::max(capabilities.minImageCount, 2U);
    image_count_ = std::max(capabilities.minImageCount + 1, min_image_count_);
    if (capabilities.maxImageCount != 0) {
        image_count_ = std::min(image_count_, capabilities.maxImageCount);
    }

    vk::Extent2D extent{};
    if (capabilities.currentExtent.width !=
        std::numeric_limits<std::uint32_t>::max()) {
        extent = capabilities.currentExtent;
    } else {
        extent.width = std::clamp(static_cast<std::uint32_t>(pixel_width),
                                  capabilities.minImageExtent.width,
                                  capabilities.maxImageExtent.width);
        extent.height = std::clamp(static_cast<std::uint32_t>(pixel_height),
                                   capabilities.minImageExtent.height,
                                   capabilities.maxImageExtent.height);
    }
    if (extent.width == 0 || extent.height == 0) {
        resize_requested_ = true;
        return;
    }

    vk::PresentModeKHR present_mode = vk::PresentModeKHR::eFifo;
    if (!vsync_) {
        const auto modes = physical_device_.getSurfacePresentModesKHR(surface_);
        for (const auto wanted :
             {vk::PresentModeKHR::eImmediate, vk::PresentModeKHR::eMailbox}) {
            if (std::ranges::find(modes, wanted) != modes.end()) {
                present_mode = wanted;
                break;
            }
        }
    }

    const vk::SwapchainCreateInfoKHR info{
        {},
        surface_,
        image_count_,
        chosen_format.format,
        chosen_format.colorSpace,
        extent,
        1,
        vk::ImageUsageFlagBits::eColorAttachment,
        vk::SharingMode::eExclusive,
        0,
        nullptr,
        capabilities.currentTransform,
        choose_composite_alpha(capabilities.supportedCompositeAlpha),
        present_mode,
        true,
        {}};
    swapchain_ = device_.createSwapchainKHR(info);
    swapchain_extent_ = extent;
    swapchain_images_ = device_.getSwapchainImagesKHR(swapchain_);
    image_count_ = static_cast<std::uint32_t>(swapchain_images_.size());
    image_initialized_.assign(swapchain_images_.size(), false);
    swapchain_views_.reserve(swapchain_images_.size());
    for (const auto image : swapchain_images_) {
        swapchain_views_.push_back(
            device_.createImageView(vk::ImageViewCreateInfo{
                {},
                image,
                vk::ImageViewType::e2D,
                swapchain_format_,
                {},
                vk::ImageSubresourceRange{vk::ImageAspectFlagBits::eColor, 0, 1,
                                          0, 1}}));
    }
    render_finished_.reserve(swapchain_images_.size());
    for (std::size_t index = 0; index < swapchain_images_.size(); ++index) {
        render_finished_.push_back(device_.createSemaphore({}));
    }
    create_depth_attachment(extent);
    resize_requested_ = false;
}

void RendererVulkan::create_offscreen_target() {
    swapchain_format_ = vk::Format::eR8G8B8A8Srgb;
    min_image_count_ = 1;
    image_count_ = 1;

    const VkImageCreateInfo image_info = vk::ImageCreateInfo{
        {},
        vk::ImageType::e2D,
        swapchain_format_,
        vk::Extent3D{swapchain_extent_.width, swapchain_extent_.height, 1},
        1,
        1,
        vk::SampleCountFlagBits::e1,
        vk::ImageTiling::eOptimal,
        vk::ImageUsageFlagBits::eColorAttachment |
            vk::ImageUsageFlagBits::eTransferSrc,
        vk::SharingMode::eExclusive,
        0,
        nullptr,
        vk::ImageLayout::eUndefined};

    VmaAllocationCreateInfo allocation_info{};
    allocation_info.usage = VMA_MEMORY_USAGE_AUTO;
    require(vmaCreateImage(allocator_, &image_info, &allocation_info,
                           &color_image_, &color_allocation_, nullptr),
            "Could not create the offscreen colour target");

    swapchain_images_.assign(1, vk::Image{color_image_});
    image_initialized_.assign(1, false);
    swapchain_views_.push_back(device_.createImageView(vk::ImageViewCreateInfo{
        {},
        vk::Image{color_image_},
        vk::ImageViewType::e2D,
        swapchain_format_,
        {},
        vk::ImageSubresourceRange{vk::ImageAspectFlagBits::eColor, 0, 1, 0,
                                  1}}));
    create_depth_attachment(swapchain_extent_);
    resize_requested_ = false;
}

void RendererVulkan::set_render_extent(vk::Extent2D extent) noexcept {
    requested_render_extent_ = extent;
}

vk::Extent2D RendererVulkan::effective_render_extent() const noexcept {
    if (headless_ || requested_render_extent_.width == 0 ||
        requested_render_extent_.height == 0) {
        return swapchain_extent_;
    }
    return requested_render_extent_;
}

vk::Rect2D RendererVulkan::present_rect(vk::Extent2D render) const noexcept {
    const float scale = std::min(static_cast<float>(swapchain_extent_.width) /
                                     static_cast<float>(render.width),
                                 static_cast<float>(swapchain_extent_.height) /
                                     static_cast<float>(render.height));
    const auto width = static_cast<std::uint32_t>(
        std::lround(static_cast<float>(render.width) * scale));
    const auto height = static_cast<std::uint32_t>(
        std::lround(static_cast<float>(render.height) * scale));
    const auto clamped_width = std::min(width, swapchain_extent_.width);
    const auto clamped_height = std::min(height, swapchain_extent_.height);
    return vk::Rect2D{{static_cast<std::int32_t>(
                           (swapchain_extent_.width - clamped_width) / 2),
                       static_cast<std::int32_t>(
                           (swapchain_extent_.height - clamped_height) / 2)},
                      {clamped_width, clamped_height}};
}

void RendererVulkan::create_scene_depth(vk::Extent2D extent) {
    const VkImageCreateInfo image_info =
        vk::ImageCreateInfo{{},
                            vk::ImageType::e2D,
                            depth_format,
                            vk::Extent3D{extent.width, extent.height, 1},
                            1,
                            1,
                            vk::SampleCountFlagBits::e1,
                            vk::ImageTiling::eOptimal,
                            vk::ImageUsageFlagBits::eDepthStencilAttachment,
                            vk::SharingMode::eExclusive,
                            0,
                            nullptr,
                            vk::ImageLayout::eUndefined};
    VmaAllocationCreateInfo allocation_info{};
    allocation_info.usage = VMA_MEMORY_USAGE_AUTO;
    require(vmaCreateImage(allocator_, &image_info, &allocation_info,
                           &scene_depth_image_, &scene_depth_allocation_,
                           nullptr),
            "Could not create the Vulkan scene depth attachment");
    scene_depth_view_ = device_.createImageView(vk::ImageViewCreateInfo{
        {},
        vk::Image{scene_depth_image_},
        vk::ImageViewType::e2D,
        depth_format,
        {},
        vk::ImageSubresourceRange{vk::ImageAspectFlagBits::eDepth, 0, 1, 0,
                                  1}});
    scene_depth_extent_ = extent;
}

void RendererVulkan::destroy_scene_depth() noexcept {
    if (device_ && scene_depth_view_) {
        device_.destroyImageView(scene_depth_view_);
    }
    scene_depth_view_ = nullptr;
    if (allocator_ != nullptr && scene_depth_image_ != nullptr) {
        vmaDestroyImage(allocator_, scene_depth_image_,
                        scene_depth_allocation_);
    }
    scene_depth_image_ = nullptr;
    scene_depth_allocation_ = nullptr;
    scene_depth_extent_ = vk::Extent2D{};
}

void RendererVulkan::create_depth_attachment(vk::Extent2D extent) {
    const VkImageCreateInfo image_info =
        vk::ImageCreateInfo{{},
                            vk::ImageType::e2D,
                            depth_format,
                            vk::Extent3D{extent.width, extent.height, 1},
                            1,
                            1,
                            vk::SampleCountFlagBits::e1,
                            vk::ImageTiling::eOptimal,
                            vk::ImageUsageFlagBits::eDepthStencilAttachment,
                            vk::SharingMode::eExclusive,
                            0,
                            nullptr,
                            vk::ImageLayout::eUndefined};

    VmaAllocationCreateInfo allocation_info{};
    allocation_info.usage = VMA_MEMORY_USAGE_AUTO;
    require(vmaCreateImage(allocator_, &image_info, &allocation_info,
                           &depth_image_, &depth_allocation_, nullptr),
            "Could not create the Vulkan depth attachment");

    depth_view_ = device_.createImageView(vk::ImageViewCreateInfo{
        {},
        vk::Image{depth_image_},
        vk::ImageViewType::e2D,
        depth_format,
        {},
        vk::ImageSubresourceRange{vk::ImageAspectFlagBits::eDepth, 0, 1, 0,
                                  1}});
}

void RendererVulkan::destroy_swapchain() noexcept {
    if (allocator_ != nullptr && color_image_ != nullptr) {
        if (device_) {
            for (const auto view : swapchain_views_) {
                device_.destroyImageView(view);
            }
        }
        swapchain_views_.clear();
        vmaDestroyImage(allocator_, color_image_, color_allocation_);
        color_image_ = nullptr;
        color_allocation_ = nullptr;
    }
    destroy_scene_depth();
    if (device_ && depth_view_) {
        device_.destroyImageView(depth_view_);
    }
    depth_view_ = nullptr;
    if (allocator_ != nullptr && depth_image_ != nullptr) {
        vmaDestroyImage(allocator_, depth_image_, depth_allocation_);
    }
    depth_image_ = nullptr;
    depth_allocation_ = nullptr;
    if (device_) {
        for (const auto view : swapchain_views_) {
            device_.destroyImageView(view);
        }
        for (const auto semaphore : render_finished_) {
            device_.destroySemaphore(semaphore);
        }
    }
    swapchain_views_.clear();
    render_finished_.clear();
    if (device_ && swapchain_) {
        device_.destroySwapchainKHR(swapchain_);
    }
    swapchain_ = nullptr;
    swapchain_images_.clear();
    image_initialized_.clear();
}

void RendererVulkan::recreate_swapchain(int pixel_width, int pixel_height) {
    if (device_) {
        device_.waitIdle();
    }
    destroy_swapchain();
    create_swapchain(pixel_width, pixel_height);
}

void RendererVulkan::finish_profile() {
    if (!device_ || !frame_fence_ || gpu_profiler_ == nullptr) {
        return;
    }
    const VkFence raw_fence = static_cast<VkFence>(frame_fence_);
    require(vkWaitForFences(static_cast<VkDevice>(device_), 1, &raw_fence,
                            VK_TRUE, UINT64_MAX),
            "Could not wait for the Vulkan frame fence");
    gpu_profiler_->collect();
}

void RendererVulkan::record_memory_counters() const {
    if (allocator_ == nullptr || !profiling()) {
        return;
    }
    const VkPhysicalDeviceMemoryProperties* properties = nullptr;
    vmaGetMemoryProperties(allocator_, &properties);
    std::array<VmaBudget, VK_MAX_MEMORY_HEAPS> budgets{};
    vmaGetHeapBudgets(allocator_, budgets.data());
    double device_usage = 0.0;
    double device_budget = 0.0;
    double allocated = 0.0;
    for (std::uint32_t heap = 0; heap < properties->memoryHeapCount; ++heap) {
        allocated +=
            static_cast<double>(budgets[heap].statistics.allocationBytes);
        if ((properties->memoryHeaps[heap].flags &
             VK_MEMORY_HEAP_DEVICE_LOCAL_BIT) != 0) {
            device_usage += static_cast<double>(budgets[heap].usage);
            device_budget += static_cast<double>(budgets[heap].budget);
        }
    }
    constexpr double bytes_per_megabyte = 1024.0 * 1024.0;
    static const ProfileName usage_name{"gpu/device memory used MB"};
    static const ProfileName budget_name{"gpu/device memory budget MB"};
    static const ProfileName allocated_name{"gpu/allocated MB"};
    profile_counter(usage_name, device_usage / bytes_per_megabyte);
    profile_counter(budget_name, device_budget / bytes_per_megabyte);
    profile_counter(allocated_name, allocated / bytes_per_megabyte);
}

void RendererVulkan::draw(int pixel_width, int pixel_height,
                          std::array<float, 4> clear_color,
                          const FramePasses& passes) {
    VOXEL_PROFILE_FUNCTION;
    if (!headless_ && (!swapchain_ || resize_requested_)) {
        VOXEL_PROFILE_ZONE("recreate swapchain");
        recreate_swapchain(pixel_width, pixel_height);
    }
    if (!headless_ && !swapchain_) {
        return;
    }

    const VkFence raw_fence = static_cast<VkFence>(frame_fence_);
    {
        VOXEL_PROFILE_ZONE("present wait");
        require(vkWaitForFences(static_cast<VkDevice>(device_), 1, &raw_fence,
                                VK_TRUE, UINT64_MAX),
                "Could not wait for the Vulkan frame fence");
    }
    gpu_profiler_->collect();
    record_memory_counters();

    std::uint32_t image_index{};
    if (!headless_) {
        VkResult acquire{};
        {
            VOXEL_PROFILE_ZONE("acquire");
            acquire = vkAcquireNextImageKHR(
                static_cast<VkDevice>(device_),
                static_cast<VkSwapchainKHR>(swapchain_), UINT64_MAX,
                static_cast<VkSemaphore>(image_available_), VK_NULL_HANDLE,
                &image_index);
        }
        if (acquire == VK_ERROR_OUT_OF_DATE_KHR) {
            resize_requested_ = true;
            return;
        }
        if (acquire != VK_SUCCESS && acquire != VK_SUBOPTIMAL_KHR) {
            require(acquire, "Could not acquire a Vulkan swapchain image");
        }
        if (acquire == VK_SUBOPTIMAL_KHR) {
            resize_requested_ = true;
        }
    }
    require(vkResetFences(static_cast<VkDevice>(device_), 1, &raw_fence),
            "Could not reset the Vulkan frame fence");
    require(
        vkResetCommandBuffer(static_cast<VkCommandBuffer>(command_buffer_), 0),
        "Could not reset the Vulkan command buffer");

    const vk::Extent2D render_extent = effective_render_extent();
    const bool scaled = render_extent != swapchain_extent_;
    if (scaled &&
        (scene_depth_extent_ != render_extent || !scene_depth_view_)) {
        device_.waitIdle();
        destroy_scene_depth();
        create_scene_depth(render_extent);
    } else if (!scaled && scene_depth_view_) {
        device_.waitIdle();
        destroy_scene_depth();
    }
    const vk::ImageView offscreen_depth =
        scaled ? scene_depth_view_ : depth_view_;
    const vk::Image offscreen_depth_image =
        scaled ? vk::Image{scene_depth_image_} : vk::Image{depth_image_};
    const vk::Rect2D present = present_rect(render_extent);

    const vk::CommandBufferBeginInfo begin_info{
        vk::CommandBufferUsageFlagBits::eOneTimeSubmit};
    command_buffer_.begin(begin_info);
    gpu_profiler_->begin_frame(command_buffer_);

    {
        VOXEL_PROFILE_ZONE("record");
        VOXEL_PROFILE_GPU_ZONE(gpu_profiler_.get(),
                               static_cast<VkCommandBuffer>(command_buffer_),
                               "frame");

        constexpr vk::ImageSubresourceRange color_range{
            vk::ImageAspectFlagBits::eColor, 0, 1, 0, 1};
        const vk::ImageMemoryBarrier to_attachment{
            {},
            vk::AccessFlagBits::eColorAttachmentWrite,
            !image_initialized_[image_index] ? vk::ImageLayout::eUndefined
            : headless_ ? vk::ImageLayout::eColorAttachmentOptimal
                        : vk::ImageLayout::ePresentSrcKHR,
            vk::ImageLayout::eColorAttachmentOptimal,
            VK_QUEUE_FAMILY_IGNORED,
            VK_QUEUE_FAMILY_IGNORED,
            swapchain_images_[image_index],
            color_range};
        command_buffer_.pipelineBarrier(
            vk::PipelineStageFlagBits::eTopOfPipe,
            vk::PipelineStageFlagBits::eColorAttachmentOutput, {}, {}, {},
            to_attachment);

        constexpr vk::ImageSubresourceRange depth_range{
            vk::ImageAspectFlagBits::eDepth, 0, 1, 0, 1};
        const vk::ImageMemoryBarrier to_depth{
            {},
            vk::AccessFlagBits::eDepthStencilAttachmentRead |
                vk::AccessFlagBits::eDepthStencilAttachmentWrite,
            vk::ImageLayout::eUndefined,
            vk::ImageLayout::eDepthAttachmentOptimal,
            VK_QUEUE_FAMILY_IGNORED,
            VK_QUEUE_FAMILY_IGNORED,
            offscreen_depth_image,
            depth_range};
        command_buffer_.pipelineBarrier(
            vk::PipelineStageFlagBits::eTopOfPipe,
            vk::PipelineStageFlagBits::eEarlyFragmentTests |
                vk::PipelineStageFlagBits::eLateFragmentTests,
            {}, {}, {}, to_depth);
        if (scaled) {
            const vk::ImageMemoryBarrier to_present_depth{
                {},
                vk::AccessFlagBits::eDepthStencilAttachmentRead |
                    vk::AccessFlagBits::eDepthStencilAttachmentWrite,
                vk::ImageLayout::eUndefined,
                vk::ImageLayout::eDepthAttachmentOptimal,
                VK_QUEUE_FAMILY_IGNORED,
                VK_QUEUE_FAMILY_IGNORED,
                vk::Image{depth_image_},
                depth_range};
            command_buffer_.pipelineBarrier(
                vk::PipelineStageFlagBits::eTopOfPipe,
                vk::PipelineStageFlagBits::eEarlyFragmentTests |
                    vk::PipelineStageFlagBits::eLateFragmentTests,
                {}, {}, {}, to_present_depth);
        }

        const bool has_offscreen = static_cast<bool>(passes.record_offscreen);
        if (has_offscreen) {
            passes.record_offscreen(OffscreenContext{
                command_buffer_, render_extent, offscreen_depth, depth_format,
                gpu_profiler_.get()});
            if (!scaled) {
                const vk::ImageMemoryBarrier depth_reuse{
                    vk::AccessFlagBits::eDepthStencilAttachmentWrite,
                    vk::AccessFlagBits::eDepthStencilAttachmentRead |
                        vk::AccessFlagBits::eDepthStencilAttachmentWrite,
                    vk::ImageLayout::eDepthAttachmentOptimal,
                    vk::ImageLayout::eDepthAttachmentOptimal,
                    VK_QUEUE_FAMILY_IGNORED,
                    VK_QUEUE_FAMILY_IGNORED,
                    vk::Image{depth_image_},
                    depth_range};
                command_buffer_.pipelineBarrier(
                    vk::PipelineStageFlagBits::eLateFragmentTests,
                    vk::PipelineStageFlagBits::eEarlyFragmentTests |
                        vk::PipelineStageFlagBits::eLateFragmentTests,
                    {}, {}, {}, depth_reuse);
            }
        }

        const std::array<float, 4> bars{0.0F, 0.0F, 0.0F, 1.0F};
        const vk::ClearValue clear_value{
            vk::ClearColorValue{scaled ? bars : clear_color}};
        const vk::RenderingAttachmentInfo color_attachment{
            swapchain_views_[image_index],
            vk::ImageLayout::eColorAttachmentOptimal,
            vk::ResolveModeFlagBits::eNone,
            {},
            vk::ImageLayout::eUndefined,
            vk::AttachmentLoadOp::eClear,
            vk::AttachmentStoreOp::eStore,
            clear_value};
        constexpr vk::ClearValue depth_clear{
            vk::ClearDepthStencilValue{0.0F, 0}};
        const vk::RenderingAttachmentInfo depth_attachment{
            depth_view_,
            vk::ImageLayout::eDepthAttachmentOptimal,
            vk::ResolveModeFlagBits::eNone,
            {},
            vk::ImageLayout::eUndefined,
            (has_offscreen && !scaled) ? vk::AttachmentLoadOp::eLoad
                                       : vk::AttachmentLoadOp::eClear,
            vk::AttachmentStoreOp::eDontCare,
            depth_clear};
        const vk::RenderingInfo rendering_info{
            {},
            vk::Rect2D{{0, 0}, swapchain_extent_},
            1,
            0,
            1,
            &color_attachment,
            &depth_attachment};

        command_buffer_.beginRendering(rendering_info);
        if (passes.record_scene) {
            passes.record_scene(RecordContext{
                command_buffer_, swapchain_extent_, render_extent, present,
                swapchain_format_, depth_format, gpu_profiler_.get()});
        }
        if (passes.record_overlay) {
            VOXEL_PROFILE_GPU_ZONE(
                gpu_profiler_.get(),
                static_cast<VkCommandBuffer>(command_buffer_), "overlay");
            passes.record_overlay(command_buffer_);
        }
        command_buffer_.endRendering();

        if (capture_requested_) {
            copy_for_capture(swapchain_images_[image_index], swapchain_extent_);
        }

        if (!headless_) {
            const vk::ImageMemoryBarrier to_present{
                vk::AccessFlagBits::eColorAttachmentWrite,
                {},
                vk::ImageLayout::eColorAttachmentOptimal,
                vk::ImageLayout::ePresentSrcKHR,
                VK_QUEUE_FAMILY_IGNORED,
                VK_QUEUE_FAMILY_IGNORED,
                swapchain_images_[image_index],
                color_range};
            command_buffer_.pipelineBarrier(
                vk::PipelineStageFlagBits::eColorAttachmentOutput,
                vk::PipelineStageFlagBits::eBottomOfPipe, {}, {}, {},
                to_present);
        }
    }

    gpu_profiler_->end_frame(command_buffer_);
    command_buffer_.end();
    image_initialized_[image_index] = true;

    {
        VOXEL_PROFILE_ZONE("submit");
        const VkPipelineStageFlags wait_stage =
            VK_PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT;
        const VkSemaphore wait_semaphore =
            static_cast<VkSemaphore>(image_available_);
        const VkCommandBuffer raw_command =
            static_cast<VkCommandBuffer>(command_buffer_);
        if (headless_) {
            const VkSubmitInfo submit_info{VK_STRUCTURE_TYPE_SUBMIT_INFO,
                                           nullptr,
                                           0,
                                           nullptr,
                                           nullptr,
                                           1,
                                           &raw_command,
                                           0,
                                           nullptr};
            require(vkQueueSubmit(static_cast<VkQueue>(graphics_queue_), 1,
                                  &submit_info,
                                  static_cast<VkFence>(frame_fence_)),
                    "Could not submit the offscreen frame");
        } else {
            const VkSemaphore signal_semaphore =
                static_cast<VkSemaphore>(render_finished_[image_index]);
            const VkSubmitInfo submit_info{VK_STRUCTURE_TYPE_SUBMIT_INFO,
                                           nullptr,
                                           1,
                                           &wait_semaphore,
                                           &wait_stage,
                                           1,
                                           &raw_command,
                                           1,
                                           &signal_semaphore};
            require(vkQueueSubmit(static_cast<VkQueue>(graphics_queue_), 1,
                                  &submit_info,
                                  static_cast<VkFence>(frame_fence_)),
                    "Could not submit the Vulkan frame");

            const VkSwapchainKHR raw_swapchain =
                static_cast<VkSwapchainKHR>(swapchain_);
            const VkPresentInfoKHR present_info{
                VK_STRUCTURE_TYPE_PRESENT_INFO_KHR,
                nullptr,
                1,
                &signal_semaphore,
                1,
                &raw_swapchain,
                &image_index,
                nullptr};
            const VkResult present = vkQueuePresentKHR(
                static_cast<VkQueue>(graphics_queue_), &present_info);
            if (present == VK_ERROR_OUT_OF_DATE_KHR ||
                present == VK_SUBOPTIMAL_KHR) {
                resize_requested_ = true;
            } else {
                require(present, "Could not present the Vulkan frame");
            }
        }
    }

    if (capture_requested_) {
        VOXEL_PROFILE_ZONE("read capture");
        read_capture(swapchain_extent_);
    }
}

void RendererVulkan::request_capture() noexcept {
    capture_requested_ = true;
}

bool RendererVulkan::capture_pending() const noexcept {
    return capture_requested_;
}

bool RendererVulkan::take_capture(Image& out) {
    if (!capture_ready_) {
        return false;
    }
    out = std::move(capture_);
    capture_ = Image{};
    capture_ready_ = false;
    return true;
}

void RendererVulkan::copy_for_capture(vk::Image image, vk::Extent2D extent) {
    const std::size_t wanted =
        static_cast<std::size_t>(extent.width) * extent.height * 4;
    if (wanted == 0) {
        return;
    }
    if (capture_buffer_ == nullptr || capture_bytes_ < wanted) {
        if (capture_buffer_ != nullptr) {
            vmaDestroyBuffer(allocator_, capture_buffer_, capture_allocation_);
            capture_buffer_ = nullptr;
        }
        const VkBufferCreateInfo buffer_info =
            vk::BufferCreateInfo{{},
                                 wanted,
                                 vk::BufferUsageFlagBits::eTransferDst,
                                 vk::SharingMode::eExclusive};
        VmaAllocationCreateInfo allocation_info{};
        allocation_info.usage = VMA_MEMORY_USAGE_AUTO;
        allocation_info.flags = VMA_ALLOCATION_CREATE_HOST_ACCESS_RANDOM_BIT |
                                VMA_ALLOCATION_CREATE_MAPPED_BIT;
        require(vmaCreateBuffer(allocator_, &buffer_info, &allocation_info,
                                &capture_buffer_, &capture_allocation_,
                                nullptr),
                "Could not create the Vulkan capture buffer");
        capture_bytes_ = wanted;
    }

    constexpr vk::ImageSubresourceRange color_range{
        vk::ImageAspectFlagBits::eColor, 0, 1, 0, 1};
    const vk::ImageMemoryBarrier to_source{
        vk::AccessFlagBits::eColorAttachmentWrite,
        vk::AccessFlagBits::eTransferRead,
        vk::ImageLayout::eColorAttachmentOptimal,
        vk::ImageLayout::eTransferSrcOptimal,
        VK_QUEUE_FAMILY_IGNORED,
        VK_QUEUE_FAMILY_IGNORED,
        image,
        color_range};
    command_buffer_.pipelineBarrier(
        vk::PipelineStageFlagBits::eColorAttachmentOutput,
        vk::PipelineStageFlagBits::eTransfer, {}, {}, {}, to_source);

    const vk::BufferImageCopy region{
        0,
        0,
        0,
        vk::ImageSubresourceLayers{vk::ImageAspectFlagBits::eColor, 0, 0, 1},
        vk::Offset3D{0, 0, 0},
        vk::Extent3D{extent.width, extent.height, 1}};
    command_buffer_.copyImageToBuffer(image,
                                      vk::ImageLayout::eTransferSrcOptimal,
                                      vk::Buffer{capture_buffer_}, region);

    const vk::ImageMemoryBarrier back_to_attachment{
        vk::AccessFlagBits::eTransferRead,
        vk::AccessFlagBits::eColorAttachmentWrite,
        vk::ImageLayout::eTransferSrcOptimal,
        vk::ImageLayout::eColorAttachmentOptimal,
        VK_QUEUE_FAMILY_IGNORED,
        VK_QUEUE_FAMILY_IGNORED,
        image,
        color_range};
    command_buffer_.pipelineBarrier(
        vk::PipelineStageFlagBits::eTransfer,
        vk::PipelineStageFlagBits::eColorAttachmentOutput, {}, {}, {},
        back_to_attachment);
}

void RendererVulkan::read_capture(vk::Extent2D extent) {
    capture_requested_ = false;
    if (capture_buffer_ == nullptr) {
        return;
    }
    const VkFence raw_fence = static_cast<VkFence>(frame_fence_);
    require(vkWaitForFences(static_cast<VkDevice>(device_), 1, &raw_fence,
                            VK_TRUE, UINT64_MAX),
            "Could not wait for the Vulkan capture");

    void* mapped = nullptr;
    require(vmaMapMemory(allocator_, capture_allocation_, &mapped),
            "Could not map the Vulkan capture buffer");
    require(vmaInvalidateAllocation(allocator_, capture_allocation_, 0,
                                    VK_WHOLE_SIZE),
            "Could not invalidate the Vulkan capture buffer");

    capture_.width = extent.width;
    capture_.height = extent.height;
    capture_.pixels.resize(capture_.expected_bytes());
    const auto* source = static_cast<const std::uint8_t*>(mapped);
    const bool swap_red_and_blue =
        swapchain_format_ == vk::Format::eB8G8R8A8Unorm ||
        swapchain_format_ == vk::Format::eB8G8R8A8Srgb;
    for (std::size_t at = 0; at + 3 < capture_.pixels.size(); at += 4) {
        const std::uint8_t first = source[at];
        const std::uint8_t second = source[at + 1];
        const std::uint8_t third = source[at + 2];
        capture_.pixels[at] = swap_red_and_blue ? third : first;
        capture_.pixels[at + 1] = second;
        capture_.pixels[at + 2] = swap_red_and_blue ? first : third;
        capture_.pixels[at + 3] = 255;
    }
    vmaUnmapMemory(allocator_, capture_allocation_);
    capture_ready_ = true;
}

void RendererVulkan::cleanup() noexcept {
    if (device_) {
        static_cast<void>(vkDeviceWaitIdle(static_cast<VkDevice>(device_)));
    }
    if (allocator_ != nullptr && capture_buffer_ != nullptr) {
        vmaDestroyBuffer(allocator_, capture_buffer_, capture_allocation_);
    }
    capture_buffer_ = nullptr;
    capture_allocation_ = nullptr;
    capture_bytes_ = 0;
    destroy_swapchain();
    gpu_profiler_.reset();
    if (device_ && frame_fence_)
        device_.destroyFence(frame_fence_);
    if (device_ && image_available_)
        device_.destroySemaphore(image_available_);
    if (device_ && command_pool_)
        device_.destroyCommandPool(command_pool_);
    if (allocator_ != nullptr)
        vmaDestroyAllocator(allocator_);
    allocator_ = nullptr;
    if (device_)
        device_.destroy();
    device_ = nullptr;
    if (instance_ && surface_)
        instance_.destroySurfaceKHR(surface_);
    surface_ = nullptr;
    if (instance_ && debug_messenger_) {
        const auto destroy_debug =
            reinterpret_cast<PFN_vkDestroyDebugUtilsMessengerEXT>(
                vkGetInstanceProcAddr(static_cast<VkInstance>(instance_),
                                      "vkDestroyDebugUtilsMessengerEXT"));
        if (destroy_debug != nullptr) {
            destroy_debug(
                static_cast<VkInstance>(instance_),
                static_cast<VkDebugUtilsMessengerEXT>(debug_messenger_),
                nullptr);
        }
    }
    debug_messenger_ = nullptr;
    if (instance_)
        instance_.destroy();
    instance_ = nullptr;
}

} // namespace voxel
