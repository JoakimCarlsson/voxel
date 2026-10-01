#pragma once

#include <vulkan/vulkan.hpp>

struct VmaAllocator_T;
struct VmaAllocation_T;

namespace voxel {

/** @brief Throws std::runtime_error carrying the message and VkResult unless
 * the result is VK_SUCCESS. */
void require_vk(VkResult result, const char* message);

/** A VMA-allocated buffer that the host can write sequentially, with its
 * allocation and byte size. */
struct HostBuffer {
    VkBuffer buffer{};
    VmaAllocation_T* allocation{};
    VkDeviceSize size{};
};

/** @brief Creates an exclusive-sharing buffer in host-writable memory; throws
 * on failure. */
[[nodiscard]] HostBuffer create_host_buffer(VmaAllocator_T* allocator,
                                            VkDeviceSize size,
                                            vk::BufferUsageFlagBits usage);
/** @brief Copies size bytes from data into the start of the buffer; does
 * nothing when size is zero. */
void write_host_buffer(VmaAllocator_T* allocator, const HostBuffer& buffer,
                       const void* data, VkDeviceSize size);
/** @brief Copies size bytes from the start of the buffer into data; does
 * nothing when size is zero. */
void read_host_buffer(VmaAllocator_T* allocator, const HostBuffer& buffer,
                      void* data, VkDeviceSize size);
/** @brief Destroys the buffer if it exists and resets it to an empty
 * HostBuffer; safe on a null allocator. */
void destroy_host_buffer(VmaAllocator_T* allocator,
                         HostBuffer& buffer) noexcept;

} // namespace voxel
