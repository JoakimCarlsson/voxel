#include "assets/file_io.hpp"
#include "assets/json.hpp"
#include "core/profiler.hpp"

#include <algorithm>
#include <cmath>
#include <exception>
#include <limits>
#include <stdexcept>
#include <unordered_map>
#include <utility>
#include <voxel/profile_capture.hpp>

namespace voxel {
namespace {

constexpr std::string_view capture_format = "voxel-profile";
constexpr int trace_precision = 3;
constexpr double microseconds_per_millisecond = 1000.0;
constexpr int cpu_thread = 1;
constexpr int gpu_thread = 2;
constexpr int worker_thread = 3;

/**
 * @brief Reads a JSON number as an unsigned index.
 * @param value Numeric JSON value.
 * @return The number truncated to an index.
 */
[[nodiscard]] std::uint32_t as_index(const json::Value& value) {
    return static_cast<std::uint32_t>(value.as_number());
}

/**
 * @brief Decodes a JSON array of [name, parent, begin, duration] zones.
 * @param array Array value; null or non-array yields no zones.
 * @return The decoded zones; short entries are skipped.
 */
[[nodiscard]] std::vector<ProfileZone> read_zones(const json::Value* array) {
    std::vector<ProfileZone> zones;
    if (array == nullptr || !array->is(json::Kind::Array)) {
        return zones;
    }
    zones.reserve(array->items().size());
    for (const json::Value& entry : array->items()) {
        const std::vector<json::Value>& fields = entry.items();
        if (fields.size() < 4) {
            continue;
        }
        zones.push_back(
            ProfileZone{as_index(fields[0]),
                        static_cast<std::int32_t>(fields[1].as_number()),
                        fields[2].as_number(), fields[3].as_number()});
    }
    return zones;
}

/**
 * @brief Decodes a JSON array of [name, value] counters.
 * @param array Array value; null or non-array yields no counters.
 * @return The decoded counters; short entries are skipped.
 */
[[nodiscard]] std::vector<ProfileCounter>
read_counters(const json::Value* array) {
    std::vector<ProfileCounter> counters;
    if (array == nullptr || !array->is(json::Kind::Array)) {
        return counters;
    }
    counters.reserve(array->items().size());
    for (const json::Value& entry : array->items()) {
        const std::vector<json::Value>& fields = entry.items();
        if (fields.size() < 2) {
            continue;
        }
        counters.push_back(
            ProfileCounter{as_index(fields[0]), fields[1].as_number()});
    }
    return counters;
}

/**
 * @brief Decodes one frame record.
 * @param value Frame record object.
 * @param index Frame number to assign.
 * @return The frame, with absent fields defaulted.
 */
[[nodiscard]] ProfileFrame read_frame(const json::Value& value,
                                      std::uint64_t index) {
    ProfileFrame entry;
    entry.index = index;
    entry.warmup = value.bool_or("warmup", false);
    entry.begin_ms = value.number_or("begin", 0.0);
    entry.duration_ms = value.number_or("ms", 0.0);
    entry.cpu = read_zones(value.find("cpu"));
    entry.gpu = read_zones(value.find("gpu"));
    entry.workers = read_zones(value.find("workers"));
    entry.counters = read_counters(value.find("counters"));
    return entry;
}

/**
 * @brief Picks a quantile by nearest rank.
 * @param sorted Values in ascending order.
 * @param quantile Quantile from 0 to 1.
 * @return The selected value, or zero when empty.
 */
[[nodiscard]] double nearest_rank(const std::vector<double>& sorted,
                                  double quantile) {
    if (sorted.empty()) {
        return 0.0;
    }
    const auto last = static_cast<double>(sorted.size() - 1);
    const auto rank = static_cast<std::size_t>(std::lround(quantile * last));
    return sorted[std::min(rank, sorted.size() - 1)];
}

/**
 * @brief Summarises samples as mean, deviation, percentiles and maximum.
 * @param values Samples in milliseconds, in any order.
 * @return The distribution; all zero when there are no samples.
 */
[[nodiscard]] ProfileDistribution distribution(std::vector<double> values) {
    ProfileDistribution result;
    if (values.empty()) {
        return result;
    }
    std::ranges::sort(values);
    double total = 0.0;
    for (const double value : values) {
        total += value;
    }
    result.mean_ms = total / static_cast<double>(values.size());
    if (values.size() > 1) {
        double squares = 0.0;
        for (const double value : values) {
            squares += (value - result.mean_ms) * (value - result.mean_ms);
        }
        result.stddev_ms =
            std::sqrt(squares / static_cast<double>(values.size() - 1));
    }
    result.p50_ms = nearest_rank(values, 0.50);
    result.p95_ms = nearest_rank(values, 0.95);
    result.p99_ms = nearest_rank(values, 0.99);
    result.max_ms = values.back();
    return result;
}

/** Per-frame totals for one zone path in the call tree. */
struct PathAccumulator {
    std::uint32_t name{};
    std::int64_t parent{-1};
    ProfileTrack track{ProfileTrack::Cpu};
    std::size_t depth{};
    std::vector<double> total;
    std::vector<double> self;
    double calls{};
    std::vector<std::size_t> children;
};

/** The call-tree paths seen across a range of frames and their timings. */
class PathTable final {
  public:
    /**
     * @brief Creates an empty table.
     * @param frames Number of frames per-path series are sized for.
     */
    explicit PathTable(std::size_t frames) : frames_{frames} {}

    /**
     * @brief Finds or creates the path for a zone under a parent path.
     * @param track Track the zone belongs to.
     * @param parent Parent path index, or -1 for a root.
     * @param name Zone name id.
     * @return The path index.
     */
    [[nodiscard]] std::size_t resolve(ProfileTrack track, std::int64_t parent,
                                      std::uint32_t name) {
        const std::uint64_t key =
            (static_cast<std::uint64_t>(parent + 1) << 33U) |
            (static_cast<std::uint64_t>(track) << 32U) | name;
        if (const auto found = lookup_.find(key); found != lookup_.end()) {
            return found->second;
        }
        const std::size_t index = paths_.size();
        PathAccumulator path;
        path.name = name;
        path.parent = parent;
        path.track = track;
        path.depth =
            parent < 0 ? 0 : paths_[static_cast<std::size_t>(parent)].depth + 1;
        path.total.assign(frames_, 0.0);
        path.self.assign(frames_, 0.0);
        paths_.push_back(std::move(path));
        if (parent < 0) {
            roots_.push_back(index);
        } else {
            paths_[static_cast<std::size_t>(parent)].children.push_back(index);
        }
        lookup_.emplace(key, index);
        return index;
    }

    /**
     * @brief Adds one frame's zones to their paths.
     * @param track Track the zones belong to.
     * @param zones Zones of the frame; parents must precede children.
     * @param frame Frame slot in the per-path series.
     */
    void accumulate(ProfileTrack track, std::span<const ProfileZone> zones,
                    std::size_t frame) {
        resolved_.assign(zones.size(), 0);
        for (std::size_t index = 0; index < zones.size(); ++index) {
            const ProfileZone& zone = zones[index];
            const bool has_parent =
                zone.parent >= 0 &&
                static_cast<std::size_t>(zone.parent) < index;
            const std::int64_t parent_path =
                has_parent
                    ? static_cast<std::int64_t>(
                          resolved_[static_cast<std::size_t>(zone.parent)])
                    : -1;
            const std::size_t path = resolve(track, parent_path, zone.name);
            resolved_[index] = path;
            PathAccumulator& entry = paths_[path];
            entry.total[frame] += zone.duration_ms;
            entry.self[frame] += zone.duration_ms;
            entry.calls += 1.0;
            if (parent_path >= 0) {
                paths_[static_cast<std::size_t>(parent_path)].self[frame] -=
                    zone.duration_ms;
            }
        }
    }

    /**
     * @brief Computes statistics for every path.
     * @param capture Capture providing name text.
     * @return Statistics in depth-first order, tracks first and heavier paths
     * first.
     */
    [[nodiscard]] std::vector<ProfileStatistic>
    statistics(const ProfileCapture& capture) {
        std::vector<ProfileStatistic> output(paths_.size());
        std::vector<std::string> paths(paths_.size());
        for (std::size_t index = 0; index < paths_.size(); ++index) {
            const PathAccumulator& entry = paths_[index];
            const std::string name{capture.name(entry.name)};
            paths[index] = entry.parent < 0
                               ? name
                               : paths[static_cast<std::size_t>(entry.parent)] +
                                     "/" + name;
            const ProfileDistribution totals = distribution(entry.total);
            const ProfileDistribution selves = distribution(entry.self);
            ProfileStatistic& statistic = output[index];
            statistic.path = paths[index];
            statistic.name = name;
            statistic.track = entry.track;
            statistic.depth = entry.depth;
            statistic.calls =
                frames_ == 0 ? 0.0 : entry.calls / static_cast<double>(frames_);
            statistic.mean_ms = totals.mean_ms;
            statistic.self_ms = selves.mean_ms;
            statistic.stddev_ms = totals.stddev_ms;
            statistic.p50_ms = totals.p50_ms;
            statistic.p95_ms = totals.p95_ms;
            statistic.p99_ms = totals.p99_ms;
            statistic.max_ms = totals.max_ms;
        }
        std::vector<ProfileStatistic> ordered;
        ordered.reserve(output.size());
        const auto heavier = [&output](std::size_t a, std::size_t b) {
            if (output[a].track != output[b].track) {
                return output[a].track < output[b].track;
            }
            return output[a].mean_ms > output[b].mean_ms;
        };
        std::vector<std::size_t> pending = roots_;
        std::ranges::sort(pending, heavier);
        std::ranges::reverse(pending);
        while (!pending.empty()) {
            const std::size_t index = pending.back();
            pending.pop_back();
            ordered.push_back(std::move(output[index]));
            std::vector<std::size_t> children = paths_[index].children;
            std::ranges::sort(children, [this](std::size_t a, std::size_t b) {
                return mean(a) > mean(b);
            });
            pending.insert(pending.end(), children.rbegin(), children.rend());
        }
        return ordered;
    }

  private:
    /**
     * @brief Averages a path's total time over its frames.
     * @param index Path index.
     * @return Mean milliseconds, or zero when there are no frames.
     */
    [[nodiscard]] double mean(std::size_t index) const {
        const std::vector<double>& total = paths_[index].total;
        double sum = 0.0;
        for (const double value : total) {
            sum += value;
        }
        return total.empty() ? 0.0 : sum / static_cast<double>(total.size());
    }

    std::size_t frames_{};
    std::vector<PathAccumulator> paths_;
    std::vector<std::size_t> roots_;
    std::vector<std::size_t> resolved_;
    std::unordered_map<std::uint64_t, std::size_t> lookup_;
};

/**
 * @brief Aggregates counters over the selected frames.
 * @param capture Capture providing frames and names.
 * @param selected Indices of the frames to include.
 * @return Mean, minimum, maximum and last value per counter, sorted by name.
 */
[[nodiscard]] std::vector<ProfileCounterStatistic>
counter_statistics(const ProfileCapture& capture,
                   std::span<const std::size_t> selected) {
    struct Accumulator {
        double sum{};
        double min{std::numeric_limits<double>::max()};
        double max{std::numeric_limits<double>::lowest()};
        double last{};
        std::size_t samples{};
    };
    std::vector<std::uint32_t> order;
    std::unordered_map<std::uint32_t, Accumulator> accumulators;
    for (const std::size_t index : selected) {
        for (const ProfileCounter& counter : capture.frames[index].counters) {
            auto [found, inserted] = accumulators.try_emplace(counter.name);
            if (inserted) {
                order.push_back(counter.name);
            }
            Accumulator& entry = found->second;
            entry.sum += counter.value;
            entry.min = std::min(entry.min, counter.value);
            entry.max = std::max(entry.max, counter.value);
            entry.last = counter.value;
            ++entry.samples;
        }
    }
    std::vector<ProfileCounterStatistic> output;
    output.reserve(order.size());
    for (const std::uint32_t name : order) {
        const Accumulator& entry = accumulators.at(name);
        output.push_back(ProfileCounterStatistic{
            std::string{capture.name(name)},
            entry.sum / static_cast<double>(entry.samples), entry.min,
            entry.max, entry.last});
    }
    std::ranges::sort(output, {}, &ProfileCounterStatistic::name);
    return output;
}

/**
 * @brief Appends a millisecond value as microseconds for a trace file.
 * @param out String appended to.
 * @param milliseconds Value to convert and format.
 */
void append_microseconds(std::string& out, double milliseconds) {
    append_fixed(out, milliseconds * microseconds_per_millisecond,
                 trace_precision);
}

/**
 * @brief Appends zones as Chrome trace complete events.
 * @param out String appended to.
 * @param zones Zones to emit; those with unknown names are skipped.
 * @param thread Trace thread id.
 * @param quoted Pre-quoted JSON name literals by name id.
 * @param frame_begin_ms Frame start added to each zone's begin time.
 * @param first In and out flag that suppresses the leading comma for the first
 * event.
 */
void append_trace_zones(std::string& out, std::span<const ProfileZone> zones,
                        int thread, const std::vector<std::string>& quoted,
                        double frame_begin_ms, bool& first) {
    for (const ProfileZone& zone : zones) {
        if (zone.name >= quoted.size()) {
            continue;
        }
        out += first ? "\n" : ",\n";
        first = false;
        out += "{\"ph\":\"X\",\"pid\":1,\"tid\":";
        append_integer(out, thread);
        out += ",\"name\":";
        out += quoted[zone.name];
        out += ",\"ts\":";
        append_microseconds(out, frame_begin_ms + zone.begin_ms);
        out += ",\"dur\":";
        append_microseconds(out, zone.duration_ms);
        out += "}";
    }
}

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
    : frame_limit_{frame_limit} {}

void ProfileCaptureReader::clear() {
    capture_ = ProfileCapture{};
    pending_.clear();
    error_.clear();
    header_ = false;
}

void ProfileCaptureReader::feed(std::string_view text) {
    pending_.append(text);
    std::size_t start = 0;
    while (error_.empty()) {
        const std::size_t newline = pending_.find('\n', start);
        if (newline == std::string::npos) {
            break;
        }
        const std::string_view line{pending_.data() + start, newline - start};
        if (!line.empty()) {
            read_line(line);
        }
        start = newline + 1;
    }
    pending_.erase(0, start);
}

void ProfileCaptureReader::read_line(std::string_view line) {
    json::Value value;
    try {
        value = json::parse(line);
    } catch (const std::exception& problem) {
        error_ = std::string{"unreadable profile line: "} + problem.what();
        return;
    }
    if (!header_) {
        if (value.string_or("format", {}) != capture_format) {
            error_ = "not a voxel profile capture";
            return;
        }
        const auto version =
            static_cast<std::uint32_t>(value.number_or("version", 0.0));
        if (version != profile_capture_version) {
            error_ = "profile capture version " + std::to_string(version) +
                     " found, version " +
                     std::to_string(profile_capture_version) + " required";
            return;
        }
        header_ = true;
        return;
    }
    if (value.find("startup") != nullptr) {
        capture_.startup = read_frame(value, 0);
        return;
    }
    if (const json::Value* frame = value.find("frame"); frame != nullptr) {
        capture_.frames.push_back(
            read_frame(value, static_cast<std::uint64_t>(frame->as_number())));
        if (frame_limit_ != 0 && capture_.frames.size() > frame_limit_) {
            capture_.frames.pop_front();
        }
        return;
    }
    if (const json::Value* name = value.find("name"); name != nullptr) {
        const std::uint32_t id = as_index(*name);
        if (capture_.names.size() <= id) {
            capture_.names.resize(static_cast<std::size_t>(id) + 1);
        }
        capture_.names[id] = value.string_or("text", {});
    }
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
    ProfileSummary summary;
    const std::size_t begin = std::min(first, capture.frames.size());
    const std::size_t end =
        count == 0 ? capture.frames.size()
                   : std::min(capture.frames.size(), begin + count);
    std::vector<std::size_t> selected;
    for (std::size_t index = begin; index < end; ++index) {
        if (!capture.frames[index].warmup) {
            selected.push_back(index);
        }
    }
    summary.frames = selected.size();
    PathTable table{summary.frames};
    std::vector<double> frame_ms;
    std::vector<double> gpu_ms;
    frame_ms.reserve(summary.frames);
    for (std::size_t slot = 0; slot < selected.size(); ++slot) {
        const ProfileFrame& frame = capture.frames[selected[slot]];
        frame_ms.push_back(frame.duration_ms);
        if (!frame.gpu.empty()) {
            gpu_ms.push_back(frame.gpu_ms());
        }
        table.accumulate(ProfileTrack::Cpu, frame.cpu, slot);
        table.accumulate(ProfileTrack::Gpu, frame.gpu, slot);
        table.accumulate(ProfileTrack::Worker, frame.workers, slot);
    }
    summary.frame = distribution(std::move(frame_ms));
    summary.gpu = distribution(std::move(gpu_ms));
    summary.zones = table.statistics(capture);
    summary.counters = counter_statistics(capture, selected);
    return summary;
}

std::string profile_trace_json(const ProfileCapture& capture) {
    std::vector<std::string> quoted;
    quoted.reserve(capture.names.size());
    for (const std::string& name : capture.names) {
        quoted.push_back(quoted_json(name));
    }
    std::string out = "{\"displayTimeUnit\":\"ms\",\"traceEvents\":[";
    bool first = true;
    for (const auto& [thread, label] :
         {std::pair{cpu_thread, "CPU"}, std::pair{gpu_thread, "GPU"},
          std::pair{worker_thread, "Workers"}}) {
        out += first ? "\n" : ",\n";
        first = false;
        out += "{\"ph\":\"M\",\"pid\":1,\"tid\":";
        append_integer(out, thread);
        out += ",\"name\":\"thread_name\",\"args\":{\"name\":\"";
        out += label;
        out += "\"}}";
    }
    if (capture.startup.has_value()) {
        append_trace_zones(out, capture.startup->cpu, cpu_thread, quoted,
                           capture.startup->begin_ms, first);
        append_trace_zones(out, capture.startup->workers, worker_thread, quoted,
                           capture.startup->begin_ms, first);
    }
    for (const ProfileFrame& frame : capture.frames) {
        append_trace_zones(out, frame.workers, worker_thread, quoted,
                           frame.begin_ms, first);
        append_trace_zones(out, frame.cpu, cpu_thread, quoted, frame.begin_ms,
                           first);
        append_trace_zones(out, frame.gpu, gpu_thread, quoted, frame.begin_ms,
                           first);
        for (const ProfileCounter& counter : frame.counters) {
            if (counter.name >= quoted.size()) {
                continue;
            }
            out += ",\n{\"ph\":\"C\",\"pid\":1,\"name\":";
            out += quoted[counter.name];
            out += ",\"ts\":";
            append_microseconds(out, frame.begin_ms);
            out += ",\"args\":{\"value\":";
            append_fixed(out, counter.value, trace_precision);
            out += "}}";
        }
    }
    out += "\n]}\n";
    return out;
}

} // namespace voxel
