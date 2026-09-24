#include "renderer/vulkan_buffers.hpp"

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

#include <stdexcept>
#include <string>

namespace voxel {

void require_vk(VkResult result, const char* message) {
    if (result != VK_SUCCESS) {
        throw std::runtime_error{std::string{message} + " (VkResult " +
                                 std::to_string(result) + ")"};
    }
}

HostBuffer create_host_buffer(VmaAllocator_T* allocator, VkDeviceSize size,
                              vk::BufferUsageFlagBits usage) {
    const VkBufferCreateInfo buffer_info =
        vk::BufferCreateInfo{{}, size, usage, vk::SharingMode::eExclusive};

    VmaAllocationCreateInfo allocation_info{};
    allocation_info.usage = VMA_MEMORY_USAGE_AUTO;
    allocation_info.flags =
        VMA_ALLOCATION_CREATE_HOST_ACCESS_SEQUENTIAL_WRITE_BIT;

    HostBuffer result{};
    result.size = size;
    require_vk(vmaCreateBuffer(allocator, &buffer_info, &allocation_info,
                               &result.buffer, &result.allocation, nullptr),
               "Could not create a renderer buffer");
    return result;
}

void write_host_buffer(VmaAllocator_T* allocator, const HostBuffer& buffer,
                       const void* data, VkDeviceSize size) {
    if (size == 0) {
        return;
    }
    require_vk(
        vmaCopyMemoryToAllocation(allocator, data, buffer.allocation, 0, size),
        "Could not upload to a renderer buffer");
}

void read_host_buffer(VmaAllocator_T* allocator, const HostBuffer& buffer,
                      void* data, VkDeviceSize size) {
    if (size == 0) {
        return;
    }
    require_vk(
        vmaCopyAllocationToMemory(allocator, buffer.allocation, 0, data, size),
        "Could not read back a renderer buffer");
}

void destroy_host_buffer(VmaAllocator_T* allocator,
                         HostBuffer& buffer) noexcept {
    if (allocator != nullptr && buffer.buffer != nullptr) {
        vmaDestroyBuffer(allocator, buffer.buffer, buffer.allocation);
    }
    buffer = HostBuffer{};
}

} // namespace voxel
