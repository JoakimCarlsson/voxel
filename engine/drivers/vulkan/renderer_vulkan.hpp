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

/** Vulkan handles the renderer shares with the passes that record into its
 * frame. */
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

/** Per-frame context for scene recording into the presented target. */
struct RecordContext {
    vk::CommandBuffer command_buffer;
    vk::Extent2D extent;
    vk::Extent2D render_extent;
    vk::Rect2D present_rect;
    vk::Format color_format;
    vk::Format depth_format;
    GpuProfilerVulkan* gpu_profiler;
};

/** Per-frame context for passes that record before the scene target begins. */
struct OffscreenContext {
    vk::CommandBuffer command_buffer;
    vk::Extent2D extent;
    vk::ImageView depth_view;
    vk::Format depth_format;
    GpuProfilerVulkan* gpu_profiler;
};

/** Callback that records offscreen work. */
using OffscreenRecorder = std::function<void(const OffscreenContext&)>;
/** Callback that records the scene pass. */
using SceneRecorder = std::function<void(const RecordContext&)>;
/** Callback that records overlay drawing after the scene. */
using OverlayRecorder = std::function<void(vk::CommandBuffer)>;

/** The recorders that make up one frame. */
struct FramePasses {
    OffscreenRecorder record_offscreen;
    SceneRecorder record_scene;
    OverlayRecorder record_overlay;
};

/** Vulkan device, swapchain (or offscreen target), depth and frame
 * synchronisation, drawn one frame in flight. */
class RendererVulkan final {
  public:
    static constexpr vk::Format depth_format = vk::Format::eD32Sfloat;

    /**
     * @brief Creates the instance, device and swapchain for a window.
     * @throws std::runtime_error If initialisation fails; partial state is
     * cleaned up.
     */
    explicit RendererVulkan(SDL_Window* window);
    /**
     * @brief Creates a headless renderer drawing to an offscreen target.
     * @param width Target width in pixels.
     * @param height Target height in pixels.
     * @throws std::runtime_error If initialisation fails; partial state is
     * cleaned up.
     */
    RendererVulkan(std::uint32_t width, std::uint32_t height);
    /** @brief Waits for the device and releases every Vulkan resource. */
    ~RendererVulkan();

    RendererVulkan(const RendererVulkan&) = delete;
    RendererVulkan& operator=(const RendererVulkan&) = delete;

    /** @brief Selects vsync for the swapchain and schedules its recreation. */
    void set_vsync(bool enabled) noexcept;
    /** @brief Sets the internal render resolution; a zero extent follows the
     * swapchain. Ignored when headless. */
    void set_render_extent(vk::Extent2D extent) noexcept;
    /** @brief Schedules swapchain recreation on the next draw. */
    void request_resize() noexcept;
    /** @brief Asks for the next drawn frame to be read back. */
    void request_capture() noexcept;
    /** @brief Reports whether a capture was requested and not yet read back. */
    [[nodiscard]] bool capture_pending() const noexcept;
    /**
     * @brief Moves out the captured frame.
     * @param out Receives the image.
     * @return False if no capture is ready.
     */
    [[nodiscard]] bool take_capture(Image& out);
    /** @brief Returns the handles and formats the passes need. */
    [[nodiscard]] RendererVulkanInterop interop() const noexcept;
    /**
     * @brief Records, submits and presents one frame.
     * @param pixel_width Window width in pixels, used to recreate the
     * swapchain.
     * @param pixel_height Window height in pixels.
     * @param clear_color RGBA colour that clears the target.
     * @param passes Recorders for the offscreen, scene and overlay stages.
     */
    void draw(int pixel_width, int pixel_height,
              std::array<float, 4> clear_color, const FramePasses& passes);
    /** @brief Waits for the last frame and collects its GPU profile. */
    void finish_profile();

  private:
    /** @brief Creates instance, surface, device, allocator, swapchain and
     * per-frame objects. */
    void initialize(SDL_Window* window);
    /** @brief Destroys everything created so far; safe on partial
     * initialisation. */
    void cleanup() noexcept;
    /** @brief Creates the swapchain sized to the window, or the offscreen
     * target when headless, with its views and depth. */
    void create_swapchain(int pixel_width, int pixel_height);
    /** @brief Creates the colour image and view used instead of a swapchain
     * when headless. */
    void create_offscreen_target();
    /** @brief Creates the depth image and view for the given extent. */
    void create_depth_attachment(vk::Extent2D extent);
    /** @brief Creates the sampled scene depth image and view for the given
     * extent. */
    void create_scene_depth(vk::Extent2D extent);
    /** @brief Destroys the scene depth image and view. */
    void destroy_scene_depth() noexcept;
    /** @brief Returns the render resolution: the requested one, or the
     * swapchain extent when unset or headless. */
    [[nodiscard]] vk::Extent2D effective_render_extent() const noexcept;
    /** @brief Returns the largest centred rectangle of the render aspect that
     * fits the swapchain. */
    [[nodiscard]] vk::Rect2D present_rect(vk::Extent2D render) const noexcept;
    /** @brief Records a copy of an image into the capture buffer, growing the
     * buffer if needed. */
    void copy_for_capture(vk::Image image, vk::Extent2D extent);
    /** @brief Waits for the frame and reads the capture buffer into the capture
     * image. */
    void read_capture(vk::Extent2D extent);
    /** @brief Destroys the swapchain, its views and the depth targets. */
    void destroy_swapchain() noexcept;
    /** @brief Waits for the device and rebuilds the swapchain. */
    void recreate_swapchain(int pixel_width, int pixel_height);
    /** @brief Reports GPU memory usage, budget and allocation counters to the
     * profiler. */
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
