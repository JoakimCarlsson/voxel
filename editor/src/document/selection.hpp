#pragma once

#include <cstdint>
#include <span>
#include <vector>

namespace voxel::editor {

class Selection final {
  public:
    void clear() noexcept;
    void set(std::int32_t node);
    void add(std::int32_t node);
    void remove(std::int32_t node);
    void toggle(std::int32_t node);

    [[nodiscard]] bool contains(std::int32_t node) const noexcept;
    [[nodiscard]] bool empty() const noexcept;
    [[nodiscard]] std::int32_t primary() const noexcept;
    [[nodiscard]] std::span<const std::int32_t> nodes() const noexcept;

    void retain_valid(std::size_t node_count);

  private:
    std::vector<std::int32_t> nodes_;
    std::int32_t primary_{-1};
};

} // namespace voxel::editor
