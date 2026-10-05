#include "core/profile_wire.hpp"

#include <utility>
#include <vector>

namespace voxel {
namespace {

constexpr std::uint32_t event_name = 0;
constexpr std::uint32_t event_startup = 1;
constexpr std::uint32_t event_frame = 2;
constexpr std::uint32_t event_drop_front = 3;

/**
 * @brief Appends zones as a count followed by each zone.
 * @param out Writer appended to.
 * @param zones Zones to encode.
 */
void write_zones(BinaryWriter& out, const std::vector<ProfileZone>& zones) {
    out.u32(static_cast<std::uint32_t>(zones.size()));
    for (const ProfileZone& zone : zones) {
        out.u32(zone.name);
        out.i32(zone.parent);
        out.f64(zone.begin_ms);
        out.f64(zone.duration_ms);
    }
}

/**
 * @brief Appends a frame.
 * @param out Writer appended to.
 * @param frame Frame to encode.
 */
void write_frame(BinaryWriter& out, const ProfileFrame& frame) {
    out.u64(frame.index);
    out.f64(frame.begin_ms);
    out.f64(frame.duration_ms);
    out.boolean(frame.warmup);
    write_zones(out, frame.cpu);
    write_zones(out, frame.gpu);
    write_zones(out, frame.workers);
    out.u32(static_cast<std::uint32_t>(frame.counters.size()));
    for (const ProfileCounter& counter : frame.counters) {
        out.u32(counter.name);
        out.f64(counter.value);
    }
}

/**
 * @brief Reads zones.
 * @param in Reader read from.
 * @return The zones.
 */
[[nodiscard]] std::vector<ProfileZone> read_zones(BinaryReader& in) {
    std::vector<ProfileZone> zones(in.u32());
    for (ProfileZone& zone : zones) {
        zone.name = in.u32();
        zone.parent = in.i32();
        zone.begin_ms = in.f64();
        zone.duration_ms = in.f64();
    }
    return zones;
}

/**
 * @brief Reads a frame.
 * @param in Reader read from.
 * @return The frame.
 */
[[nodiscard]] ProfileFrame read_frame(BinaryReader& in) {
    ProfileFrame frame;
    frame.index = in.u64();
    frame.begin_ms = in.f64();
    frame.duration_ms = in.f64();
    frame.warmup = in.u8() != 0;
    frame.cpu = read_zones(in);
    frame.gpu = read_zones(in);
    frame.workers = read_zones(in);
    frame.counters.resize(in.u32());
    for (ProfileCounter& counter : frame.counters) {
        counter.name = in.u32();
        counter.value = in.f64();
    }
    return frame;
}

/**
 * @brief Reads a distribution.
 * @param in Reader read from.
 * @return The distribution.
 */
[[nodiscard]] ProfileDistribution read_distribution(BinaryReader& in) {
    ProfileDistribution value;
    value.mean_ms = in.f64();
    value.stddev_ms = in.f64();
    value.p50_ms = in.f64();
    value.p95_ms = in.f64();
    value.p99_ms = in.f64();
    value.max_ms = in.f64();
    return value;
}

} // namespace

std::string encode_capture(const ProfileCapture& capture) {
    BinaryWriter out;
    out.u32(static_cast<std::uint32_t>(capture.names.size()));
    for (const std::string& name : capture.names) {
        out.text(name);
    }
    out.boolean(capture.startup.has_value());
    if (capture.startup.has_value()) {
        write_frame(out, *capture.startup);
    }
    out.u32(static_cast<std::uint32_t>(capture.frames.size()));
    for (const ProfileFrame& frame : capture.frames) {
        write_frame(out, frame);
    }
    return out.bytes();
}

void apply_capture_events(ProfileCapture& capture, std::string_view bytes) {
    if (bytes.empty()) {
        return;
    }
    BinaryReader in{bytes};
    const std::uint32_t count = in.u32();
    for (std::uint32_t index = 0; index < count; ++index) {
        switch (in.u32()) {
        case event_name: {
            const std::uint32_t id = in.u32();
            if (capture.names.size() <= id) {
                capture.names.resize(static_cast<std::size_t>(id) + 1);
            }
            capture.names[id] = in.text();
            break;
        }
        case event_startup:
            capture.startup = read_frame(in);
            break;
        case event_frame:
            capture.frames.push_back(read_frame(in));
            break;
        case event_drop_front:
            if (!capture.frames.empty()) {
                capture.frames.pop_front();
            }
            break;
        default:
            throw std::runtime_error{"unknown profile capture event"};
        }
    }
}

ProfileSummary decode_summary(std::string_view bytes) {
    BinaryReader in{bytes};
    ProfileSummary summary;
    summary.frames = static_cast<std::size_t>(in.u64());
    summary.frame = read_distribution(in);
    summary.gpu = read_distribution(in);
    summary.zones.resize(in.u32());
    for (ProfileStatistic& zone : summary.zones) {
        zone.path = in.text();
        zone.name = in.text();
        zone.track = static_cast<ProfileTrack>(in.u8());
        zone.depth = static_cast<std::size_t>(in.u64());
        zone.calls = in.f64();
        zone.mean_ms = in.f64();
        zone.self_ms = in.f64();
        zone.stddev_ms = in.f64();
        zone.p50_ms = in.f64();
        zone.p95_ms = in.f64();
        zone.p99_ms = in.f64();
        zone.max_ms = in.f64();
    }
    summary.counters.resize(in.u32());
    for (ProfileCounterStatistic& counter : summary.counters) {
        counter.name = in.text();
        counter.mean = in.f64();
        counter.min = in.f64();
        counter.max = in.f64();
        counter.last = in.f64();
    }
    return summary;
}

} // namespace voxel
