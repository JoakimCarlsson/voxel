#include "ui/imgui/ui_imgui.hpp"

#ifdef VOXEL_IMGUI

#include <SDL3/SDL.h>
#include <backends/imgui_impl_sdl3.h>
#include <backends/imgui_impl_vulkan.h>
#include <imgui.h>
#include <stdexcept>

namespace voxel {
namespace {

constexpr std::uint32_t descriptor_pool_size = 64;

/** @brief Logs an error for any Vulkan result Dear ImGui reports other than
 * success or suboptimal. */
void check_vulkan_result(VkResult result) {
    if (result != VK_SUCCESS && result != VK_SUBOPTIMAL_KHR) {
        SDL_LogError(SDL_LOG_CATEGORY_GPU, "Dear ImGui reported VkResult %d",
                     static_cast<int>(result));
    }
}

} // namespace

UiImgui::UiImgui(SDL_Window* window, const RendererVulkanInterop& renderer)
    : device_{renderer.device} {
    IMGUI_CHECKVERSION();
    if (ImGui::CreateContext() == nullptr) {
        throw std::runtime_error{"Could not create the Dear ImGui context"};
    }

    ImGuiIO& io = ImGui::GetIO();
    io.IniFilename = nullptr;
    io.ConfigFlags = static_cast<ImGuiConfigFlags>(
        static_cast<unsigned int>(io.ConfigFlags) |
        static_cast<unsigned int>(ImGuiConfigFlags_NavEnableKeyboard));
    ImGui::StyleColorsDark();

    if (!ImGui_ImplSDL3_InitForVulkan(window)) {
        ImGui::DestroyContext();
        throw std::runtime_error{"Could not initialize the Dear ImGui SDL3 "
                                 "backend"};
    }
    sdl_initialized_ = true;

    auto color_format = static_cast<VkFormat>(renderer.color_format);
    VkPipelineRenderingCreateInfo rendering_info{};
    rendering_info.sType = VK_STRUCTURE_TYPE_PIPELINE_RENDERING_CREATE_INFO;
    rendering_info.colorAttachmentCount = 1;
    rendering_info.pColorAttachmentFormats = &color_format;
    rendering_info.depthAttachmentFormat =
        static_cast<VkFormat>(renderer.depth_format);

    ImGui_ImplVulkan_InitInfo info{};
    info.ApiVersion = VK_API_VERSION_1_3;
    info.Instance = static_cast<VkInstance>(renderer.instance);
    info.PhysicalDevice =
        static_cast<VkPhysicalDevice>(renderer.physical_device);
    info.Device = static_cast<VkDevice>(renderer.device);
    info.QueueFamily = renderer.queue_family;
    info.Queue = static_cast<VkQueue>(renderer.queue);
    info.DescriptorPoolSize = descriptor_pool_size;
    info.MinImageCount = renderer.min_image_count;
    info.ImageCount = renderer.image_count;
    info.UseDynamicRendering = true;
    info.PipelineInfoMain.PipelineRenderingCreateInfo = rendering_info;
    info.CheckVkResultFn = check_vulkan_result;

    if (!ImGui_ImplVulkan_Init(&info)) {
        ImGui_ImplSDL3_Shutdown();
        ImGui::DestroyContext();
        throw std::runtime_error{"Could not initialize the Dear ImGui Vulkan "
                                 "backend"};
    }
    vulkan_initialized_ = true;
}

UiImgui::~UiImgui() {
    if (device_) {
        static_cast<void>(vkDeviceWaitIdle(static_cast<VkDevice>(device_)));
    }
    if (vulkan_initialized_) {
        ImGui_ImplVulkan_Shutdown();
    }
    if (sdl_initialized_) {
        ImGui_ImplSDL3_Shutdown();
    }
    ImGui::DestroyContext();
}

void UiImgui::process_event(const SDL_Event& event) const noexcept {
    static_cast<void>(ImGui_ImplSDL3_ProcessEvent(&event));
}

bool UiImgui::wants_mouse() const noexcept {
    return ImGui::GetIO().WantCaptureMouse;
}

bool UiImgui::wants_keyboard() const noexcept {
    return ImGui::GetIO().WantCaptureKeyboard;
}

void UiImgui::begin_frame() const {
    ImGui_ImplVulkan_NewFrame();
    ImGui_ImplSDL3_NewFrame();
    ImGui::NewFrame();
}

void UiImgui::end_frame() const {
    ImGui::Render();
}

void UiImgui::record(vk::CommandBuffer command_buffer) const {
    ImDrawData* draw_data = ImGui::GetDrawData();
    if (draw_data != nullptr) {
        ImGui_ImplVulkan_RenderDrawData(
            draw_data, static_cast<VkCommandBuffer>(command_buffer));
    }
}

} // namespace voxel

#else

namespace voxel {

UiImgui::UiImgui(SDL_Window*, const RendererVulkanInterop&) {}
void UiImgui::process_event(const SDL_Event&) const noexcept {}
bool UiImgui::wants_mouse() const noexcept {
    return false;
}
bool UiImgui::wants_keyboard() const noexcept {
    return false;
}
void UiImgui::begin_frame() const {}
void UiImgui::end_frame() const {}
void UiImgui::record(vk::CommandBuffer) const {}

} // namespace voxel

#endif
