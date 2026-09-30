#include "physics/island.hpp"

#include <numeric>
#include <utility>

namespace voxel {

void IslandBuilder::reset(std::size_t body_count) {
    parent_.resize(body_count);
    std::iota(parent_.begin(), parent_.end(), 0U);
    rank_.assign(body_count, 0U);
}

void IslandBuilder::reset_missing(std::size_t body_count) {
    const std::size_t known = parent_.size();
    if (known >= body_count) {
        return;
    }
    parent_.resize(body_count);
    std::iota(parent_.begin() + static_cast<std::ptrdiff_t>(known),
              parent_.end(), static_cast<std::uint32_t>(known));
    rank_.resize(body_count, 0U);
}

std::uint32_t IslandBuilder::root(std::uint32_t index) noexcept {
    while (parent_[index] != index) {
        parent_[index] = parent_[parent_[index]];
        index = parent_[index];
    }
    return index;
}

void IslandBuilder::link(std::uint32_t a, std::uint32_t b) noexcept {
    std::uint32_t ra = root(a);
    std::uint32_t rb = root(b);
    if (ra == rb) {
        return;
    }
    if (rank_[ra] < rank_[rb]) {
        std::swap(ra, rb);
    }
    parent_[rb] = ra;
    if (rank_[ra] == rank_[rb]) {
        ++rank_[ra];
    }
}

} // namespace voxel
