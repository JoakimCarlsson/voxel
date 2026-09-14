#pragma once

#include <cstddef>
#include <cstdint>
#include <functional>
#include <optional>
#include <string>
#include <string_view>

namespace voxel {

struct Guid {
    std::uint64_t high{};
    std::uint64_t low{};

    [[nodiscard]] constexpr bool valid() const noexcept {
        return high != 0 || low != 0;
    }

    [[nodiscard]] constexpr bool
    operator==(const Guid&) const noexcept = default;
    [[nodiscard]] constexpr auto
    operator<=>(const Guid&) const noexcept = default;
};

[[nodiscard]] Guid generate_guid();
[[nodiscard]] std::string to_string(Guid value);
[[nodiscard]] std::optional<Guid> guid_from_string(std::string_view text);

struct GuidHash {
    [[nodiscard]] std::size_t operator()(Guid value) const noexcept {
        const std::size_t first = std::hash<std::uint64_t>{}(value.high);
        const std::size_t second = std::hash<std::uint64_t>{}(value.low);
        return first ^
               (second + 0x9E3779B97F4A7C15ULL + (first << 6) + (first >> 2));
    }
};

} // namespace voxel
