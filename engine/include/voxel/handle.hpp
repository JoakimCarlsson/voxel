#pragma once

#include <cstdint>

namespace voxel {

template <class Tag> struct Handle {
    std::uint32_t index{};
    std::uint32_t generation{};

    [[nodiscard]] constexpr bool valid() const noexcept {
        return generation != 0;
    }

    [[nodiscard]] constexpr bool
    operator==(const Handle&) const noexcept = default;
};

struct CameraTag;
struct VoxelGridTag;

using CameraHandle = Handle<CameraTag>;
using VoxelGridHandle = Handle<VoxelGridTag>;

} // namespace voxel
