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

void count_allocation(std::size_t size) noexcept {
    allocation_count.fetch_add(1, std::memory_order_relaxed);
    allocation_bytes.fetch_add(size, std::memory_order_relaxed);
}

[[nodiscard]] void* allocate(std::size_t size) noexcept {
    count_allocation(size);
    return std::malloc(size == 0 ? 1 : size);
}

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

void release_aligned(void* pointer) noexcept {
#ifdef _WIN32
    _aligned_free(pointer);
#else
    std::free(pointer);
#endif
}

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

void* operator new(std::size_t size) {
    return voxel::checked(voxel::allocate(size));
}

void* operator new[](std::size_t size) {
    return voxel::checked(voxel::allocate(size));
}

void* operator new(std::size_t size, const std::nothrow_t&) noexcept {
    return voxel::allocate(size);
}

void* operator new[](std::size_t size, const std::nothrow_t&) noexcept {
    return voxel::allocate(size);
}

void* operator new(std::size_t size, std::align_val_t alignment) {
    return voxel::checked(voxel::allocate_aligned(size, alignment));
}

void* operator new[](std::size_t size, std::align_val_t alignment) {
    return voxel::checked(voxel::allocate_aligned(size, alignment));
}

void* operator new(std::size_t size, std::align_val_t alignment,
                   const std::nothrow_t&) noexcept {
    return voxel::allocate_aligned(size, alignment);
}

void* operator new[](std::size_t size, std::align_val_t alignment,
                     const std::nothrow_t&) noexcept {
    return voxel::allocate_aligned(size, alignment);
}

void operator delete(void* pointer) noexcept {
    std::free(pointer);
}

void operator delete[](void* pointer) noexcept {
    std::free(pointer);
}

void operator delete(void* pointer, const std::nothrow_t&) noexcept {
    std::free(pointer);
}

void operator delete[](void* pointer, const std::nothrow_t&) noexcept {
    std::free(pointer);
}

void operator delete(void* pointer, std::size_t) noexcept {
    std::free(pointer);
}

void operator delete[](void* pointer, std::size_t) noexcept {
    std::free(pointer);
}

void operator delete(void* pointer, std::align_val_t) noexcept {
    voxel::release_aligned(pointer);
}

void operator delete[](void* pointer, std::align_val_t) noexcept {
    voxel::release_aligned(pointer);
}

void operator delete(void* pointer, std::size_t, std::align_val_t) noexcept {
    voxel::release_aligned(pointer);
}

void operator delete[](void* pointer, std::size_t, std::align_val_t) noexcept {
    voxel::release_aligned(pointer);
}

void operator delete(void* pointer, std::align_val_t,
                     const std::nothrow_t&) noexcept {
    voxel::release_aligned(pointer);
}

void operator delete[](void* pointer, std::align_val_t,
                       const std::nothrow_t&) noexcept {
    voxel::release_aligned(pointer);
}

#endif
