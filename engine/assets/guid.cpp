#include <array>
#include <random>
#include <voxel/guid.hpp>

namespace voxel {
namespace {

/** Number of hexadecimal characters in a Guid's text form. */
constexpr std::size_t guid_text_length = 32;

/**
 * @brief Returns the thread-local random generator used for Guids.
 * @return The generator.
 */
[[nodiscard]] std::mt19937_64& engine() {
    static thread_local std::mt19937_64 generator{std::random_device{}()};
    return generator;
}

/**
 * @brief Converts a hexadecimal digit.
 * @param character Digit character, either case.
 * @return The digit value, or nullopt for a non-hex character.
 */
[[nodiscard]] std::optional<std::uint64_t> hex_value(char character) noexcept {
    if (character >= '0' && character <= '9') {
        return static_cast<std::uint64_t>(character - '0');
    }
    if (character >= 'a' && character <= 'f') {
        return static_cast<std::uint64_t>(character - 'a') + 10;
    }
    if (character >= 'A' && character <= 'F') {
        return static_cast<std::uint64_t>(character - 'A') + 10;
    }
    return std::nullopt;
}

/**
 * @brief Appends a value as 16 lowercase hexadecimal digits.
 * @param out Output text.
 * @param value Value to append.
 */
void append_hex(std::string& out, std::uint64_t value) {
    constexpr std::array<char, 16> digits{'0', '1', '2', '3', '4', '5',
                                          '6', '7', '8', '9', 'a', 'b',
                                          'c', 'd', 'e', 'f'};
    for (int shift = 60; shift >= 0; shift -= 4) {
        out.push_back(digits[(value >> shift) & 0xFULL]);
    }
}

} // namespace

Guid generate_guid() {
    std::uniform_int_distribution<std::uint64_t> distribution;
    Guid value{distribution(engine()), distribution(engine())};
    if (!value.valid()) {
        value.low = 1;
    }
    return value;
}

std::string to_string(Guid value) {
    std::string text;
    text.reserve(guid_text_length);
    append_hex(text, value.high);
    append_hex(text, value.low);
    return text;
}

std::optional<Guid> guid_from_string(std::string_view text) {
    if (text.size() != guid_text_length) {
        return std::nullopt;
    }
    Guid value{};
    for (std::size_t index = 0; index < guid_text_length; ++index) {
        const std::optional<std::uint64_t> digit = hex_value(text[index]);
        if (!digit.has_value()) {
            return std::nullopt;
        }
        std::uint64_t& part = index < 16 ? value.high : value.low;
        part = (part << 4) | *digit;
    }
    return value;
}

} // namespace voxel
