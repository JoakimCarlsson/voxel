#include "core/byte_stream.hpp"

namespace voxel {

void BinaryWriter::u8(std::uint8_t value) {
    raw(value);
}

void BinaryWriter::boolean(bool value) {
    raw(static_cast<std::uint8_t>(value ? 1 : 0));
}

void BinaryWriter::u32(std::uint32_t value) {
    raw(value);
}

void BinaryWriter::i32(std::int32_t value) {
    raw(value);
}

void BinaryWriter::u64(std::uint64_t value) {
    raw(value);
}

void BinaryWriter::f64(double value) {
    raw(value);
}

void BinaryWriter::text(std::string_view value) {
    u32(static_cast<std::uint32_t>(value.size()));
    bytes_.append(value);
}

std::uint8_t BinaryReader::u8() {
    return raw<std::uint8_t>();
}

std::uint32_t BinaryReader::u32() {
    return raw<std::uint32_t>();
}

std::int32_t BinaryReader::i32() {
    return raw<std::int32_t>();
}

std::uint64_t BinaryReader::u64() {
    return raw<std::uint64_t>();
}

double BinaryReader::f64() {
    return raw<double>();
}

std::string BinaryReader::text() {
    const std::uint32_t length = u32();
    if (bytes_.size() - position_ < length) {
        throw std::runtime_error{"byte stream is truncated"};
    }
    std::string value{bytes_.substr(position_, length)};
    position_ += length;
    return value;
}

} // namespace voxel
