#pragma once

#include <cstddef>
#include <span>
#include <vector>
#include <voxel/entity_document.hpp>

namespace voxel::authoring {

class Selection final {
  public:
    void clear() noexcept;
    void set(Guid node);
    void add(Guid node);
    void remove(Guid node);
    void toggle(Guid node);

    [[nodiscard]] bool contains(Guid node) const noexcept;
    [[nodiscard]] bool empty() const noexcept;
    [[nodiscard]] Guid primary() const noexcept;
    [[nodiscard]] std::span<const Guid> nodes() const noexcept;

    void retain_valid(const EntityDocument& document);

  private:
    std::vector<Guid> nodes_;
    Guid primary_{};
};

} // namespace voxel::authoring
