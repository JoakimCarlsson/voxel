#pragma once

#include <cstdint>

namespace voxel {

class Scene;

/**
 * @brief Names the Rust entity world a scene keeps its hierarchy in.
 * @param scene Scene whose world is wanted.
 * @return The world's token, which the Rust runtime reads.
 */
[[nodiscard]] std::uint64_t entity_world_token(const Scene& scene) noexcept;

} // namespace voxel
