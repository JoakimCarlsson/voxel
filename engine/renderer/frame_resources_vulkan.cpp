#include "renderer/frame_resources_vulkan.hpp"

#include "renderer/grid_table.hpp"

#include <algorithm>
#include <array>
#include <cstring>

namespace voxel {

namespace {

constexpr VkDeviceSize palette_entry_bytes = sizeof(std::array<float, 4>);
constexpr std::uint32_t minimum_voxel_words = 1;
constexpr std::uint32_t minimum_palette_entries = VoxelGrid::palette_size;

[[nodiscard]] bool same_lighting(const FrameUniforms& a,
                                 const FrameUniforms& b) noexcept {
    return a.ambient == b.ambient && a.sky_top == b.sky_top &&
           a.sky_energy == b.sky_energy && a.sky_horizon == b.sky_horizon &&
           a.exposure == b.exposure && a.sky_ground == b.sky_ground &&
           a.tonemapper == b.tonemapper && a.ao_distance == b.ao_distance &&
           a.ao_rays == b.ao_rays && a.background_mode == b.background_mode &&
           a.background_color == b.background_color &&
           a.ao_intensity == b.ao_intensity;
}

} // namespace

FrameResourcesVulkan::FrameResourcesVulkan(vk::Device device,
                                           VmaAllocator_T* allocator)
    : device_{device}, allocator_{allocator} {
    try {
        initialize();
    } catch (...) {
        cleanup();
        throw;
    }
}

FrameResourcesVulkan::~FrameResourcesVulkan() {
    cleanup();
}

void FrameResourcesVulkan::initialize() {
    const vk::ShaderStageFlags stages = vk::ShaderStageFlagBits::eVertex |
                                        vk::ShaderStageFlagBits::eFragment |
                                        vk::ShaderStageFlagBits::eCompute;
    const std::array bindings{
        vk::DescriptorSetLayoutBinding{0, vk::DescriptorType::eUniformBuffer, 1,
                                       stages},
        vk::DescriptorSetLayoutBinding{1, vk::DescriptorType::eStorageBuffer, 1,
                                       stages},
        vk::DescriptorSetLayoutBinding{2, vk::DescriptorType::eStorageBuffer, 1,
                                       stages},
        vk::DescriptorSetLayoutBinding{3, vk::DescriptorType::eStorageBuffer, 1,
                                       stages},
        vk::DescriptorSetLayoutBinding{4, vk::DescriptorType::eStorageBuffer, 1,
                                       stages},
    };
    layout_ = device_.createDescriptorSetLayout(
        vk::DescriptorSetLayoutCreateInfo{{}, bindings});

    const std::array pool_sizes{
        vk::DescriptorPoolSize{vk::DescriptorType::eUniformBuffer, 1},
        vk::DescriptorPoolSize{vk::DescriptorType::eStorageBuffer, 4},
    };
    pool_ = device_.createDescriptorPool(
        vk::DescriptorPoolCreateInfo{{}, 1, pool_sizes});
    set_ = device_
               .allocateDescriptorSets(
                   vk::DescriptorSetAllocateInfo{pool_, 1, &layout_})
               .front();

    frame_buffer_ = create_host_buffer(allocator_, sizeof(FrameUniforms),
                                       vk::BufferUsageFlagBits::eUniformBuffer);
    lights_buffer_ =
        create_host_buffer(allocator_, max_lights * sizeof(GpuLight),
                           vk::BufferUsageFlagBits::eStorageBuffer);
    table_buffer_ =
        create_host_buffer(allocator_, max_grids * sizeof(GridRecord),
                           vk::BufferUsageFlagBits::eStorageBuffer);
    ensure_capacity(minimum_voxel_words, minimum_palette_entries);
}

void FrameResourcesVulkan::ensure_capacity(std::uint32_t voxel_words,
                                           std::uint32_t palette_entries) {
    const VkDeviceSize voxel_bytes =
        VkDeviceSize{std::max(voxel_words, minimum_voxel_words)} * 4;
    const VkDeviceSize palette_bytes =
        VkDeviceSize{std::max(palette_entries, minimum_palette_entries)} *
        palette_entry_bytes;
    bool changed = false;
    if (voxels_buffer_.size < voxel_bytes) {
        destroy_host_buffer(allocator_, voxels_buffer_);
        voxels_buffer_ = create_host_buffer(
            allocator_, voxel_bytes, vk::BufferUsageFlagBits::eStorageBuffer);
        changed = true;
    }
    if (palettes_buffer_.size < palette_bytes) {
        destroy_host_buffer(allocator_, palettes_buffer_);
        palettes_buffer_ = create_host_buffer(
            allocator_, palette_bytes, vk::BufferUsageFlagBits::eStorageBuffer);
        changed = true;
    }
    if (changed) {
        write_descriptor_set();
    }
}

void FrameResourcesVulkan::write_descriptor_set() {
    const std::array infos{
        vk::DescriptorBufferInfo{vk::Buffer{frame_buffer_.buffer}, 0,
                                 VK_WHOLE_SIZE},
        vk::DescriptorBufferInfo{vk::Buffer{lights_buffer_.buffer}, 0,
                                 VK_WHOLE_SIZE},
        vk::DescriptorBufferInfo{vk::Buffer{table_buffer_.buffer}, 0,
                                 VK_WHOLE_SIZE},
        vk::DescriptorBufferInfo{vk::Buffer{voxels_buffer_.buffer}, 0,
                                 VK_WHOLE_SIZE},
        vk::DescriptorBufferInfo{vk::Buffer{palettes_buffer_.buffer}, 0,
                                 VK_WHOLE_SIZE},
    };
    std::array<vk::WriteDescriptorSet, 5> writes{};
    for (std::uint32_t binding = 0; binding < writes.size(); ++binding) {
        writes[binding] = vk::WriteDescriptorSet{
            set_,
            binding,
            0,
            1,
            binding == 0 ? vk::DescriptorType::eUniformBuffer
                         : vk::DescriptorType::eStorageBuffer,
            nullptr,
            &infos[binding]};
    }
    device_.updateDescriptorSets(writes, {});
}

void FrameResourcesVulkan::repack_grids(const RenderFrame& frame) {
    const GridTable table = build_grid_table(frame.grids);
    ensure_capacity(table.voxel_words, table.palette_entries);

    std::vector<std::uint8_t> packed(
        static_cast<std::size_t>(std::max(table.voxel_words, 1U)) * 4, 0);
    std::vector<std::array<float, 4>> palettes(
        std::max<std::size_t>(table.palette_entries, minimum_palette_entries),
        std::array<float, 4>{});
    for (std::size_t index = 0; index < frame.grids.size(); ++index) {
        const VoxelGrid& grid = *frame.grids[index].grid;
        const GridRecord& record = table.records[index];
        const std::span<const MaterialId> materials = grid.materials();
        std::memcpy(packed.data() +
                        static_cast<std::size_t>(record.voxel_word_offset) * 4,
                    materials.data(), materials.size());
        const std::span<const Material> palette = grid.palette();
        for (std::size_t entry = 0; entry < palette.size(); ++entry) {
            const Color color = palette[entry].color;
            palettes[record.palette_offset + entry] = {color.r, color.g,
                                                       color.b, 1.0F};
        }
    }
    write_host_buffer(allocator_, voxels_buffer_, packed.data(), packed.size());
    write_host_buffer(allocator_, palettes_buffer_, palettes.data(),
                      palettes.size() * palette_entry_bytes);
    write_host_buffer(allocator_, table_buffer_, table.records.data(),
                      table.records.size() * sizeof(GridRecord));
    record_signature(frame);
}

void FrameResourcesVulkan::update_grid_table(const RenderFrame& frame) {
    const GridTable table = build_grid_table(frame.grids);
    write_host_buffer(allocator_, table_buffer_, table.records.data(),
                      table.records.size() * sizeof(GridRecord));
    record_signature(frame);
}

void FrameResourcesVulkan::record_signature(const RenderFrame& frame) {
    signature_.clear();
    for (const RenderGrid& grid : frame.grids) {
        signature_.push_back(GridSignature{grid.handle, grid.grid->version(),
                                           grid.grid->transform_version()});
    }
}

FrameUploadResult FrameResourcesVulkan::upload(const RenderFrame& frame,
                                               const FrameHistory& history) {
    bool grids_changed = frame.grids.size() != signature_.size();
    bool transforms_changed = false;
    for (std::size_t index = 0; !grids_changed && index < frame.grids.size();
         ++index) {
        const GridSignature& known = signature_[index];
        const RenderGrid& grid = frame.grids[index];
        grids_changed = known.handle != grid.handle ||
                        known.version != grid.grid->version();
        transforms_changed =
            transforms_changed ||
            known.transform_version != grid.grid->transform_version();
    }
    if (grids_changed) {
        repack_grids(frame);
    } else if (transforms_changed) {
        update_grid_table(frame);
    }

    std::vector<GpuLight> lights;
    lights.reserve(frame.lights.size());
    for (const RenderLight& light : frame.lights) {
        lights.push_back(make_gpu_light(light));
    }
    write_host_buffer(allocator_, lights_buffer_, lights.data(),
                      lights.size() * sizeof(GpuLight));

    const auto grid_count = static_cast<std::uint32_t>(frame.grids.size());
    FrameUniforms uniforms = make_frame_uniforms(frame, history, grid_count);
    const bool lighting_changed =
        has_previous_ && (lights != previous_lights_ ||
                          !same_lighting(uniforms, previous_uniforms_));
    uniforms.history_limit =
        lighting_changed ? changed_history_limit : default_history_limit;
    write_host_buffer(allocator_, frame_buffer_, &uniforms, sizeof(uniforms));

    previous_lights_ = std::move(lights);
    previous_uniforms_ = uniforms;
    has_previous_ = true;
    return FrameUploadResult{grid_count, lighting_changed};
}

void FrameResourcesVulkan::cleanup() noexcept {
    destroy_host_buffer(allocator_, palettes_buffer_);
    destroy_host_buffer(allocator_, voxels_buffer_);
    destroy_host_buffer(allocator_, table_buffer_);
    destroy_host_buffer(allocator_, lights_buffer_);
    destroy_host_buffer(allocator_, frame_buffer_);
    if (device_ && pool_) {
        device_.destroyDescriptorPool(pool_);
    }
    pool_ = nullptr;
    set_ = nullptr;
    if (device_ && layout_) {
        device_.destroyDescriptorSetLayout(layout_);
    }
    layout_ = nullptr;
}

} // namespace voxel
