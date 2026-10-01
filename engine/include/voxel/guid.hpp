#pragma once

#include <cstddef>
#include <cstdint>
#include <functional>
#include <optional>
#include <string>
#include <string_view>

namespace voxel {

/** @brief A 128-bit globally unique identifier. */
struct Guid {
    std::uint64_t high{};
    std::uint64_t low{};

    /**
     * @brief Tells whether the identifier is set.
     * @return True when not all zero.
     */
    [[nodiscard]] constexpr bool valid() const noexcept {
        return high != 0 || low != 0;
    }

    /**
     * @brief Compares identifiers.
     * @return True when equal.
     */
    [[nodiscard]] constexpr bool
    operator==(const Guid&) const noexcept = default;
    /**
     * @brief Orders identifiers.
     * @return The ordering.
     */
    [[nodiscard]] constexpr auto
    operator<=>(const Guid&) const noexcept = default;
};

/**
 * @brief Generates a random identifier.
 * @return A new identifier.
 */
[[nodiscard]] Guid generate_guid();
/**
 * @brief Formats an identifier as text.
 * @param value Identifier.
 * @return Textual form.
 */
[[nodiscard]] std::string to_string(Guid value);
/**
 * @brief Parses an identifier from text.
 * @param text Textual form.
 * @return The identifier, or nothing when malformed.
 */
[[nodiscard]] std::optional<Guid> guid_from_string(std::string_view text);

/** @brief Hash functor for identifiers. */
struct GuidHash {
    /**
     * @brief Hashes an identifier.
     * @param value Identifier.
     * @return Hash value.
     */
    [[nodiscard]] std::size_t operator()(Guid value) const noexcept {
        const std::size_t first = std::hash<std::uint64_t>{}(value.high);
        const std::size_t second = std::hash<std::uint64_t>{}(value.low);
        return first ^
               (second + 0x9E3779B97F4A7C15ULL + (first << 6) + (first >> 2));
    }
};

} // namespace voxel
