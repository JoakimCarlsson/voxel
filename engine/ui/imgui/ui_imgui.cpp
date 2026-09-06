#include "ui/imgui/ui_imgui.hpp"

#include "core/frame_stats.hpp"
#include "core/profiling.hpp"

#ifdef VOXEL_IMGUI

#include <SDL3/SDL.h>
#include <algorithm>
#include <backends/imgui_impl_sdl3.h>
#include <backends/imgui_impl_vulkan.h>
#include <imgui.h>
#include <stdexcept>

namespace voxel {
namespace {

constexpr std::uint32_t descriptor_pool_size = 64;
constexpr float overlay_margin = 12.0F;
constexpr float overlay_alpha = 0.8F;
constexpr float plot_width = 300.0F;
constexpr float plot_height = 64.0F;
constexpr float plot_headroom = 1.25F;
constexpr float plot_floor_ms = 20.0F;
constexpr ImVec4 warning_color{1.0F, 0.72F, 0.25F, 1.0F};

constexpr bool sanitizers_enabled() {
#if defined(VOXEL_SANITIZERS)
    return true;
#else
    return false;
#endif
}

constexpr bool validation_enabled() {
#if defined(NDEBUG)
    return false;
#else
    return true;
#endif
}

const char* profiler_status() {
    if (!VOXEL_PROFILE_AVAILABLE) {
        return "compiled out (-DVOXEL_ENABLE_PROFILER=ON)";
    }
    return VOXEL_PROFILE_CONNECTED ? "connected" : "waiting for a client";
}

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

void UiImgui::toggle_stats() noexcept {
    stats_visible_ = !stats_visible_;
}

bool UiImgui::stats_visible() const noexcept {
    return stats_visible_;
}

void UiImgui::draw_stats(const FrameStats& stats) const {
    if (!stats_visible_) {
        return;
    }

    ImGui::SetNextWindowPos(ImVec2{overlay_margin, overlay_margin},
                            ImGuiCond_FirstUseEver);
    ImGui::SetNextWindowBgAlpha(overlay_alpha);
    const ImGuiWindowFlags flags = static_cast<ImGuiWindowFlags>(
        static_cast<unsigned int>(ImGuiWindowFlags_AlwaysAutoResize) |
        static_cast<unsigned int>(ImGuiWindowFlags_NoFocusOnAppearing) |
        static_cast<unsigned int>(ImGuiWindowFlags_NoNav));
    if (ImGui::Begin("Statistics", nullptr, flags)) {
        const FrameSample& sample = stats.latest();
        ImGui::Text("%.1f fps   %.2f ms",
                    static_cast<double>(stats.average_fps()),
                    static_cast<double>(sample.frame_ms));
        ImGui::Text("avg %.2f   min %.2f   max %.2f ms",
                    static_cast<double>(stats.average_frame_ms()),
                    static_cast<double>(stats.min_frame_ms()),
                    static_cast<double>(stats.max_frame_ms()));

        const float plot_max =
            std::max(plot_floor_ms, stats.max_frame_ms() * plot_headroom);
        ImGui::PlotLines("##frame_ms", stats.frame_ms_history().data(),
                         static_cast<int>(stats.history_size()),
                         static_cast<int>(stats.history_offset()), nullptr,
                         0.0F, plot_max, ImVec2{plot_width, plot_height});

        ImGui::SeparatorText("CPU frame");
        ImGui::Text("events       %.2f ms",
                    static_cast<double>(sample.events_ms));
        ImGui::Text("physics      %.2f ms",
                    static_cast<double>(sample.physics_ms));
        ImGui::Text("update       %.2f ms",
                    static_cast<double>(sample.update_ms));
        ImGui::Text("build        %.2f ms",
                    static_cast<double>(sample.build_ms));
        ImGui::Text("ui           %.2f ms", static_cast<double>(sample.ui_ms));
        ImGui::Text("record       %.2f ms",
                    static_cast<double>(sample.record_ms));
        ImGui::Text("submit       %.2f ms",
                    static_cast<double>(sample.submit_ms));
        ImGui::TextDisabled("present wait %.2f ms (idle)",
                            static_cast<double>(sample.wait_ms));

        const float busy_ms = sample.frame_ms - sample.wait_ms;
        ImGui::Text("busy         %.2f ms", static_cast<double>(busy_ms));

        ImGui::SeparatorText("Scene");
        const SceneCounts& counts = stats.scene_counts();
        ImGui::Text("resolution  %u x %u", counts.width, counts.height);
        ImGui::Text("grids       %zu", counts.grids);
        ImGui::Text("voxel cells %llu",
                    static_cast<unsigned long long>(counts.voxel_cells));
        ImGui::Text("lights      %zu", counts.lights);
        ImGui::Text("camera      %s", counts.has_camera ? "yes" : "none");
        ImGui::Text("frames      %llu",
                    static_cast<unsigned long long>(stats.frame_count()));

        ImGui::SeparatorText("Physics");
        ImGui::Text("steps       %u", counts.physics_steps);
        ImGui::Text("awake       %u", counts.awake_bodies);
        ImGui::Text("sleeping    %u", counts.sleeping_bodies);
        ImGui::Text("contacts    %u", counts.contacts);

        ImGui::SeparatorText("Build");
        ImGui::Text("config      %s", VOXEL_BUILD_TYPE_NAME);
        ImGui::Text("sanitizers  %s", sanitizers_enabled() ? "on" : "off");
        ImGui::Text("validation  %s", validation_enabled() ? "on" : "off");
        ImGui::Text("Tracy       %s", profiler_status());
        if (sanitizers_enabled() || validation_enabled()) {
            ImGui::TextColored(warning_color,
                               "not a performance build: use make profile");
        }

        ImGui::Separator();
        ImGui::TextUnformatted("F3 toggles this overlay");
    }
    ImGui::End();
}

} // namespace voxel

#else

namespace voxel {

UiImgui::UiImgui(SDL_Window*, const RendererVulkanInterop&) {}
UiImgui::~UiImgui() = default;
void UiImgui::process_event(const SDL_Event&) const noexcept {}
void UiImgui::begin_frame() const {}
void UiImgui::end_frame() const {}
void UiImgui::record(vk::CommandBuffer) const {}
void UiImgui::toggle_stats() noexcept {
    stats_visible_ = !stats_visible_;
}
bool UiImgui::stats_visible() const noexcept {
    return stats_visible_;
}
void UiImgui::draw_stats(const FrameStats&) const {}

} // namespace voxel

#endif
