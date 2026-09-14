#pragma once

#include <cstdint>
#include <filesystem>
#include <string>
#include <string_view>
#include <vector>
#include <voxel/component_type.hpp>

namespace voxel {

inline constexpr std::uint32_t schema_protocol_version = 1;

struct GameSchema {
    std::uint32_t protocol_version{schema_protocol_version};
    std::string build_id;
    std::string fingerprint;
    std::vector<ComponentTypeDescriptor> types;
};

[[nodiscard]] std::string write_game_schema(const GameSchema& schema);
[[nodiscard]] GameSchema read_game_schema(std::string_view source);
[[nodiscard]] GameSchema export_game_schema(const ComponentRegistry& registry,
                                            std::string build_id);
void save_game_schema(const GameSchema& schema,
                      const std::filesystem::path& path);
[[nodiscard]] GameSchema load_game_schema(const std::filesystem::path& path);
void apply_game_schema(const GameSchema& schema, ComponentRegistry& registry);

[[nodiscard]] std::string
executable_identity(const std::filesystem::path& executable);

} // namespace voxel
