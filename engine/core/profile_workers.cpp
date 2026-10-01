#include "core/profile_workers.hpp"

#include "core/profiler.hpp"

#include <algorithm>
#include <atomic>
#include <limits>

namespace voxel {
namespace {

constexpr std::uint32_t unnamed = std::numeric_limits<std::uint32_t>::max();

/** The calling thread's cached stream and its remembered name. */
struct LocalStream {
    std::uint64_t generation{};
    void* stream{};
    std::uint32_t name{unnamed};
};

thread_local LocalStream local;
std::atomic<std::uint64_t> next_generation{1};

} // namespace

void remember_worker_thread_name(std::uint32_t name) noexcept {
    local.name = name;
}

WorkerStreams::WorkerStreams(Clock::time_point start)
    : start_{start},
      generation_{next_generation.fetch_add(1, std::memory_order_relaxed)} {}

double WorkerStreams::elapsed_ms() const noexcept {
    return std::chrono::duration<double, std::milli>(Clock::now() - start_)
        .count();
}

WorkerStreams::Stream& WorkerStreams::current() {
    if (local.generation == generation_ && local.stream != nullptr) {
        return *static_cast<Stream*>(local.stream);
    }
    auto stream = std::make_unique<Stream>();
    stream->name =
        local.name != unnamed ? local.name : intern_profile_name("worker");
    Stream& created = *stream;
    {
        const std::scoped_lock lock{mutex_};
        streams_.push_back(std::move(stream));
    }
    local.generation = generation_;
    local.stream = &created;
    return created;
}

void WorkerStreams::begin(std::uint32_t name) {
    Stream& stream = current();
    const std::scoped_lock lock{stream.mutex};
    stream.open.emplace_back(name, elapsed_ms());
}

void WorkerStreams::end() noexcept {
    if (local.generation != generation_ || local.stream == nullptr) {
        return;
    }
    auto& stream = *static_cast<Stream*>(local.stream);
    const double now = elapsed_ms();
    const std::scoped_lock lock{stream.mutex};
    if (stream.open.empty()) {
        return;
    }
    const auto [name, begin] = stream.open.back();
    stream.open.pop_back();
    try {
        stream.done.push_back(
            Completed{name, static_cast<std::uint32_t>(stream.open.size()),
                      begin, now - begin});
    } catch (...) {
        return;
    }
}

void WorkerStreams::name_current_thread(std::uint32_t name) {
    Stream& stream = current();
    const std::scoped_lock lock{stream.mutex};
    stream.name = name;
}

void WorkerStreams::append_stream(std::vector<ProfileZone>& zones,
                                  Stream& stream, double frame_begin_ms) {
    std::vector<Completed> done;
    std::uint32_t name{};
    {
        const std::scoped_lock lock{stream.mutex};
        done.swap(stream.done);
        name = stream.name;
    }
    if (done.empty()) {
        return;
    }
    std::ranges::sort(done, [](const Completed& a, const Completed& b) {
        return a.begin_ms != b.begin_ms ? a.begin_ms < b.begin_ms
                                        : a.depth < b.depth;
    });
    double busy_ms = 0.0;
    for (const Completed& zone : done) {
        if (zone.depth == 0) {
            busy_ms += zone.duration_ms;
        }
    }
    const auto root = static_cast<std::int32_t>(zones.size());
    zones.push_back(
        ProfileZone{name, -1, done.front().begin_ms - frame_begin_ms, busy_ms});
    std::vector<std::pair<std::int64_t, std::int32_t>> stack{{-1, root}};
    for (const Completed& zone : done) {
        const auto depth = static_cast<std::int64_t>(zone.depth);
        while (stack.size() > 1 && stack.back().first >= depth) {
            stack.pop_back();
        }
        const auto index = static_cast<std::int32_t>(zones.size());
        zones.push_back(ProfileZone{zone.name, stack.back().second,
                                    zone.begin_ms - frame_begin_ms,
                                    zone.duration_ms});
        stack.emplace_back(depth, index);
    }
}

std::vector<ProfileZone> WorkerStreams::collect(double frame_begin_ms) {
    std::vector<ProfileZone> zones;
    const std::scoped_lock lock{mutex_};
    for (const std::unique_ptr<Stream>& stream : streams_) {
        append_stream(zones, *stream, frame_begin_ms);
    }
    return zones;
}

} // namespace voxel
