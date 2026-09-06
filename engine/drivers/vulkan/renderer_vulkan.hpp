#pragma once

#include <cstdint>
#include <vector>
#include <vulkan/vulkan.hpp>

struct SDL_Window;
struct VmaAllocator_T;

namespace voxel {

class RendererVulkan final {
  public:
    explicit RendererVulkan(SDL_Window* window);
    ~RendererVulkan();

    RendererVulkan(const RendererVulkan&) = delete;
    RendererVulkan& operator=(const RendererVulkan&) = delete;

    void request_resize() noexcept;
    void draw(int pixel_width, int pixel_height);

  private:
    void initialize(SDL_Window* window);
    void cleanup() noexcept;
    void create_swapchain(int pixel_width, int pixel_height);
    void destroy_swapchain() noexcept;
    void recreate_swapchain(int pixel_width, int pixel_height);

    SDL_Window* window_{};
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
    std::vector<vk::Image> swapchain_images_;
    std::vector<bool> image_initialized_;
    vk::CommandPool command_pool_{};
    vk::CommandBuffer command_buffer_{};
    vk::Semaphore image_available_{};
    std::vector<vk::Semaphore> render_finished_;
    vk::Fence frame_fence_{};
    bool resize_requested_{true};
};

} // namespace voxel
