#pragma once

#include <vulkan/vulkan.hpp>

struct VmaAllocator_T;
struct VmaAllocation_T;

namespace voxel {

void require_vk(VkResult result, const char* message);

struct HostBuffer {
    VkBuffer buffer{};
    VmaAllocation_T* allocation{};
    VkDeviceSize size{};
};

[[nodiscard]] HostBuffer create_host_buffer(VmaAllocator_T* allocator,
                                            VkDeviceSize size,
                                            vk::BufferUsageFlagBits usage);
void write_host_buffer(VmaAllocator_T* allocator, const HostBuffer& buffer,
                       const void* data, VkDeviceSize size);
void read_host_buffer(VmaAllocator_T* allocator, const HostBuffer& buffer,
                      void* data, VkDeviceSize size);
void destroy_host_buffer(VmaAllocator_T* allocator,
                         HostBuffer& buffer) noexcept;

} // namespace voxel
