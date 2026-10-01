#include "core/profiler.hpp"

#include "assets/json.hpp"

#include <array>
#include <atomic>
#include <charconv>
#include <mutex>
#include <stdexcept>
#include <unordered_map>
#include <voxel/profiler.hpp>

namespace voxel {
namespace {

constexpr std::size_t max_zones_per_frame = 8192;
constexpr int number_precision = 4;

/** Process-wide table of interned profile names. */
struct NameRegistry {
    std::mutex mutex;
    std::vector<std::string> names;
    std::unordered_map<std::string, std::uint32_t> ids;
};

/**
 * @brief Gets the process-wide name registry.
 * @return The lazily created registry.
 */
[[nodiscard]] NameRegistry& registry() {
    static NameRegistry instance;
    return instance;
}

thread_local FrameProfiler* active = nullptr;
std::atomic<FrameProfiler*> shared{nullptr};
constexpr std::int32_t worker_zone = -2;

/**
 * @brief Appends a millisecond value at the capture's fixed precision.
 * @param out String appended to.
 * @param value Value to format.
 */
void append_number(std::string& out, double value) {
    append_fixed(out, value, number_precision);
}

/**
 * @brief Appends zones as a JSON array of [name, parent, begin, duration].
 * @param out String appended to.
 * @param zones Zones to encode.
 */
void append_zones(std::string& out, std::span<const ProfileZone> zones) {
    out.push_back('[');
    for (std::size_t index = 0; index < zones.size(); ++index) {
        const ProfileZone& zone = zones[index];
        if (index != 0) {
            out.push_back(',');
        }
        out.push_back('[');
        append_integer(out, zone.name);
        out.push_back(',');
        append_integer(out, zone.parent);
        out.push_back(',');
        append_number(out, zone.begin_ms);
        out.push_back(',');
        append_number(out, zone.duration_ms);
        out.push_back(']');
    }
    out.push_back(']');
}

/**
 * @brief Appends counters as a JSON array of [name, value].
 * @param out String appended to.
 * @param counters Counters to encode.
 */
void append_counters(std::string& out,
                     std::span<const ProfileCounter> counters) {
    out.push_back('[');
    for (std::size_t index = 0; index < counters.size(); ++index) {
        if (index != 0) {
            out.push_back(',');
        }
        out.push_back('[');
        append_integer(out, counters[index].name);
        out.push_back(',');
        append_number(out, counters[index].value);
        out.push_back(']');
    }
    out.push_back(']');
}

} // namespace

void append_integer(std::string& out, std::int64_t value) {
    std::array<char, 24> buffer{};
    const auto result =
        std::to_chars(buffer.data(), buffer.data() + buffer.size(), value);
    out.append(buffer.data(), result.ptr);
}

void append_fixed(std::string& out, double value, int precision) {
    std::array<char, 64> buffer{};
    const auto result =
        std::to_chars(buffer.data(), buffer.data() + buffer.size(), value,
                      std::chars_format::fixed, precision);
    if (result.ec != std::errc{}) {
        out.push_back('0');
        return;
    }
    out.append(buffer.data(), result.ptr);
}

std::string quoted_json(std::string_view text) {
    std::string quoted = json::write(json::Value::text(std::string{text}));
    while (!quoted.empty() &&
           (quoted.back() == '\n' || quoted.back() == '\r')) {
        quoted.pop_back();
    }
    return quoted;
}

std::uint32_t intern_profile_name(std::string_view text) {
    NameRegistry& names = registry();
    const std::scoped_lock lock{names.mutex};
    std::string key{text};
    if (const auto found = names.ids.find(key); found != names.ids.end()) {
        return found->second;
    }
    const auto id = static_cast<std::uint32_t>(names.names.size());
    names.names.push_back(key);
    names.ids.emplace(std::move(key), id);
    return id;
}

std::vector<std::string> profile_names_from(std::size_t first) {
    NameRegistry& names = registry();
    const std::scoped_lock lock{names.mutex};
    if (first >= names.names.size()) {
        return {};
    }
    return {names.names.begin() + static_cast<std::ptrdiff_t>(first),
            names.names.end()};
}

std::string profile_name_text(std::uint32_t id) {
    NameRegistry& names = registry();
    const std::scoped_lock lock{names.mutex};
    return id < names.names.size() ? names.names[id] : std::string{};
}

FrameProfiler* active_profiler() noexcept {
    return active;
}

FrameProfiler* recording_profiler() noexcept {
    return active != nullptr && active->in_frame() ? active : nullptr;
}

void set_active_profiler(FrameProfiler* profiler) noexcept {
    active = profiler;
    shared.store(profiler, std::memory_order_release);
}

FrameProfiler::FrameProfiler(const std::filesystem::path& output)
    : start_{Clock::now()}, workers_{start_} {
    std::error_code failure;
    if (output.has_parent_path()) {
        std::filesystem::create_directories(output.parent_path(), failure);
    }
#ifdef _WIN32
    file_ = _wfopen(output.c_str(), L"wb");
#else
    file_ = std::fopen(output.c_str(), "wb");
#endif
    if (file_ == nullptr) {
        throw std::runtime_error{"Could not open the profile capture " +
                                 output.string()};
    }
    line_ = "{\"format\":\"voxel-profile\",\"version\":";
    append_integer(line_, profile_capture_version);
    line_ += "}\n";
    std::fwrite(line_.data(), 1, line_.size(), file_);
    std::fflush(file_);
    stack_.reserve(64);
    frame_.cpu.reserve(256);
}

FrameProfiler::~FrameProfiler() {
    finish();
}

void FrameProfiler::finish() {
    if (file_ == nullptr) {
        return;
    }
    in_frame_ = false;
    if (shared.load(std::memory_order_acquire) == this) {
        shared.store(nullptr, std::memory_order_release);
    }
    if (awaiting_gpu_.has_value()) {
        write(*awaiting_gpu_, "frame");
        awaiting_gpu_.reset();
    }
    std::fclose(file_);
    file_ = nullptr;
}

double FrameProfiler::now_ms() const noexcept {
    return std::chrono::duration<double, std::milli>(Clock::now() -
                                                     frame_start_)
        .count();
}

void FrameProfiler::begin_startup() {
    open_frame(0);
    startup_ = in_frame_;
}

void FrameProfiler::begin_frame(std::uint64_t index, bool warmup) {
    open_frame(index);
    frame_.warmup = warmup;
}

void FrameProfiler::open_frame(std::uint64_t index) {
    frame_start_ = Clock::now();
    frame_.index = index;
    frame_.begin_ms =
        std::chrono::duration<double, std::milli>(frame_start_ - start_)
            .count();
    frame_.duration_ms = 0.0;
    frame_.cpu.clear();
    frame_.gpu.clear();
    frame_.counters.clear();
    frame_.workers.clear();
    frame_.warmup = false;
    stack_.clear();
    expects_gpu_ = false;
    startup_ = false;
    in_frame_ = file_ != nullptr;
}

void FrameProfiler::end_frame() {
    if (!in_frame_) {
        return;
    }
    in_frame_ = false;
    frame_.duration_ms = now_ms();
    frame_.workers = workers_.collect(frame_.begin_ms);
    if (startup_) {
        startup_ = false;
        write(frame_, "startup");
        return;
    }
    if (awaiting_gpu_.has_value()) {
        write(*awaiting_gpu_, "frame");
        awaiting_gpu_.reset();
    }
    if (expects_gpu_) {
        awaiting_gpu_ = frame_;
    } else {
        write(frame_, "frame");
    }
}

std::int32_t FrameProfiler::begin_zone(std::uint32_t name) noexcept {
    if (!in_frame_ || frame_.cpu.size() >= max_zones_per_frame) {
        return -1;
    }
    const auto zone = static_cast<std::int32_t>(frame_.cpu.size());
    frame_.cpu.push_back(
        ProfileZone{name, stack_.empty() ? -1 : stack_.back(), now_ms(), 0.0});
    stack_.push_back(zone);
    return zone;
}

void FrameProfiler::end_zone(std::int32_t zone) noexcept {
    if (!in_frame_ || stack_.empty() || stack_.back() != zone) {
        return;
    }
    ProfileZone& entry = frame_.cpu[static_cast<std::size_t>(zone)];
    entry.duration_ms = now_ms() - entry.begin_ms;
    stack_.pop_back();
}

void FrameProfiler::resume_zone(std::int32_t zone) noexcept {
    if (in_frame_ && zone >= 0 &&
        static_cast<std::size_t>(zone) < frame_.cpu.size()) {
        stack_.push_back(zone);
    }
}

void FrameProfiler::suspend_zone(std::int32_t zone,
                                 double elapsed_ms) noexcept {
    if (!in_frame_ || stack_.empty() || stack_.back() != zone) {
        return;
    }
    frame_.cpu[static_cast<std::size_t>(zone)].duration_ms += elapsed_ms;
    stack_.pop_back();
}

void FrameProfiler::counter(std::uint32_t name, double value) {
    if (in_frame_) {
        frame_.counters.push_back(ProfileCounter{name, value});
    }
}

bool FrameProfiler::begin_worker_zone(std::uint32_t name) noexcept {
    if (file_ == nullptr) {
        return false;
    }
    try {
        workers_.begin(name);
    } catch (...) {
        return false;
    }
    return true;
}

void FrameProfiler::end_worker_zone() noexcept {
    workers_.end();
}

void FrameProfiler::name_worker_thread(std::uint32_t name) {
    workers_.name_current_thread(name);
}

void FrameProfiler::expect_gpu() noexcept {
    expects_gpu_ = in_frame_;
}

void FrameProfiler::submit_gpu(std::uint64_t frame,
                               std::vector<ProfileZone> zones,
                               std::span<const ProfileCounter> counters) {
    if (!awaiting_gpu_.has_value() || awaiting_gpu_->index != frame) {
        return;
    }
    awaiting_gpu_->gpu = std::move(zones);
    awaiting_gpu_->counters.insert(awaiting_gpu_->counters.end(),
                                   counters.begin(), counters.end());
    write(*awaiting_gpu_, "frame");
    awaiting_gpu_.reset();
}

void FrameProfiler::write_new_names() {
    const std::vector<std::string> added = profile_names_from(names_written_);
    for (const std::string& name : added) {
        line_ += "{\"name\":";
        append_integer(line_, static_cast<std::int64_t>(names_written_));
        line_ += ",\"text\":";
        line_ += quoted_json(name);
        line_ += "}\n";
        ++names_written_;
    }
}

void FrameProfiler::write(const ProfileFrame& frame, std::string_view kind) {
    if (file_ == nullptr) {
        return;
    }
    line_.clear();
    write_new_names();
    line_ += "{\"";
    line_ += kind;
    line_ += "\":";
    append_integer(line_, static_cast<std::int64_t>(frame.index));
    if (frame.warmup) {
        line_ += ",\"warmup\":true";
    }
    line_ += ",\"begin\":";
    append_number(line_, frame.begin_ms);
    line_ += ",\"ms\":";
    append_number(line_, frame.duration_ms);
    line_ += ",\"cpu\":";
    append_zones(line_, frame.cpu);
    line_ += ",\"gpu\":";
    append_zones(line_, frame.gpu);
    line_ += ",\"workers\":";
    append_zones(line_, frame.workers);
    line_ += ",\"counters\":";
    append_counters(line_, frame.counters);
    line_ += "}\n";
    std::fwrite(line_.data(), 1, line_.size(), file_);
    std::fflush(file_);
}

ProfileName::ProfileName(std::string_view text)
    : id_{intern_profile_name(text)} {}

ProfileScope::ProfileScope(const ProfileName& name) noexcept {
    if (FrameProfiler* profiler = active; profiler != nullptr) {
        zone_ = profiler->begin_zone(name.id());
        return;
    }
    if (FrameProfiler* profiler = shared.load(std::memory_order_acquire);
        profiler != nullptr && profiler->begin_worker_zone(name.id())) {
        zone_ = worker_zone;
    }
}

ProfileScope::~ProfileScope() {
    if (zone_ == worker_zone) {
        if (FrameProfiler* profiler = shared.load(std::memory_order_acquire);
            profiler != nullptr) {
            profiler->end_worker_zone();
        }
        return;
    }
    if (zone_ >= 0 && active != nullptr) {
        active->end_zone(zone_);
    }
}

void profile_thread_name(std::string_view name) {
    const std::uint32_t id = intern_profile_name(name);
    remember_worker_thread_name(id);
    if (active == nullptr) {
        if (FrameProfiler* profiler = shared.load(std::memory_order_acquire);
            profiler != nullptr) {
            profiler->name_worker_thread(id);
        }
    }
}

bool profiling() noexcept {
    return recording_profiler() != nullptr;
}

void profile_counter(const ProfileName& name, double value) {
    if (FrameProfiler* profiler = recording_profiler(); profiler != nullptr) {
        profiler->counter(name.id(), value);
    }
}

void profile_counter(std::string_view name, double value) {
    if (FrameProfiler* profiler = recording_profiler(); profiler != nullptr) {
        profiler->counter(intern_profile_name(name), value);
    }
}

} // namespace voxel
