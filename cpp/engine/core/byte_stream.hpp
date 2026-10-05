#pragma once

#include <cstddef>
#include <cstdint>
#include <cstring>
#include <stdexcept>
#include <string>
#include <string_view>

namespace voxel {

/**
 * @brief Fills a string from a bridge call that writes into a caller-sized
 * buffer, calling again with a larger one when the first was too small.
 * @tparam Buffer Bridge buffer struct of data, capacity and length.
 * @param call Callable taking a pointer to the buffer.
 * @param first_capacity Size of the first buffer offered.
 * @return The bytes the call wrote.
 */
template <typename Buffer, typename Call>
[[nodiscard]] std::string sized_bytes(Call&& call,
                                      std::size_t first_capacity = 4096) {
    std::string bytes(first_capacity, '\0');
    for (;;) {
        Buffer buffer{reinterpret_cast<std::uint8_t*>(bytes.data()),
                      bytes.size(), 0};
        call(&buffer);
        if (buffer.length <= bytes.size()) {
            bytes.resize(buffer.length);
            return bytes;
        }
        bytes.assign(buffer.length, '\0');
    }
}

/** Appends little-endian values to a byte string. */
class BinaryWriter final {
  public:
    /** @brief Appends a byte. */
    void u8(std::uint8_t value);
    /** @brief Appends a boolean as one byte. */
    void boolean(bool value);
    /** @brief Appends a `u32`. */
    void u32(std::uint32_t value);
    /** @brief Appends an `i32`. */
    void i32(std::int32_t value);
    /** @brief Appends a `u64`. */
    void u64(std::uint64_t value);
    /** @brief Appends an `f64`. */
    void f64(double value);
    /** @brief Appends a length-prefixed string. */
    void text(std::string_view value);
    /** @brief Returns the bytes written. */
    [[nodiscard]] const std::string& bytes() const noexcept {
        return bytes_;
    }

  private:
    /** @brief Appends the raw bytes of a trivially copyable value. */
    template <typename Value> void raw(Value value) {
        bytes_.append(reinterpret_cast<const char*>(&value), sizeof(Value));
    }

    std::string bytes_;
};

/** Reads little-endian values from a byte string. */
class BinaryReader final {
  public:
    /** @brief Starts reading at the first byte of text, which must outlive the
     * reader. */
    explicit BinaryReader(std::string_view bytes) noexcept : bytes_{bytes} {}

    /** @brief Reads a byte.
     * @throws std::runtime_error When the bytes run out. */
    [[nodiscard]] std::uint8_t u8();
    /** @brief Reads a `u32`.
     * @throws std::runtime_error When the bytes run out. */
    [[nodiscard]] std::uint32_t u32();
    /** @brief Reads an `i32`.
     * @throws std::runtime_error When the bytes run out. */
    [[nodiscard]] std::int32_t i32();
    /** @brief Reads a `u64`.
     * @throws std::runtime_error When the bytes run out. */
    [[nodiscard]] std::uint64_t u64();
    /** @brief Reads an `f64`.
     * @throws std::runtime_error When the bytes run out. */
    [[nodiscard]] double f64();
    /** @brief Reads a length-prefixed string.
     * @throws std::runtime_error When the bytes run out. */
    [[nodiscard]] std::string text();
    /** @brief Reports whether every byte has been read. */
    [[nodiscard]] bool finished() const noexcept {
        return position_ == bytes_.size();
    }

  private:
    /** @brief Reads the raw bytes of a trivially copyable value. */
    template <typename Value> [[nodiscard]] Value raw() {
        if (bytes_.size() - position_ < sizeof(Value)) {
            throw std::runtime_error{"byte stream is truncated"};
        }
        Value value;
        std::memcpy(&value, bytes_.data() + position_, sizeof(Value));
        position_ += sizeof(Value);
        return value;
    }

    std::string_view bytes_;
    std::size_t position_{};
};

} // namespace voxel
