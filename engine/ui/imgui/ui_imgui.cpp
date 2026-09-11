#include "ui/imgui/ui_imgui.hpp"

#include "core/frame_stats.hpp"
#include "core/profiling.hpp"

#include <voxel/app.hpp>
#include <voxel/scene_debug.hpp>

#ifdef VOXEL_IMGUI

#include <SDL3/SDL.h>
#include <algorithm>
#include <array>
#include <backends/imgui_impl_sdl3.h>
#include <backends/imgui_impl_vulkan.h>
#include <imgui.h>
#include <span>
#include <stdexcept>
#include <string>
#include <string_view>

#if defined(__clang__)
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wnullability-completeness"
#pragma clang diagnostic ignored "-Wnullability-extension"
#pragma clang diagnostic ignored "-Wmissing-field-initializers"
#pragma clang diagnostic ignored "-Wunused-parameter"
#endif
#include <vk_mem_alloc.h>
#if defined(__clang__)
#pragma clang diagnostic pop
#endif

#if defined(_WIN32)
#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>
#elif defined(__linux__)
#include <sys/sysinfo.h>
#endif

namespace voxel {
namespace {

constexpr std::uint32_t descriptor_pool_size = 64;
constexpr float overlay_margin = 12.0F;
constexpr float overlay_alpha = 0.8F;
constexpr float plot_width = 300.0F;
constexpr float plot_height = 64.0F;
constexpr float plot_headroom = 1.25F;
constexpr float plot_floor_ms = 20.0F;
constexpr float panel_width_em = 26.0F;
constexpr float hud_plot_width = 72.0F;
constexpr float hud_padding_x = 8.0F;
constexpr float hud_padding_y = 3.0F;
constexpr float hud_spacing = 8.0F;
constexpr double bytes_per_gib = 1024.0 * 1024.0 * 1024.0;
constexpr float body_table_height = 140.0F;
constexpr std::size_t max_body_rows = 256;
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

void entity_text(const Scene& scene, EntityHandle entity) {
    if (!scene.has_entity(entity)) {
        ImGui::TextUnformatted("none");
        return;
    }
    const std::string_view name = scene.entity(entity).name();
    ImGui::TextUnformatted(name.data(), name.data() + name.size());
}

void hud_separator() {
    ImGui::SameLine();
    ImGui::TextDisabled("|");
    ImGui::SameLine();
}

struct MemoryReading {
    double used_gib{};
    double total_gib{};
    bool valid{};
};

MemoryReading video_memory(VmaAllocator_T* allocator) {
    if (allocator == nullptr) {
        return {};
    }
    const VkPhysicalDeviceMemoryProperties* properties = nullptr;
    vmaGetMemoryProperties(allocator, &properties);
    std::array<VmaBudget, VK_MAX_MEMORY_HEAPS> budgets{};
    vmaGetHeapBudgets(allocator, budgets.data());

    VkDeviceSize used = 0;
    VkDeviceSize total = 0;
    for (std::uint32_t heap = 0; heap < properties->memoryHeapCount; ++heap) {
        const VkMemoryHeap& memory_heap = properties->memoryHeaps[heap];
        if ((memory_heap.flags & VK_MEMORY_HEAP_DEVICE_LOCAL_BIT) == 0) {
            continue;
        }
        used += budgets[heap].usage;
        total += budgets[heap].budget;
    }
    if (total == 0) {
        return {};
    }
    return {static_cast<double>(used) / bytes_per_gib,
            static_cast<double>(total) / bytes_per_gib, true};
}

MemoryReading system_memory() {
#if defined(_WIN32)
    MEMORYSTATUSEX status{};
    status.dwLength = sizeof(status);
    if (GlobalMemoryStatusEx(&status) == 0) {
        return {};
    }
    const auto total = static_cast<double>(status.ullTotalPhys);
    const auto available = static_cast<double>(status.ullAvailPhys);
    return {(total - available) / bytes_per_gib, total / bytes_per_gib, true};
#elif defined(__linux__)
    struct sysinfo info{};
    if (sysinfo(&info) != 0) {
        return {};
    }
    const auto unit = static_cast<double>(info.mem_unit);
    const double total = static_cast<double>(info.totalram) * unit;
    const double available =
        static_cast<double>(info.freeram + info.bufferram) * unit;
    return {(total - available) / bytes_per_gib, total / bytes_per_gib, true};
#else
    return {};
#endif
}

void check_vulkan_result(VkResult result) {
    if (result != VK_SUCCESS && result != VK_SUBOPTIMAL_KHR) {
        SDL_LogError(SDL_LOG_CATEGORY_GPU, "Dear ImGui reported VkResult %d",
                     static_cast<int>(result));
    }
}

} // namespace

UiImgui::UiImgui(SDL_Window* window, const RendererVulkanInterop& renderer)
    : device_{renderer.device}, allocator_{renderer.allocator} {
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

namespace {

void draw_stats_tab(const FrameStats& stats) {
    const FrameSample& sample = stats.latest();
    ImGui::Text("%.1f fps   %.2f ms", static_cast<double>(stats.average_fps()),
                static_cast<double>(sample.frame_ms));
    ImGui::Text("avg %.2f   min %.2f   max %.2f ms",
                static_cast<double>(stats.average_frame_ms()),
                static_cast<double>(stats.min_frame_ms()),
                static_cast<double>(stats.max_frame_ms()));

    const float plot_max =
        std::max(plot_floor_ms, stats.max_frame_ms() * plot_headroom);
    ImGui::PlotLines("##frame_ms", stats.frame_ms_history().data(),
                     static_cast<int>(stats.history_size()),
                     static_cast<int>(stats.history_offset()), nullptr, 0.0F,
                     plot_max, ImVec2{plot_width, plot_height});

    ImGui::SeparatorText("CPU frame");
    ImGui::Text("events       %.2f ms", static_cast<double>(sample.events_ms));
    ImGui::Text("physics      %.2f ms", static_cast<double>(sample.physics_ms));
    ImGui::Text("update       %.2f ms", static_cast<double>(sample.update_ms));
    ImGui::Text("build        %.2f ms", static_cast<double>(sample.build_ms));
    ImGui::Text("ui           %.2f ms", static_cast<double>(sample.ui_ms));
    ImGui::Text("record       %.2f ms", static_cast<double>(sample.record_ms));
    ImGui::Text("submit       %.2f ms", static_cast<double>(sample.submit_ms));
    ImGui::TextDisabled("present wait %.2f ms (idle)",
                        static_cast<double>(sample.wait_ms));

    const float busy_ms = sample.frame_ms - sample.wait_ms;
    ImGui::Text("busy         %.2f ms", static_cast<double>(busy_ms));

    ImGui::SeparatorText("Scene");
    const SceneCounts& counts = stats.scene_counts();
    ImGui::Text("resolution  %u x %u", counts.width, counts.height);
    ImGui::Text("entities    %zu", counts.entities);
    ImGui::Text("inactive    %zu", counts.inactive_entities);
    ImGui::Text("groups      %zu", counts.groups);
    ImGui::Text("queued      %zu", counts.queued_entities);
    ImGui::Text("changes     %zu", counts.recent_changes);
    ImGui::Text("dirty tf    %zu roots   %llu marked", counts.dirty_transforms,
                static_cast<unsigned long long>(counts.invalidated_transforms));
    ImGui::Text(
        "resolved tf %llu   %llu synced",
        static_cast<unsigned long long>(counts.resolved_transforms),
        static_cast<unsigned long long>(counts.synchronized_transforms));
    ImGui::Text("interp      %s   %zu bodies",
                counts.interpolation ? "on" : "off",
                counts.interpolated_bodies);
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
    ImGui::Text("inactive    %u", counts.inactive_bodies);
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
}

void draw_body_table(const Scene& scene) {
    const ImGuiTableFlags table_flags = static_cast<ImGuiTableFlags>(
        static_cast<unsigned int>(ImGuiTableFlags_RowBg) |
        static_cast<unsigned int>(ImGuiTableFlags_ScrollY) |
        static_cast<unsigned int>(ImGuiTableFlags_SizingFixedFit));
    if (!ImGui::BeginTable("bodies", 7, table_flags,
                           ImVec2{0.0F, body_table_height})) {
        return;
    }
    ImGui::TableSetupColumn("body");
    ImGui::TableSetupColumn("kind");
    ImGui::TableSetupColumn("entity");
    ImGui::TableSetupColumn("island");
    ImGui::TableSetupColumn("active");
    ImGui::TableSetupColumn("state");
    ImGui::TableSetupColumn("sleep v");
    ImGui::TableHeadersRow();
    std::size_t row = 0;
    for (const RigidBodyHandle handle : scene.rigid_bodies()) {
        if (row >= max_body_rows) {
            break;
        }
        ++row;
        const RigidBody& body = scene.rigid_body(handle);
        ImGui::TableNextRow();
        ImGui::TableNextColumn();
        ImGui::Text("%u", handle.index);
        ImGui::TableNextColumn();
        ImGui::TextUnformatted("rigid");
        ImGui::TableNextColumn();
        entity_text(scene, scene.rigid_body_entity(handle));
        ImGui::TableNextColumn();
        ImGui::Text("%u", body.island());
        ImGui::TableNextColumn();
        ImGui::TextUnformatted(body.simulated() ? "yes" : "no");
        ImGui::TableNextColumn();
        ImGui::TextUnformatted(body.sleeping() ? "asleep" : "awake");
        ImGui::TableNextColumn();
        ImGui::Text("%.4f", static_cast<double>(body.sleep_velocity()));
    }
    for (const StaticBodyHandle handle : scene.static_bodies()) {
        if (row >= max_body_rows) {
            break;
        }
        ++row;
        ImGui::TableNextRow();
        ImGui::TableNextColumn();
        ImGui::Text("%u", handle.index);
        ImGui::TableNextColumn();
        ImGui::TextUnformatted("static");
        ImGui::TableNextColumn();
        entity_text(scene, scene.static_body_entity(handle));
        ImGui::TableNextColumn();
        ImGui::TextUnformatted("-");
        ImGui::TableNextColumn();
        ImGui::TextUnformatted(scene.static_body(handle).simulated() ? "yes"
                                                                     : "no");
        ImGui::TableNextColumn();
        ImGui::TextUnformatted("static");
        ImGui::TableNextColumn();
        ImGui::TextUnformatted("-");
    }
    ImGui::EndTable();
}

void draw_physics_tab(Scene& scene) {
    PhysicsWorld& world = scene.physics();
    const PhysicsStats& stats = world.stats();
    ImGui::Text("bodies      %u awake   %u asleep   %u inactive",
                stats.awake_bodies, stats.sleeping_bodies,
                stats.inactive_bodies);
    ImGui::Text("static      %u", stats.static_bodies);
    ImGui::Text("pairs       %u", stats.broad_phase_pairs);
    ImGui::Text("contacts    %u   %u points", stats.touching_contacts,
                stats.contact_points);
    ImGui::Text("islands     %u", stats.islands);

    PhysicsDebug& debug = world.debug();
    ImGui::SeparatorText("Draw");
    ImGui::Checkbox("colliders", &debug.draw_colliders);
    ImGui::Checkbox("bounds", &debug.draw_bounds);
    ImGui::Checkbox("island bounds", &debug.draw_island_bounds);
    ImGui::Checkbox("contacts", &debug.draw_contacts);
    ImGui::Checkbox("contact normals", &debug.draw_contact_normals);
    ImGui::Checkbox("centres of mass", &debug.draw_centers_of_mass);
    ImGui::Checkbox("sleep heat", &debug.draw_sleep);
    int mode = static_cast<int>(debug.color_mode);
    ImGui::RadioButton("by state", &mode, 0);
    ImGui::SameLine();
    ImGui::RadioButton("by island", &mode, 1);
    debug.color_mode = static_cast<DebugColorMode>(mode);

    ImGui::SeparatorText("Simulation");
    ImGui::Checkbox("paused", &debug.paused);
    ImGui::SameLine();
    if (ImGui::Button("step")) {
        debug.single_steps += 1;
    }
    bool interpolation = scene.transform_interpolation();
    if (ImGui::Checkbox("interpolate render poses", &interpolation)) {
        scene.set_transform_interpolation(interpolation);
    }

    ImGui::SeparatorText("Solver");
    PhysicsSettings settings = world.settings();
    bool changed = false;
    int substeps = static_cast<int>(settings.substeps);
    changed = ImGui::SliderInt("substeps", &substeps, 1, 16) || changed;
    settings.substeps = static_cast<std::uint32_t>(substeps);
    changed = ImGui::SliderFloat("contact hz", &settings.contact_hertz, 5.0F,
                                 120.0F, "%.0f") ||
              changed;
    changed = ImGui::SliderFloat("damping", &settings.contact_damping_ratio,
                                 0.0F, 20.0F, "%.1f") ||
              changed;
    changed = ImGui::SliderFloat("push out", &settings.contact_push_out_speed,
                                 0.0F, 10.0F, "%.1f m/s") ||
              changed;
    changed =
        ImGui::SliderFloat("sleep speed", &settings.sleep_velocity_threshold,
                           0.0F, 1.0F, "%.3f m/s") ||
        changed;
    changed = ImGui::SliderFloat("time to sleep", &settings.time_to_sleep, 0.0F,
                                 5.0F, "%.2f s") ||
              changed;
    changed = ImGui::SliderFloat("gravity", &settings.gravity.y, -30.0F, 0.0F,
                                 "%.2f m/s2") ||
              changed;
    changed =
        ImGui::Checkbox("sleeping", &settings.sleeping_enabled) || changed;
    if (changed) {
        world.set_settings(settings);
    }

    ImGui::SeparatorText("Destruction");
    DestructionSettings& destruction = scene.destruction_settings();
    ImGui::Checkbox("enabled##destruction", &destruction.enabled);
    ImGui::SliderFloat("impact speed", &destruction.minimum_impact_speed, 0.0F,
                       20.0F, "%.1f m/s");
    ImGui::SliderFloat("damage radius", &destruction.maximum_damage_radius,
                       0.05F, 1.0F, "%.2f m");
    const DestructionStats& destruction_stats = scene.destruction_stats();
    ImGui::Text("impacts      %u", destruction_stats.impacts);
    ImGui::Text("failed voxels %u", destruction_stats.failed_voxels);
    ImGui::Text("bodies made  %u", destruction_stats.bodies_created);

    ImGui::SeparatorText("Groups");
    if (scene.group_names().empty()) {
        ImGui::TextDisabled("no groups");
    }
    for (const std::string& group : scene.group_names()) {
        const std::span<const EntityHandle> members =
            scene.group_entities(group);
        std::size_t active = 0;
        for (const EntityHandle member : members) {
            active += scene.is_entity_active_in_hierarchy(member) ? 1 : 0;
        }
        ImGui::Text("%-12s %zu members   %zu active", group.c_str(),
                    members.size(), active);
    }

    ImGui::SeparatorText("Bodies");
    ImGui::Text("rigid %zu   static %zu   grids %zu   entities %zu",
                scene.rigid_bodies().size(), scene.static_bodies().size(),
                scene.voxel_grids().size(), scene.entities().size());
    draw_body_table(scene);
}

} // namespace

void UiImgui::draw_hud(const FrameStats& stats) const {
    const ImGuiViewport& viewport = *ImGui::GetMainViewport();
    ImGui::SetNextWindowPos(ImVec2{viewport.WorkPos.x + overlay_margin,
                                   viewport.WorkPos.y + overlay_margin});
    ImGui::SetNextWindowBgAlpha(overlay_alpha);
    const ImGuiWindowFlags flags = static_cast<ImGuiWindowFlags>(
        static_cast<unsigned int>(ImGuiWindowFlags_NoDecoration) |
        static_cast<unsigned int>(ImGuiWindowFlags_AlwaysAutoResize) |
        static_cast<unsigned int>(ImGuiWindowFlags_NoSavedSettings) |
        static_cast<unsigned int>(ImGuiWindowFlags_NoFocusOnAppearing) |
        static_cast<unsigned int>(ImGuiWindowFlags_NoNav) |
        static_cast<unsigned int>(ImGuiWindowFlags_NoMove) |
        static_cast<unsigned int>(ImGuiWindowFlags_NoInputs));
    ImGui::PushStyleVar(ImGuiStyleVar_WindowPadding,
                        ImVec2{hud_padding_x, hud_padding_y});
    ImGui::PushStyleVar(ImGuiStyleVar_ItemSpacing, ImVec2{hud_spacing, 0.0F});
    ImGui::PushStyleVar(ImGuiStyleVar_FramePadding, ImVec2{0.0F, 0.0F});
    if (ImGui::Begin("##hud", nullptr, flags)) {
        const FrameSample& sample = stats.latest();
        const SceneCounts& counts = stats.scene_counts();

        ImGui::TextDisabled("FPS");
        ImGui::SameLine();
        ImGui::Text("%.0f", static_cast<double>(stats.average_fps()));
        ImGui::SameLine();
        ImGui::Text("%.2f ms", static_cast<double>(sample.frame_ms));
        ImGui::SameLine();

        const float plot_max =
            std::max(plot_floor_ms, stats.max_frame_ms() * plot_headroom);
        ImGui::PlotLines("##hud_frame_ms", stats.frame_ms_history().data(),
                         static_cast<int>(stats.history_size()),
                         static_cast<int>(stats.history_offset()), nullptr,
                         0.0F, plot_max,
                         ImVec2{hud_plot_width, ImGui::GetTextLineHeight()});
        ImGui::SameLine();
        ImGui::TextDisabled("%.2f / %.2f",
                            static_cast<double>(stats.min_frame_ms()),
                            static_cast<double>(stats.max_frame_ms()));

        hud_separator();
        ImGui::TextDisabled("RES");
        ImGui::SameLine();
        ImGui::Text("%u x %u", counts.width, counts.height);

        hud_separator();
        ImGui::Text("%zu", counts.entities);
        ImGui::SameLine();
        ImGui::TextDisabled("entities");
        ImGui::SameLine();
        ImGui::Text("%u/%u", counts.awake_bodies,
                    counts.awake_bodies + counts.sleeping_bodies);
        ImGui::SameLine();
        ImGui::TextDisabled("awake");
        ImGui::SameLine();
        ImGui::Text("%u", counts.contacts);
        ImGui::SameLine();
        ImGui::TextDisabled("contacts");

        const MemoryReading vram = video_memory(allocator_);
        if (vram.valid) {
            hud_separator();
            ImGui::TextDisabled("VRAM");
            ImGui::SameLine();
            ImGui::Text("%.1f / %.1f GB", vram.used_gib, vram.total_gib);
        }
        const MemoryReading ram = system_memory();
        if (ram.valid) {
            hud_separator();
            ImGui::TextDisabled("RAM");
            ImGui::SameLine();
            ImGui::Text("%.1f / %.1f GB", ram.used_gib, ram.total_gib);
        }
    }
    ImGui::End();
    ImGui::PopStyleVar(3);
}

void UiImgui::toggle_debug() noexcept {
    debug_visible_ = !debug_visible_;
}

bool UiImgui::debug_visible() const noexcept {
    return debug_visible_;
}

void UiImgui::draw_debug(const FrameStats& stats, Scene& scene,
                         App& app) const {
    if (!debug_visible_) {
        return;
    }

    const ImGuiViewport& viewport = *ImGui::GetMainViewport();
    const float width = std::min(panel_width_em * ImGui::GetFontSize(),
                                 viewport.WorkSize.x - 2.0F * overlay_margin);
    ImGui::SetNextWindowPos(ImVec2{viewport.WorkPos.x + viewport.WorkSize.x -
                                       width - overlay_margin,
                                   viewport.WorkPos.y + overlay_margin});
    ImGui::SetNextWindowSize(
        ImVec2{width, viewport.WorkSize.y - 2.0F * overlay_margin});
    ImGui::SetNextWindowBgAlpha(overlay_alpha);
    const ImGuiWindowFlags flags = static_cast<ImGuiWindowFlags>(
        static_cast<unsigned int>(ImGuiWindowFlags_NoMove) |
        static_cast<unsigned int>(ImGuiWindowFlags_NoResize) |
        static_cast<unsigned int>(ImGuiWindowFlags_NoCollapse) |
        static_cast<unsigned int>(ImGuiWindowFlags_NoTitleBar) |
        static_cast<unsigned int>(ImGuiWindowFlags_NoFocusOnAppearing) |
        static_cast<unsigned int>(ImGuiWindowFlags_NoNav));
    if (ImGui::Begin("##debug_panel", nullptr, flags)) {
        ImGui::TextDisabled("F3 hides this panel");
        if (ImGui::BeginTabBar("##debug_tabs")) {
            if (ImGui::BeginTabItem("Stats")) {
                draw_stats_tab(stats);
                ImGui::EndTabItem();
            }
            if (ImGui::BeginTabItem("Physics")) {
                draw_physics_tab(scene);
                ImGui::EndTabItem();
            }
            if (app.has_debug_ui() && ImGui::BeginTabItem("Game")) {
                app.debug_ui(scene);
                ImGui::EndTabItem();
            }
            ImGui::EndTabBar();
        }
    }
    ImGui::End();
}

} // namespace voxel

#else

namespace voxel {

UiImgui::UiImgui(SDL_Window*, const RendererVulkanInterop&) {}
UiImgui::~UiImgui() = default;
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
void UiImgui::draw_hud(const FrameStats&) const {}
void UiImgui::toggle_debug() noexcept {
    debug_visible_ = !debug_visible_;
}
bool UiImgui::debug_visible() const noexcept {
    return debug_visible_;
}
void UiImgui::draw_debug(const FrameStats&, Scene&, App&) const {}

} // namespace voxel

#endif
