#include "assets/file_io.hpp"
#include "core/profile_bridge.hpp"
#include "core/profile_wire.hpp"

#include <algorithm>
#include <limits>
#include <stdexcept>
#include <voxel/profile_capture.hpp>

namespace voxel {
namespace {

constexpr std::size_t summary_capacity = std::size_t{1} << 20;

} // namespace

double ProfileFrame::gpu_ms() const noexcept {
    double begin = std::numeric_limits<double>::max();
    double end = 0.0;
    for (const ProfileZone& zone : gpu) {
        if (zone.parent < 0) {
            begin = std::min(begin, zone.begin_ms);
            end = std::max(end, zone.begin_ms + zone.duration_ms);
        }
    }
    return end > begin ? end - begin : 0.0;
}

std::string_view ProfileCapture::name(std::uint32_t id) const noexcept {
    return id < names.size() ? std::string_view{names[id]}
                             : std::string_view{"?"};
}

ProfileCaptureReader::ProfileCaptureReader(std::size_t frame_limit)
    : frame_limit_{frame_limit},
      token_{voxel_profile_reader_create(frame_limit)} {}

ProfileCaptureReader::~ProfileCaptureReader() {
    voxel_profile_reader_destroy(token_);
}

void ProfileCaptureReader::clear() {
    voxel_profile_reader_clear(token_);
    capture_ = ProfileCapture{};
    error_.clear();
    header_ = false;
}

void ProfileCaptureReader::feed(std::string_view text) {
    voxel_profile_reader_feed(
        token_, reinterpret_cast<const std::uint8_t*>(text.data()),
        text.size());
    sync();
}

void ProfileCaptureReader::sync() {
    apply_capture_events(
        capture_,
        sized_bytes<VoxelProfileBuffer>([this](VoxelProfileBuffer* buffer) {
            voxel_profile_reader_events(token_, buffer);
        }));
    error_ =
        sized_bytes<VoxelProfileBuffer>([this](VoxelProfileBuffer* buffer) {
            voxel_profile_reader_error(token_, buffer);
        });
    header_ = voxel_profile_reader_has_header(token_) != 0;
}

ProfileCapture load_profile_capture(const std::filesystem::path& path) {
    ProfileCaptureReader reader;
    reader.feed(read_text_file(path));
    if (!reader.error().empty()) {
        throw std::runtime_error{path.string() + ": " + reader.error()};
    }
    if (!reader.has_header()) {
        throw std::runtime_error{path.string() +
                                 ": not a voxel profile capture"};
    }
    return reader.capture();
}

ProfileSummary summarize_profile(const ProfileCapture& capture,
                                 std::size_t first, std::size_t count) {
    const std::string encoded = encode_capture(capture);
    std::uint32_t decoded = 0;
    const std::string summary = sized_bytes<VoxelProfileBuffer>(
        [&](VoxelProfileBuffer* buffer) {
            decoded = voxel_profile_summarize(
                reinterpret_cast<const std::uint8_t*>(encoded.data()),
                encoded.size(), first, count, buffer);
        },
        summary_capacity);
    if (decoded == 0) {
        throw std::runtime_error{"The profile capture could not be summarized"};
    }
    return decode_summary(summary);
}

std::string profile_trace_json(const ProfileCapture& capture) {
    const std::string encoded = encode_capture(capture);
    std::uint32_t decoded = 0;
    std::string trace =
        sized_bytes<VoxelProfileBuffer>([&](VoxelProfileBuffer* buffer) {
            decoded = voxel_profile_trace(
                reinterpret_cast<const std::uint8_t*>(encoded.data()),
                encoded.size(), buffer);
        });
    if (decoded == 0) {
        throw std::runtime_error{"The profile capture could not be exported"};
    }
    return trace;
}

} // namespace voxel
