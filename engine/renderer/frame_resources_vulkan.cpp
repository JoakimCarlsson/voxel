#include "renderer/frame_resources_vulkan.hpp"

#include "renderer/grid_table.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstring>
#include <unordered_map>

namespace voxel {

namespace {

constexpr float near_plane_margin_scale = 2.0F;
constexpr float near_plane_margin_meters = 0.25F;

constexpr VkDeviceSize palette_entry_bytes = sizeof(GpuPaletteEntry);
constexpr std::uint32_t minimum_voxel_words = 1;
constexpr std::uint32_t minimum_palette_entries = VoxelGrid::palette_size;
constexpr std::uint32_t minimum_grids = 16;
constexpr std::uint32_t minimum_lights = 16;
constexpr std::uint32_t minimum_density_cells = 64;
constexpr std::array<std::uint32_t, 6> ray_stat_words{};
constexpr std::array<float, 2> empty_exposure_meter{};

/** @brief Returns false when all eight corners of the grid's box lie outside
 * one clip plane of the view projection. */
[[nodiscard]] bool grid_intersects_view(const GridRecord& grid,
                                        const Mat4& view_projection) noexcept {
    const auto& m = view_projection.m;
    const Vec3 size{
        static_cast<float>(grid.dims[0]) * VoxelGrid::voxel_size_meters,
        static_cast<float>(grid.dims[1]) * VoxelGrid::voxel_size_meters,
        static_cast<float>(grid.dims[2]) * VoxelGrid::voxel_size_meters};
    std::uint32_t outside_all_corners = 0x3fU;
    for (std::uint32_t corner = 0; corner < 8; ++corner) {
        const Vec3 local{(corner & 1U) != 0U ? size.x : 0.0F,
                         (corner & 2U) != 0U ? size.y : 0.0F,
                         (corner & 4U) != 0U ? size.z : 0.0F};
        const Vec3 world = grid.origin + grid.basis_x * local.x +
                           grid.basis_y * local.y + grid.basis_z * local.z;
        const float x =
            m[0] * world.x + m[4] * world.y + m[8] * world.z + m[12];
        const float y =
            m[1] * world.x + m[5] * world.y + m[9] * world.z + m[13];
        const float z =
            m[2] * world.x + m[6] * world.y + m[10] * world.z + m[14];
        const float w =
            m[3] * world.x + m[7] * world.y + m[11] * world.z + m[15];
        const float margin = 1e-4F * std::max(1.0F, std::abs(w));
        const std::uint32_t outside =
            (x < -w - margin ? 1U : 0U) | (x > w + margin ? 2U : 0U) |
            (y < -w - margin ? 4U : 0U) | (y > w + margin ? 8U : 0U) |
            (z < -margin ? 16U : 0U) | (z > w + margin ? 32U : 0U);
        outside_all_corners &= outside;
        if (outside_all_corners == 0U) {
            return true;
        }
    }
    return false;
}

/** @brief Combines two 32-bit words into one 64-bit value. */
[[nodiscard]] std::uint64_t wide(std::uint32_t low, std::uint32_t high) {
    constexpr unsigned word_bits = 32U;
    return (static_cast<std::uint64_t>(high) << word_bits) | low;
}

/**
 * @brief Recreates the buffer at least as large as required, growing
 * geometrically; contents are discarded.
 * @return True when the buffer was recreated.
 */
[[nodiscard]] bool grow_host_buffer(VmaAllocator_T* allocator,
                                    HostBuffer& buffer, VkDeviceSize required) {
    if (buffer.size >= required) {
        return false;
    }
    VkDeviceSize size = std::max(buffer.size, VkDeviceSize{1});
    while (size < required) {
        size += size / 2 + 1;
    }
    destroy_host_buffer(allocator, buffer);
    buffer = create_host_buffer(allocator, size,
                                vk::BufferUsageFlagBits::eStorageBuffer);
    return true;
}

} // namespace

FrameResourcesVulkan::FrameResourcesVulkan(vk::Device device,
                                           VmaAllocator_T* allocator)
    : device_{device}, allocator_{allocator}, world_volume_{device, allocator} {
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
        vk::DescriptorSetLayoutBinding{5, vk::DescriptorType::eStorageImage, 1,
                                       stages},
        vk::DescriptorSetLayoutBinding{6, vk::DescriptorType::eStorageImage,
                                       WorldVolumeVulkan::occupancy_levels,
                                       stages},
        vk::DescriptorSetLayoutBinding{7, vk::DescriptorType::eStorageBuffer, 1,
                                       stages},
        vk::DescriptorSetLayoutBinding{8, vk::DescriptorType::eStorageBuffer, 1,
                                       stages},
        vk::DescriptorSetLayoutBinding{9, vk::DescriptorType::eStorageBuffer, 1,
                                       stages},
        vk::DescriptorSetLayoutBinding{10, vk::DescriptorType::eStorageBuffer,
                                       1, stages},
        vk::DescriptorSetLayoutBinding{11, vk::DescriptorType::eStorageBuffer,
                                       1, stages},
        vk::DescriptorSetLayoutBinding{12, vk::DescriptorType::eStorageBuffer,
                                       1, stages},
        vk::DescriptorSetLayoutBinding{13, vk::DescriptorType::eStorageBuffer,
                                       1, stages},
        vk::DescriptorSetLayoutBinding{14, vk::DescriptorType::eStorageBuffer,
                                       1, stages},
        vk::DescriptorSetLayoutBinding{15, vk::DescriptorType::eStorageBuffer,
                                       1, stages},
        vk::DescriptorSetLayoutBinding{16, vk::DescriptorType::eStorageImage, 1,
                                       stages},
        vk::DescriptorSetLayoutBinding{17, vk::DescriptorType::eStorageImage, 1,
                                       stages},
    };
    layout_ = device_.createDescriptorSetLayout(
        vk::DescriptorSetLayoutCreateInfo{{}, bindings});

    const std::array pool_sizes{
        vk::DescriptorPoolSize{vk::DescriptorType::eUniformBuffer, 1},
        vk::DescriptorPoolSize{vk::DescriptorType::eStorageBuffer, 13},
        vk::DescriptorPoolSize{vk::DescriptorType::eStorageImage,
                               3 + WorldVolumeVulkan::occupancy_levels},
    };
    pool_ = device_.createDescriptorPool(
        vk::DescriptorPoolCreateInfo{{}, 1, pool_sizes});
    set_ = device_
               .allocateDescriptorSets(
                   vk::DescriptorSetAllocateInfo{pool_, 1, &layout_})
               .front();

    frame_buffer_ = create_host_buffer(allocator_, sizeof(FrameUniforms),
                                       vk::BufferUsageFlagBits::eUniformBuffer);
    ray_stats_buffer_ =
        create_host_buffer(allocator_, sizeof(ray_stat_words),
                           vk::BufferUsageFlagBits::eStorageBuffer);
    write_host_buffer(allocator_, ray_stats_buffer_, ray_stat_words.data(),
                      sizeof(ray_stat_words));
    exposure_meter_buffer_ =
        create_host_buffer(allocator_, sizeof(empty_exposure_meter),
                           vk::BufferUsageFlagBits::eStorageBuffer);
    write_host_buffer(allocator_, exposure_meter_buffer_,
                      empty_exposure_meter.data(),
                      sizeof(empty_exposure_meter));
    world_candidates_buffer_ =
        create_host_buffer(allocator_, sizeof(std::uint32_t) * minimum_grids,
                           vk::BufferUsageFlagBits::eStorageBuffer);
    density_buffer_ =
        create_host_buffer(allocator_, sizeof(float) * minimum_density_cells,
                           vk::BufferUsageFlagBits::eStorageBuffer);
    transmissive_grids_buffer_ =
        create_host_buffer(allocator_, sizeof(std::uint32_t) * minimum_grids,
                           vk::BufferUsageFlagBits::eStorageBuffer);
    fallback_grids_buffer_ =
        create_host_buffer(allocator_, sizeof(std::uint32_t) * minimum_grids,
                           vk::BufferUsageFlagBits::eStorageBuffer);
    visible_grids_buffer_ =
        create_host_buffer(allocator_, sizeof(std::uint32_t) * minimum_grids,
                           vk::BufferUsageFlagBits::eStorageBuffer);
    world_volume_.create_pipelines(layout_);
    ensure_capacity(minimum_voxel_words, minimum_palette_entries, minimum_grids,
                    minimum_lights);
    ensure_cluster_capacity(Extent{64, 64}, minimum_lights);
}

void FrameResourcesVulkan::ensure_capacity(std::uint32_t voxel_words,
                                           std::uint32_t palette_entries,
                                           std::uint32_t grid_count,
                                           std::uint32_t light_count) {
    const VkDeviceSize voxel_bytes =
        VkDeviceSize{std::max(voxel_words, minimum_voxel_words)} * 4;
    const VkDeviceSize palette_bytes =
        VkDeviceSize{std::max(palette_entries, minimum_palette_entries)} *
        palette_entry_bytes;
    const VkDeviceSize table_bytes =
        VkDeviceSize{std::max(grid_count, minimum_grids)} * sizeof(GridRecord);
    const VkDeviceSize light_bytes =
        VkDeviceSize{std::max(light_count, minimum_lights)} * sizeof(GpuLight);

    bool changed = grow_host_buffer(allocator_, voxels_buffer_, voxel_bytes);
    changed = grow_host_buffer(allocator_, palettes_buffer_, palette_bytes) ||
              changed;
    changed =
        grow_host_buffer(allocator_, table_buffer_, table_bytes) || changed;
    changed =
        grow_host_buffer(allocator_, previous_table_buffer_, table_bytes) ||
        changed;
    changed =
        grow_host_buffer(allocator_, lights_buffer_, light_bytes) || changed;
    changed =
        grow_host_buffer(allocator_, transmissive_grids_buffer_,
                         VkDeviceSize{std::max(grid_count, minimum_grids)} *
                             sizeof(std::uint32_t)) ||
        changed;
    changed =
        grow_host_buffer(allocator_, fallback_grids_buffer_,
                         VkDeviceSize{std::max(grid_count, minimum_grids)} *
                             sizeof(std::uint32_t)) ||
        changed;
    changed =
        grow_host_buffer(allocator_, visible_grids_buffer_,
                         VkDeviceSize{std::max(grid_count, minimum_grids)} *
                             sizeof(std::uint32_t)) ||
        changed;
    if (changed) {
        write_descriptor_set();
    }
}

void FrameResourcesVulkan::ensure_cluster_capacity(Extent extent,
                                                   std::uint32_t light_count) {
    const std::uint32_t tiles_x =
        (extent.width + light_tile_size - 1) / light_tile_size;
    const std::uint32_t tiles_y =
        (extent.height + light_tile_size - 1) / light_tile_size;
    const std::uint32_t words = std::max((light_count + 31) / 32, 1U);
    const VkDeviceSize required =
        VkDeviceSize{std::max(tiles_x * tiles_y * words, 1U)} * 4;
    if (grow_host_buffer(allocator_, clusters_buffer_, required)) {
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
    const vk::DescriptorBufferInfo cluster_info{
        vk::Buffer{clusters_buffer_.buffer}, 0, VK_WHOLE_SIZE};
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

    const vk::DescriptorBufferInfo previous_table_info{
        vk::Buffer{previous_table_buffer_.buffer}, 0, VK_WHOLE_SIZE};
    device_.updateDescriptorSets(
        vk::WriteDescriptorSet{set_, 7, 0, 1,
                               vk::DescriptorType::eStorageBuffer, nullptr,
                               &previous_table_info},
        {});

    const vk::DescriptorBufferInfo world_candidates_info{
        vk::Buffer{world_candidates_buffer_.buffer}, 0, VK_WHOLE_SIZE};
    device_.updateDescriptorSets(
        vk::WriteDescriptorSet{set_, 10, 0, 1,
                               vk::DescriptorType::eStorageBuffer, nullptr,
                               &world_candidates_info},
        {});

    const vk::DescriptorBufferInfo density_info{
        vk::Buffer{density_buffer_.buffer}, 0, VK_WHOLE_SIZE};
    device_.updateDescriptorSets(
        vk::WriteDescriptorSet{set_, 11, 0, 1,
                               vk::DescriptorType::eStorageBuffer, nullptr,
                               &density_info},
        {});

    const vk::DescriptorBufferInfo transmissive_grids_info{
        vk::Buffer{transmissive_grids_buffer_.buffer}, 0, VK_WHOLE_SIZE};
    device_.updateDescriptorSets(
        vk::WriteDescriptorSet{set_, 12, 0, 1,
                               vk::DescriptorType::eStorageBuffer, nullptr,
                               &transmissive_grids_info},
        {});

    const vk::DescriptorBufferInfo ray_stats_info{
        vk::Buffer{ray_stats_buffer_.buffer}, 0, VK_WHOLE_SIZE};
    device_.updateDescriptorSets(
        vk::WriteDescriptorSet{set_, 9, 0, 1,
                               vk::DescriptorType::eStorageBuffer, nullptr,
                               &ray_stats_info},
        {});

    const vk::DescriptorBufferInfo exposure_meter_info{
        vk::Buffer{exposure_meter_buffer_.buffer}, 0, VK_WHOLE_SIZE};
    device_.updateDescriptorSets(
        vk::WriteDescriptorSet{set_, 15, 0, 1,
                               vk::DescriptorType::eStorageBuffer, nullptr,
                               &exposure_meter_info},
        {});

    const vk::DescriptorBufferInfo fallback_grids_info{
        vk::Buffer{fallback_grids_buffer_.buffer}, 0, VK_WHOLE_SIZE};
    device_.updateDescriptorSets(
        vk::WriteDescriptorSet{set_, 13, 0, 1,
                               vk::DescriptorType::eStorageBuffer, nullptr,
                               &fallback_grids_info},
        {});

    const vk::DescriptorBufferInfo visible_grids_info{
        vk::Buffer{visible_grids_buffer_.buffer}, 0, VK_WHOLE_SIZE};
    device_.updateDescriptorSets(
        vk::WriteDescriptorSet{set_, 14, 0, 1,
                               vk::DescriptorType::eStorageBuffer, nullptr,
                               &visible_grids_info},
        {});

    if (clusters_buffer_.buffer != nullptr) {
        device_.updateDescriptorSets(
            vk::WriteDescriptorSet{set_, 8, 0, 1,
                                   vk::DescriptorType::eStorageBuffer, nullptr,
                                   &cluster_info},
            {});
    }

    if (!world_volume_.ready()) {
        return;
    }
    const vk::DescriptorImageInfo ids_info{nullptr, world_volume_.ids_view(),
                                           vk::ImageLayout::eGeneral};
    std::array<vk::DescriptorImageInfo, WorldVolumeVulkan::occupancy_levels>
        occupancy_infos{};
    for (std::uint32_t level = 0; level < WorldVolumeVulkan::occupancy_levels;
         ++level) {
        occupancy_infos[level] = vk::DescriptorImageInfo{
            nullptr, world_volume_.occupancy_view(level),
            vk::ImageLayout::eGeneral};
    }
    const std::array image_writes{
        vk::WriteDescriptorSet{set_, 5, 0, 1, vk::DescriptorType::eStorageImage,
                               &ids_info},
        vk::WriteDescriptorSet{set_, 6, 0, WorldVolumeVulkan::occupancy_levels,
                               vk::DescriptorType::eStorageImage,
                               occupancy_infos.data()},
    };
    device_.updateDescriptorSets(image_writes, {});
}

RayStats FrameResourcesVulkan::take_ray_stats() {
    std::array<std::uint32_t, 6> words{};
    read_host_buffer(allocator_, ray_stats_buffer_, words.data(),
                     sizeof(words));
    write_host_buffer(allocator_, ray_stats_buffer_, ray_stat_words.data(),
                      sizeof(ray_stat_words));
    return RayStats{words[0], wide(words[1], words[2]), words[3],
                    wide(words[4], words[5])};
}

void FrameResourcesVulkan::set_cloud_shadow(vk::ImageView view) {
    const vk::DescriptorImageInfo info{nullptr, view,
                                       vk::ImageLayout::eGeneral};
    device_.updateDescriptorSets(
        vk::WriteDescriptorSet{set_, 16, 0, 1,
                               vk::DescriptorType::eStorageImage, &info},
        {});
}

void FrameResourcesVulkan::set_cover_map(vk::ImageView view) {
    const vk::DescriptorImageInfo info{nullptr, view,
                                       vk::ImageLayout::eGeneral};
    device_.updateDescriptorSets(
        vk::WriteDescriptorSet{set_, 17, 0, 1,
                               vk::DescriptorType::eStorageImage, &info},
        {});
}

std::optional<float> FrameResourcesVulkan::take_exposure_meter() {
    std::array<float, 2> meter{};
    read_host_buffer(allocator_, exposure_meter_buffer_, meter.data(),
                     sizeof(meter));
    if (meter[1] <= 0.0F) {
        return std::nullopt;
    }
    write_host_buffer(allocator_, exposure_meter_buffer_,
                      empty_exposure_meter.data(),
                      sizeof(empty_exposure_meter));
    return meter[0];
}

void FrameResourcesVulkan::write_world_candidates(
    std::span<const std::uint32_t> candidates) {
    if (candidates.empty()) {
        return;
    }
    const VkDeviceSize bytes = candidates.size_bytes();
    if (grow_host_buffer(allocator_, world_candidates_buffer_, bytes)) {
        write_descriptor_set();
    }
    write_host_buffer(allocator_, world_candidates_buffer_, candidates.data(),
                      bytes);
}

void FrameResourcesVulkan::upload_world(vk::CommandBuffer command_buffer,
                                        const RenderFrame& frame) {
    if (!frame.world_volume.enabled) {
        world_tracker_ = WorldVolumeTracker{};
        return;
    }
    WorldVolumeUpdate update =
        world_tracker_.update(frame.world_volume, frame.grids, records_);
    if (world_volume_.ensure(frame.world_volume.dims)) {
        write_descriptor_set();
        update.rebuild = true;
    }
    write_world_candidates(update.candidates);
    world_volume_.record(command_buffer, set_,
                         static_cast<std::uint32_t>(frame.grids.size()),
                         update);
}

void FrameResourcesVulkan::repack_grids(const RenderFrame& frame) {
    const GridTable table = build_grid_table(frame.grids);
    ensure_capacity(table.voxel_words, table.palette_entries,
                    static_cast<std::uint32_t>(frame.grids.size()),
                    static_cast<std::uint32_t>(frame.lights.size()));

    std::vector<std::uint8_t> packed(
        static_cast<std::size_t>(std::max(table.voxel_words, 1U)) * 4, 0);
    std::vector<GpuPaletteEntry> palettes(
        std::max<std::size_t>(table.palette_entries, minimum_palette_entries),
        GpuPaletteEntry{});
    transmissive_grids_.clear();
    for (std::size_t index = 0; index < frame.grids.size(); ++index) {
        const VoxelGrid& grid = *frame.grids[index].grid;
        const GridRecord& record = table.records[index];
        const std::span<const MaterialId> materials = grid.materials();
        std::memcpy(packed.data() +
                        static_cast<std::size_t>(record.voxel_word_offset) * 4,
                    materials.data(), materials.size());
        const std::span<const std::uint32_t> occupancy =
            grid_occupancy(frame.grids[index].handle, grid);
        std::memcpy(packed.data() +
                        static_cast<std::size_t>(record.voxel_word_offset +
                                                 voxel_word_count(grid)) *
                            4,
                    occupancy.data(), occupancy.size() * 4);
        const std::span<const Material> palette = grid.palette();
        if (std::any_of(materials.begin(), materials.end(),
                        [&palette](MaterialId material) {
                            return material != 0 &&
                                   palette[material].transmission > 0.0F;
                        })) {
            transmissive_grids_.push_back(static_cast<std::uint32_t>(index));
        }
        for (std::size_t entry = 0; entry < palette.size(); ++entry) {
            palettes[record.palette_offset + entry] =
                make_gpu_palette_entry(palette[entry]);
        }
    }
    prune_occupancy_cache(frame);
    write_host_buffer(allocator_, voxels_buffer_, packed.data(), packed.size());
    write_host_buffer(allocator_, palettes_buffer_, palettes.data(),
                      palettes.size() * palette_entry_bytes);
    write_host_buffer(allocator_, table_buffer_, table.records.data(),
                      table.records.size() * sizeof(GridRecord));
    records_ = table.records;
    ++grid_generation_;
    record_signature(frame);
}

std::span<const std::uint32_t>
FrameResourcesVulkan::grid_occupancy(VoxelGridHandle handle,
                                     const VoxelGrid& grid) {
    const std::uint64_t key =
        (static_cast<std::uint64_t>(handle.index) << 32) | handle.generation;
    OccupancyEntry& entry = occupancy_cache_[key];
    const std::uint32_t words = grid_occupancy_words(grid.dims());
    if (entry.words.size() != words || entry.version != grid.version()) {
        entry.words.assign(words, 0U);
        build_grid_occupancy(grid.materials(), grid.dims(), entry.words);
        entry.version = grid.version();
    }
    return entry.words;
}

void FrameResourcesVulkan::prune_occupancy_cache(const RenderFrame& frame) {
    if (occupancy_cache_.size() <= frame.grids.size() * 2 + 16) {
        return;
    }
    std::unordered_map<std::uint64_t, OccupancyEntry> kept;
    for (const RenderGrid& grid : frame.grids) {
        const std::uint64_t key =
            (static_cast<std::uint64_t>(grid.handle.index) << 32) |
            grid.handle.generation;
        if (const auto found = occupancy_cache_.find(key);
            found != occupancy_cache_.end()) {
            kept.emplace(key, std::move(found->second));
        }
    }
    occupancy_cache_ = std::move(kept);
}

bool FrameResourcesVulkan::grid_index_stale(
    const RenderWorldVolume& volume) const noexcept {
    return indexed_generation_ != grid_generation_ ||
           indexed_volume_.enabled != volume.enabled ||
           indexed_volume_.origin.x != volume.origin.x ||
           indexed_volume_.origin.y != volume.origin.y ||
           indexed_volume_.origin.z != volume.origin.z ||
           indexed_volume_.dims.x != volume.dims.x ||
           indexed_volume_.dims.y != volume.dims.y ||
           indexed_volume_.dims.z != volume.dims.z;
}

void FrameResourcesVulkan::rebuild_grid_indexes(
    const RenderWorldVolume& volume) {
    std::vector<std::uint32_t> fallback_grids;
    if (volume.enabled) {
        for (std::uint32_t index = 0; index < records_.size(); ++index) {
            if (!grid_fits_world_volume(records_[index], volume)) {
                fallback_grids.push_back(index);
            }
        }
    }
    const auto upload_index = [this](HostBuffer& buffer,
                                     std::span<const std::uint32_t> grids) {
        if (grids.empty()) {
            return;
        }
        const std::vector<std::uint32_t> index =
            build_fallback_index(records_, grids);
        if (grow_host_buffer(allocator_, buffer,
                             index.size() * sizeof(std::uint32_t))) {
            write_descriptor_set();
        }
        write_host_buffer(allocator_, buffer, index.data(),
                          index.size() * sizeof(std::uint32_t));
    };
    upload_index(fallback_grids_buffer_, fallback_grids);
    upload_index(transmissive_grids_buffer_, transmissive_grids_);
    fallback_count_ = static_cast<std::uint32_t>(fallback_grids.size());
    indexed_generation_ = grid_generation_;
    indexed_volume_ = volume;
}

void FrameResourcesVulkan::update_grid_table(const RenderFrame& frame) {
    const GridTable table = build_grid_table(frame.grids);
    write_host_buffer(allocator_, table_buffer_, table.records.data(),
                      table.records.size() * sizeof(GridRecord));
    records_ = table.records;
    ++grid_generation_;
    record_signature(frame);
}

void FrameResourcesVulkan::write_previous_grid_table(
    std::span<const GridSignature> previous_signature,
    std::span<const GridRecord> previous_records) {
    std::vector<GridRecord> records = records_;
    for (std::size_t index = 0; index < records.size(); ++index) {
        const VoxelGridHandle handle = signature_[index].handle;
        const bool same_slot = index < previous_signature.size() &&
                               previous_signature[index].handle == handle;
        const auto found = same_slot
                               ? previous_signature.begin() +
                                     static_cast<std::ptrdiff_t>(index)
                               : std::ranges::find(previous_signature, handle,
                                                   &GridSignature::handle);
        if (found != previous_signature.end()) {
            records[index] = previous_records[static_cast<std::size_t>(
                found - previous_signature.begin())];
        }
    }
    if (!records.empty()) {
        write_host_buffer(allocator_, previous_table_buffer_, records.data(),
                          records.size() * sizeof(GridRecord));
    }
}

void FrameResourcesVulkan::record_signature(const RenderFrame& frame) {
    signature_.clear();
    for (const RenderGrid& grid : frame.grids) {
        signature_.push_back(GridSignature{grid.handle, grid.grid->version(),
                                           grid.grid->transform_version()});
    }
}

VisibleGrids FrameResourcesVulkan::upload(const RenderFrame& frame,
                                          const FrameHistory& history,
                                          const ParticleVolume& volume) {
    if (!volume.empty()) {
        const VkDeviceSize bytes = sizeof(float) * volume.density.size();
        if (grow_host_buffer(allocator_, density_buffer_, bytes)) {
            write_descriptor_set();
        }
        write_host_buffer(allocator_, density_buffer_, volume.density.data(),
                          bytes);
    }
    ensure_capacity(0, 0, static_cast<std::uint32_t>(frame.grids.size()),
                    static_cast<std::uint32_t>(frame.lights.size()));
    ensure_cluster_capacity(frame.extent,
                            static_cast<std::uint32_t>(frame.lights.size()));

    const std::vector<GridSignature> previous_signature = signature_;
    const std::vector<GridRecord> previous_records = records_;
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
    write_previous_grid_table(previous_signature, previous_records);

    std::vector<GpuLight> lights;
    lights.reserve(frame.lights.size());
    for (const RenderLight& light : frame.lights) {
        lights.push_back(make_gpu_light(light));
    }
    write_host_buffer(allocator_, lights_buffer_, lights.data(),
                      lights.size() * sizeof(GpuLight));

    const auto grid_count = static_cast<std::uint32_t>(frame.grids.size());
    FrameUniforms uniforms = make_frame_uniforms(frame, history, grid_count);
    if (grid_index_stale(frame.world_volume)) {
        rebuild_grid_indexes(frame.world_volume);
    }
    uniforms.fallback_grid_count = fallback_count_;
    uniforms.transmissive_grid_count =
        static_cast<std::uint32_t>(transmissive_grids_.size());
    uniforms.profile_rays = profile_rays_ ? 1U : 0U;
    uniforms.volume_origin = volume.origin;
    uniforms.volume_cell = volume.cell_size;
    uniforms.volume_dims =
        volume.empty() ? std::array<std::uint32_t, 3>{} : volume.dims;
    uniforms.volume_shadows = volume.casts_shadows ? 1U : 0U;
    write_host_buffer(allocator_, frame_buffer_, &uniforms, sizeof(uniforms));
    return write_visible_grids(frame);
}

VisibleGrids
FrameResourcesVulkan::write_visible_grids(const RenderFrame& frame) {
    struct Candidate {
        std::uint32_t index{};
        float distance{};
    };
    std::vector<Candidate> front_faced;
    std::vector<std::uint32_t> back_faced;
    const auto grid_count = static_cast<std::uint32_t>(frame.grids.size());
    for (std::uint32_t index = 0; index < grid_count; ++index) {
        if (!frame.camera) {
            back_faced.push_back(index);
            continue;
        }
        const RenderCamera& camera = *frame.camera;
        if (!grid_intersects_view(records_[index], camera.view_projection)) {
            continue;
        }
        const WorldBounds bounds = grid_world_bounds(records_[index]);
        const float margin =
            camera.z_near * near_plane_margin_scale + near_plane_margin_meters;
        const bool near_camera = camera.position.x >= bounds.low.x - margin &&
                                 camera.position.x <= bounds.high.x + margin &&
                                 camera.position.y >= bounds.low.y - margin &&
                                 camera.position.y <= bounds.high.y + margin &&
                                 camera.position.z >= bounds.low.z - margin &&
                                 camera.position.z <= bounds.high.z + margin;
        if (near_camera || camera.orthographic) {
            back_faced.push_back(index);
            continue;
        }
        const Vec3 centre = (bounds.low + bounds.high) * 0.5F;
        const Vec3 offset = centre - camera.position;
        front_faced.push_back(Candidate{index, dot(offset, offset)});
    }
    std::ranges::sort(front_faced, {}, &Candidate::distance);
    std::vector<std::uint32_t> ordered;
    ordered.reserve(front_faced.size() + back_faced.size());
    for (const Candidate& candidate : front_faced) {
        ordered.push_back(candidate.index);
    }
    ordered.insert(ordered.end(), back_faced.begin(), back_faced.end());
    if (!ordered.empty()) {
        write_host_buffer(allocator_, visible_grids_buffer_, ordered.data(),
                          ordered.size() * sizeof(std::uint32_t));
    }
    return VisibleGrids{static_cast<std::uint32_t>(front_faced.size()),
                        static_cast<std::uint32_t>(back_faced.size())};
}

void FrameResourcesVulkan::cleanup() noexcept {
    destroy_host_buffer(allocator_, visible_grids_buffer_);
    destroy_host_buffer(allocator_, fallback_grids_buffer_);
    destroy_host_buffer(allocator_, transmissive_grids_buffer_);
    destroy_host_buffer(allocator_, density_buffer_);
    destroy_host_buffer(allocator_, world_candidates_buffer_);
    destroy_host_buffer(allocator_, exposure_meter_buffer_);
    destroy_host_buffer(allocator_, ray_stats_buffer_);
    destroy_host_buffer(allocator_, clusters_buffer_);
    destroy_host_buffer(allocator_, palettes_buffer_);
    destroy_host_buffer(allocator_, voxels_buffer_);
    destroy_host_buffer(allocator_, previous_table_buffer_);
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
