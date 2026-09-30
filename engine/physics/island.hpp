#pragma once

#include <cstdint>
#include <vector>

namespace voxel {

class IslandBuilder final {
  public:
    void reset(std::size_t body_count);
    void reset_missing(std::size_t body_count);
    void link(std::uint32_t a, std::uint32_t b) noexcept;
    [[nodiscard]] std::uint32_t root(std::uint32_t index) noexcept;
    [[nodiscard]] std::size_t size() const noexcept {
        return parent_.size();
    }

  private:
    std::vector<std::uint32_t> parent_;
    std::vector<std::uint32_t> rank_;
};

} // namespace voxel
