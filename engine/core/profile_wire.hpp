#pragma once

#include "core/byte_stream.hpp"
#include "core/profile_bridge.hpp"

#include <string>
#include <string_view>
#include <voxel/profile_capture.hpp>

namespace voxel {

/**
 * @brief Encodes a capture for the bridge: the names, the optional startup
 * frame and the frames.
 * @param capture Capture to encode.
 * @return The encoded bytes.
 */
[[nodiscard]] std::string encode_capture(const ProfileCapture& capture);
/**
 * @brief Applies the changes a capture reader reports to a capture.
 * @param capture Capture mirrored from the reader.
 * @param bytes Encoded changes.
 * @throws std::runtime_error When the bytes are malformed.
 */
void apply_capture_events(ProfileCapture& capture, std::string_view bytes);
/**
 * @brief Decodes a summary the bridge produced.
 * @param bytes Encoded summary.
 * @return The summary.
 * @throws std::runtime_error When the bytes are malformed.
 */
[[nodiscard]] ProfileSummary decode_summary(std::string_view bytes);

} // namespace voxel
