#include "core/allocation_counter.hpp"

#include <atomic>
#include <cstddef>
#include <cstdlib>
#include <new>

#if defined(__SANITIZE_ADDRESS__)
#define VOXEL_ADDRESS_SANITIZER 1
#elif defined(__has_feature)
#if __has_feature(address_sanitizer)
#define VOXEL_ADDRESS_SANITIZER 1
#endif
#endif

namespace voxel {
namespace {

std::atomic<std::uint64_t> allocation_count{0};
std::atomic<std::uint64_t> allocation_bytes{0};

} // namespace

bool counting_allocations() noexcept {
#if defined(VOXEL_ADDRESS_SANITIZER)
    return false;
#else
    return true;
#endif
}

AllocationTotals allocation_totals() noexcept {
    return AllocationTotals{allocation_count.load(std::memory_order_relaxed),
                            allocation_bytes.load(std::memory_order_relaxed)};
}

#if !defined(VOXEL_ADDRESS_SANITIZER)
namespace {

/**
 * @brief Adds one allocation of the given size to the totals.
 * @param size Bytes requested.
 */
void count_allocation(std::size_t size) noexcept {
    allocation_count.fetch_add(1, std::memory_order_relaxed);
    allocation_bytes.fetch_add(size, std::memory_order_relaxed);
}

/**
 * @brief Counts and allocates plain memory.
 * @param size Bytes requested; zero allocates one byte.
 * @return The block, or null on failure.
 */
[[nodiscard]] void* allocate(std::size_t size) noexcept {
    count_allocation(size);
    return std::malloc(size == 0 ? 1 : size);
}

/**
 * @brief Counts and allocates over-aligned memory.
 * @param size Bytes requested; zero allocates one byte.
 * @param alignment Required alignment.
 * @return The block, or null on failure.
 */
[[nodiscard]] void* allocate_aligned(std::size_t size,
                                     std::align_val_t alignment) noexcept {
    count_allocation(size);
    const auto align = static_cast<std::size_t>(alignment);
    const std::size_t rounded =
        ((size == 0 ? 1 : size) + align - 1) / align * align;
#ifdef _WIN32
    return _aligned_malloc(rounded, align);
#else
    return std::aligned_alloc(align, rounded);
#endif
}

/**
 * @brief Frees memory from allocate_aligned.
 * @param pointer Block to free.
 */
void release_aligned(void* pointer) noexcept {
#ifdef _WIN32
    _aligned_free(pointer);
#else
    std::free(pointer);
#endif
}

/**
 * @brief Turns a failed allocation into an exception.
 * @param pointer Allocation result.
 * @return The pointer when non-null.
 * @throws std::bad_alloc When the pointer is null.
 */
[[nodiscard]] void* checked(void* pointer) {
    if (pointer == nullptr) {
        throw std::bad_alloc{};
    }
    return pointer;
}

} // namespace
#endif

} // namespace voxel

#if !defined(VOXEL_ADDRESS_SANITIZER)

/**
 * @brief Allocates an object block, throwing std::bad_alloc on failure; counted
 * in the allocation totals.
 * @param size Bytes requested.
 * @return The block.
 */
void* operator new(std::size_t size) {
    return voxel::checked(voxel::allocate(size));
}

/**
 * @brief Allocates an array object block, throwing std::bad_alloc on failure;
 * counted in the allocation totals.
 * @param size Bytes requested.
 * @return The block.
 */
void* operator new[](std::size_t size) {
    return voxel::checked(voxel::allocate(size));
}

/**
 * @brief Allocates an object block, returning null on failure; counted in the
 * allocation totals.
 * @param size Bytes requested.
 * @return The block, or null on failure.
 */
void* operator new(std::size_t size, const std::nothrow_t&) noexcept {
    return voxel::allocate(size);
}

/**
 * @brief Allocates an array object block, returning null on failure; counted in
 * the allocation totals.
 * @param size Bytes requested.
 * @return The block, or null on failure.
 */
void* operator new[](std::size_t size, const std::nothrow_t&) noexcept {
    return voxel::allocate(size);
}

/**
 * @brief Allocates an object block with the requested alignment, throwing
 * std::bad_alloc on failure; counted in the allocation totals.
 * @param size Bytes requested.
 * @param alignment Required alignment.
 * @return The block.
 */
void* operator new(std::size_t size, std::align_val_t alignment) {
    return voxel::checked(voxel::allocate_aligned(size, alignment));
}

/**
 * @brief Allocates an array object block with the requested alignment, throwing
 * std::bad_alloc on failure; counted in the allocation totals.
 * @param size Bytes requested.
 * @param alignment Required alignment.
 * @return The block.
 */
void* operator new[](std::size_t size, std::align_val_t alignment) {
    return voxel::checked(voxel::allocate_aligned(size, alignment));
}

/**
 * @brief Allocates an object block with the requested alignment, returning null
 * on failure; counted in the allocation totals.
 * @param size Bytes requested.
 * @param alignment Required alignment.
 * @return The block, or null on failure.
 */
void* operator new(std::size_t size, std::align_val_t alignment,
                   const std::nothrow_t&) noexcept {
    return voxel::allocate_aligned(size, alignment);
}

/**
 * @brief Allocates an array object block with the requested alignment,
 * returning null on failure; counted in the allocation totals.
 * @param size Bytes requested.
 * @param alignment Required alignment.
 * @return The block, or null on failure.
 */
void* operator new[](std::size_t size, std::align_val_t alignment,
                     const std::nothrow_t&) noexcept {
    return voxel::allocate_aligned(size, alignment);
}

/**
 * @brief Frees an object block.
 * @param pointer Block to free.
 */
void operator delete(void* pointer) noexcept {
    std::free(pointer);
}

/**
 * @brief Frees an array object block.
 * @param pointer Block to free.
 */
void operator delete[](void* pointer) noexcept {
    std::free(pointer);
}

/**
 * @brief Frees an object block.
 * @param pointer Block to free.
 */
void operator delete(void* pointer, const std::nothrow_t&) noexcept {
    std::free(pointer);
}

/**
 * @brief Frees an array object block.
 * @param pointer Block to free.
 */
void operator delete[](void* pointer, const std::nothrow_t&) noexcept {
    std::free(pointer);
}

/**
 * @brief Frees an object block.
 * @param pointer Block to free.
 */
void operator delete(void* pointer, std::size_t) noexcept {
    std::free(pointer);
}

/**
 * @brief Frees an array object block.
 * @param pointer Block to free.
 */
void operator delete[](void* pointer, std::size_t) noexcept {
    std::free(pointer);
}

/**
 * @brief Frees an object block allocated with alignment.
 * @param pointer Block to free.
 */
void operator delete(void* pointer, std::align_val_t) noexcept {
    voxel::release_aligned(pointer);
}

/**
 * @brief Frees an array object block allocated with alignment.
 * @param pointer Block to free.
 */
void operator delete[](void* pointer, std::align_val_t) noexcept {
    voxel::release_aligned(pointer);
}

/**
 * @brief Frees an object block allocated with alignment.
 * @param pointer Block to free.
 */
void operator delete(void* pointer, std::size_t, std::align_val_t) noexcept {
    voxel::release_aligned(pointer);
}

/**
 * @brief Frees an array object block allocated with alignment.
 * @param pointer Block to free.
 */
void operator delete[](void* pointer, std::size_t, std::align_val_t) noexcept {
    voxel::release_aligned(pointer);
}

/**
 * @brief Frees an object block allocated with alignment.
 * @param pointer Block to free.
 */
void operator delete(void* pointer, std::align_val_t,
                     const std::nothrow_t&) noexcept {
    voxel::release_aligned(pointer);
}

/**
 * @brief Frees an array object block allocated with alignment.
 * @param pointer Block to free.
 */
void operator delete[](void* pointer, std::align_val_t,
                       const std::nothrow_t&) noexcept {
    voxel::release_aligned(pointer);
}

#endif
