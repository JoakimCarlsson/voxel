#pragma once

#include <array>
#include <cstdint>
#include <functional>
#include <memory>
#include <vector>
#include <voxel/image.hpp>
#include <vulkan/vulkan.hpp>

struct SDL_Window;
struct VmaAllocator_T;
struct VmaAllocation_T;

namespace voxel {

class GpuProfilerVulkan;

struct RendererVulkanInterop {
    vk::Instance instance;
    vk::PhysicalDevice physical_device;
    vk::Device device;
    std::uint32_t queue_family;
    vk::Queue queue;
    vk::Format color_format;
    vk::Format depth_format;
    std::uint32_t min_image_count;
    std::uint32_t image_count;
    VmaAllocator_T* allocator;
};

struct RecordContext {
    vk::CommandBuffer command_buffer;
    vk::Extent2D extent;
    vk::Extent2D render_extent;
    vk::Rect2D present_rect;
    vk::Format color_format;
    vk::Format depth_format;
    GpuProfilerVulkan* gpu_profiler;
};

struct OffscreenContext {
    vk::CommandBuffer command_buffer;
    vk::Extent2D extent;
    vk::ImageView depth_view;
    vk::Format depth_format;
    GpuProfilerVulkan* gpu_profiler;
};

using OffscreenRecorder = std::function<void(const OffscreenContext&)>;
using SceneRecorder = std::function<void(const RecordContext&)>;
using OverlayRecorder = std::function<void(vk::CommandBuffer)>;

struct FramePasses {
    OffscreenRecorder record_offscreen;
    SceneRecorder record_scene;
    OverlayRecorder record_overlay;
};

class RendererVulkan final {
  public:
    static constexpr vk::Format depth_format = vk::Format::eD32Sfloat;

    explicit RendererVulkan(SDL_Window* window);
    RendererVulkan(std::uint32_t width, std::uint32_t height);
    ~RendererVulkan();

    RendererVulkan(const RendererVulkan&) = delete;
    RendererVulkan& operator=(const RendererVulkan&) = delete;

    void set_vsync(bool enabled) noexcept;
    void set_render_extent(vk::Extent2D extent) noexcept;
    void request_resize() noexcept;
    void request_capture() noexcept;
    [[nodiscard]] bool capture_pending() const noexcept;
    [[nodiscard]] bool take_capture(Image& out);
    [[nodiscard]] RendererVulkanInterop interop() const noexcept;
    void draw(int pixel_width, int pixel_height,
              std::array<float, 4> clear_color, const FramePasses& passes);
    void finish_profile();

  private:
    void initialize(SDL_Window* window);
    void cleanup() noexcept;
    void create_swapchain(int pixel_width, int pixel_height);
    void create_offscreen_target();
    void create_depth_attachment(vk::Extent2D extent);
    void create_scene_depth(vk::Extent2D extent);
    void destroy_scene_depth() noexcept;
    [[nodiscard]] vk::Extent2D effective_render_extent() const noexcept;
    [[nodiscard]] vk::Rect2D present_rect(vk::Extent2D render) const noexcept;
    void copy_for_capture(vk::Image image, vk::Extent2D extent);
    void read_capture(vk::Extent2D extent);
    void destroy_swapchain() noexcept;
    void recreate_swapchain(int pixel_width, int pixel_height);
    void record_memory_counters() const;

    SDL_Window* window_{};
    bool headless_{};
    VkImage color_image_{};
    VmaAllocation_T* color_allocation_{};
    vk::Instance instance_{};
    vk::DebugUtilsMessengerEXT debug_messenger_{};
    vk::SurfaceKHR surface_{};
    vk::PhysicalDevice physical_device_{};
    vk::Device device_{};
    vk::Queue graphics_queue_{};
    std::uint32_t graphics_queue_family_{};
    VmaAllocator_T* allocator_{};
    vk::SwapchainKHR swapchain_{};
    vk::Format swapchain_format_{};
    vk::Extent2D swapchain_extent_{};
    std::uint32_t min_image_count_{};
    std::uint32_t image_count_{};
    std::vector<vk::Image> swapchain_images_;
    std::vector<vk::ImageView> swapchain_views_;
    std::vector<bool> image_initialized_;
    VkImage depth_image_{};
    VmaAllocation_T* depth_allocation_{};
    vk::ImageView depth_view_{};
    VkImage scene_depth_image_{};
    VmaAllocation_T* scene_depth_allocation_{};
    vk::ImageView scene_depth_view_{};
    vk::Extent2D scene_depth_extent_{};
    vk::Extent2D requested_render_extent_{};
    vk::CommandPool command_pool_{};
    vk::CommandBuffer command_buffer_{};
    vk::Semaphore image_available_{};
    std::vector<vk::Semaphore> render_finished_;
    vk::Fence frame_fence_{};
    std::unique_ptr<GpuProfilerVulkan> gpu_profiler_;
    VkBuffer capture_buffer_{};
    VmaAllocation_T* capture_allocation_{};
    std::size_t capture_bytes_{};
    Image capture_;
    bool capture_requested_{false};
    bool capture_ready_{false};
    bool resize_requested_{true};
    bool vsync_{true};
    bool pipeline_statistics_{false};
};

} // namespace voxel
