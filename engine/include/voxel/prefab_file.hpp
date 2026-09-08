#pragma once

#include <cstddef>
#include <filesystem>
#include <span>
#include <vector>
#include <voxel/prefab.hpp>

namespace voxel {

[[nodiscard]] std::vector<std::byte> write_prefab(const Prefab& prefab);
[[nodiscard]] Prefab read_prefab(std::span<const std::byte> bytes);

void save_prefab(const Prefab& prefab, const std::filesystem::path& path);
[[nodiscard]] Prefab load_prefab(const std::filesystem::path& path);

} // namespace voxel
