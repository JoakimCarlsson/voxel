#include "renderer/renderer.hpp"

#include "core/profiler.hpp"
#include "core/profiling.hpp"
#include "platform/window/window.hpp"
#include "renderer/render_bridge.hpp"
#include "renderer/ui_bridge.hpp"

#include <algorithm>
#include <stdexcept>
#include <string>
#include <string_view>
#include <utility>
#include <vector>

namespace voxel {
namespace {

constexpr std::size_t message_capacity = 1024;
constexpr std::uint32_t zone_capacity = 128;
constexpr std::uint32_t counter_capacity = 32;
constexpr std::size_t names_capacity = 4096;

/**
 * @brief Throws the creation failure a renderer status reports.
 * @param status Status of the create call.
 * @param message The buffer the reason was written into.
 * @param text Storage of the buffer.
 * @throws std::runtime_error Unless the status is success.
 */
void require_created(std::int32_t status, const VoxelVoxBuffer& message,
                     const std::vector<std::uint8_t>& text) {
    if (status == render_status_ok) {
        return;
    }
    if (status == render_status_create_failed) {
        const std::size_t length = std::min(message.length, text.size());
        throw std::runtime_error{
            "Could not create the renderer: " +
            std::string{reinterpret_cast<const char*>(text.data()), length}};
    }
    throw std::runtime_error{"Could not create the renderer (status " +
                             std::to_string(status) + ")"};
}

/**
 * @brief Reads a name the profile buffer holds.
 * @param names The names buffer.
 * @param offset First byte of the name.
 * @param length Bytes of the name.
 * @return The interned name id.
 */
[[nodiscard]] std::uint32_t profile_name(const std::vector<char>& names,
                                         std::uint32_t offset,
                                         std::uint32_t length) {
    if (static_cast<std::size_t>(offset) + length > names.size()) {
        return intern_profile_name("gpu");
    }
    return intern_profile_name(std::string_view{names.data() + offset, length});
}

} // namespace

Renderer::Renderer(const Window& window) {
    WindowMetrics metrics;
    if (!window.metrics(metrics)) {
        throw std::runtime_error{"Could not read the window size"};
    }
    std::vector<std::uint8_t> text(message_capacity);
    VoxelVoxBuffer message{text.data(), text.size(), 0};
    const std::int32_t status = voxel_renderer_create_window(
        window.token(),
        static_cast<std::uint32_t>(std::max(metrics.pixel_width, 1)),
        static_cast<std::uint32_t>(std::max(metrics.pixel_height, 1)), &token_,
        &message);
    require_created(status, message, text);
}

Renderer::Renderer(std::uint32_t width, std::uint32_t height) {
    std::vector<std::uint8_t> text(message_capacity);
    VoxelVoxBuffer message{text.data(), text.size(), 0};
    const std::int32_t status =
        voxel_renderer_create_headless(width, height, &token_, &message);
    require_created(status, message, text);
}

Renderer::~Renderer() {
    if (token_ != 0) {
        voxel_renderer_destroy(token_);
    }
}

std::uint64_t Renderer::token() const noexcept {
    return token_;
}

void Renderer::set_vsync(bool enabled) const noexcept {
    static_cast<void>(voxel_renderer_set_vsync(token_, enabled ? 1U : 0U));
}

void Renderer::set_render_extent(Extent extent) const noexcept {
    static_cast<void>(
        voxel_renderer_set_render_extent(token_, extent.width, extent.height));
}

void Renderer::request_resize() const noexcept {
    static_cast<void>(voxel_renderer_request_resize(token_));
}

void Renderer::request_capture() const noexcept {
    static_cast<void>(voxel_renderer_request_capture(token_));
}

bool Renderer::capture_pending() const noexcept {
    return voxel_renderer_capture_pending(token_) != 0;
}

bool Renderer::take_capture(Image& out) const {
    std::uint32_t width = 0;
    std::uint32_t height = 0;
    VoxelVoxBuffer empty{nullptr, 0, 0};
    std::int32_t status =
        voxel_renderer_take_capture(token_, &width, &height, &empty);
    if (status == render_status_ok) {
        return false;
    }
    std::vector<std::uint8_t> pixels(empty.length);
    if (status == render_status_buffer_too_small) {
        VoxelVoxBuffer buffer{pixels.data(), pixels.size(), 0};
        status = voxel_renderer_take_capture(token_, &width, &height, &buffer);
    }
    if (status != render_status_ready) {
        return false;
    }
    out = Image{};
    if (pixels.size() == static_cast<std::size_t>(width) *
                             static_cast<std::size_t>(height) * 4U) {
        out.width = width;
        out.height = height;
        out.pixels = std::move(pixels);
    }
    return true;
}

void Renderer::submit_ui(const ui::DrawData& data, ui::FontAtlas& font,
                         std::uint32_t width, std::uint32_t height) const {
    VOXEL_PROFILE_FUNCTION;
    static_cast<void>(ui_sync_atlas(token_, font));
    static_cast<void>(ui_submit_draw_data(token_, data, width, height));
}

void Renderer::draw(int pixel_width, int pixel_height,
                    std::array<float, 4> clear_color,
                    const RenderFrame& frame) {
    VOXEL_PROFILE_FUNCTION;
    FrameProfiler* profiler = recording_profiler();
    RenderBridgeDraw request{};
    {
        VOXEL_PROFILE_ZONE("bridge frame");
        request.frame = &wire_.fill(frame);
    }
    std::ranges::copy(clear_color, std::begin(request.clear));
    request.pixel_width = static_cast<std::uint32_t>(std::max(pixel_width, 0));
    request.pixel_height =
        static_cast<std::uint32_t>(std::max(pixel_height, 0));
    if (profiler != nullptr) {
        record_memory_counters();
        request.profiled = 1;
        request.profile_frame = profiler->frame_index();
        profiler->expect_gpu();
    }
    const std::int32_t status = voxel_renderer_draw(token_, &request);
    collect_profiles();
    if (status != render_status_ok) {
        throw std::runtime_error{"The renderer could not draw the frame "
                                 "(status " +
                                 std::to_string(status) + ")"};
    }
}

void Renderer::finish_profile() {
    static_cast<void>(voxel_renderer_finish_profile(token_));
    collect_profiles();
}

void Renderer::record_memory_counters() const {
    std::uint64_t allocated = 0;
    std::uint64_t reserved = 0;
    if (voxel_renderer_memory(token_, &allocated, &reserved) !=
        render_status_ready) {
        return;
    }
    constexpr double bytes_per_megabyte = 1024.0 * 1024.0;
    static const ProfileName used_name{"gpu/device memory used MB"};
    static const ProfileName allocated_name{"gpu/allocated MB"};
    profile_counter(used_name,
                    static_cast<double>(reserved) / bytes_per_megabyte);
    profile_counter(allocated_name,
                    static_cast<double>(allocated) / bytes_per_megabyte);
}

void Renderer::collect_profiles() const {
    std::vector<RenderBridgeZone> zones(zone_capacity);
    std::vector<RenderBridgeCounter> counters(counter_capacity);
    std::vector<char> names(names_capacity);
    for (;;) {
        RenderBridgeProfile header{};
        VoxelVoxBuffer buffer{reinterpret_cast<std::uint8_t*>(names.data()),
                              names.size(), 0};
        const std::int32_t status = voxel_renderer_take_profile(
            token_, &header, zones.data(),
            static_cast<std::uint32_t>(zones.size()), counters.data(),
            static_cast<std::uint32_t>(counters.size()), &buffer);
        if (status == render_status_buffer_too_small) {
            zones.resize(
                std::max<std::size_t>(header.zone_count, zones.size()));
            counters.resize(
                std::max<std::size_t>(header.counter_count, counters.size()));
            names.resize(std::max(buffer.length, names.size()));
            continue;
        }
        if (status != render_status_ready) {
            return;
        }
        FrameProfiler* profiler = active_profiler();
        if (profiler == nullptr) {
            continue;
        }
        static const std::uint32_t frame_name = intern_profile_name("frame");
        std::vector<ProfileZone> gpu;
        gpu.reserve(static_cast<std::size_t>(header.zone_count) + 1);
        gpu.push_back(ProfileZone{frame_name, -1, 0.0, 0.0});
        double end_ms = 0.0;
        for (std::uint32_t index = 0; index < header.zone_count; ++index) {
            const RenderBridgeZone& zone = zones[index];
            gpu.push_back(ProfileZone{
                profile_name(names, zone.name_offset, zone.name_length),
                zone.parent < 0 ? 0 : zone.parent + 1, zone.begin_ms,
                zone.duration_ms});
            end_ms = std::max(end_ms, zone.begin_ms + zone.duration_ms);
        }
        gpu.front().duration_ms = end_ms;
        std::vector<ProfileCounter> values;
        values.reserve(header.counter_count);
        for (std::uint32_t index = 0; index < header.counter_count; ++index) {
            const RenderBridgeCounter& counter = counters[index];
            values.push_back(ProfileCounter{
                profile_name(names, counter.name_offset, counter.name_length),
                counter.value});
        }
        if (header.zone_count == 0) {
            gpu.clear();
        }
        profiler->submit_gpu(header.frame, std::move(gpu), values);
    }
}

UiCanvas::UiCanvas(ui::FontAtlas& font, Renderer& renderer)
    : ui::DrawCanvas{font}, renderer_{&renderer} {}

ui::TextureId UiCanvas::create_texture(const Image& image) {
    return ui_create_texture(renderer_->token(), image);
}

void UiCanvas::destroy_texture(ui::TextureId texture) {
    ui_destroy_texture(renderer_->token(), texture);
}

} // namespace voxel
