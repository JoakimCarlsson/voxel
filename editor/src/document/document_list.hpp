#pragma once

#include "document/document.hpp"

#include <cstddef>
#include <filesystem>
#include <memory>
#include <vector>

namespace voxel::editor {

class DocumentList final {
  public:
    std::size_t open(std::filesystem::path path, Prefab prefab);
    std::size_t create();
    void close(std::size_t index);
    void set_current(std::size_t index) noexcept;

    [[nodiscard]] bool empty() const noexcept;
    [[nodiscard]] std::size_t size() const noexcept;
    [[nodiscard]] std::size_t current_index() const noexcept;
    [[nodiscard]] Document* current() noexcept;
    [[nodiscard]] const Document* current() const noexcept;
    [[nodiscard]] Document& at(std::size_t index) noexcept;
    [[nodiscard]] const Document& at(std::size_t index) const noexcept;
    [[nodiscard]] std::size_t find(const std::filesystem::path& path) const;
    [[nodiscard]] bool any_modified() const noexcept;

    static constexpr std::size_t not_found = static_cast<std::size_t>(-1);

  private:
    std::vector<std::unique_ptr<Document>> documents_;
    std::size_t current_{};
};

} // namespace voxel::editor
