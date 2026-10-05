#pragma once

#include <cstdint>
#include <filesystem>
#include <functional>
#include <memory>
#include <string>
#include <string_view>
#include <vector>

namespace voxel {

/** What happened to a watched path. Overflow means events were lost. */
enum class RawChangeKind : std::uint8_t {
    Created,
    Modified,
    Removed,
    Overflow,
};

/** One unfiltered file system change, relative to the watched root. */
struct RawChange {
    std::string relative;
    RawChangeKind kind{RawChangeKind::Modified};
};

/** Predicate over a relative path; returns true if the path is of interest. */
using DirWatchFilter = std::function<bool(std::string_view)>;

/** Recursive directory watcher that queues changes until drained. */
class DirWatch {
  public:
    /** @brief Constructs an inactive watcher base. */
    DirWatch() = default;
    /** @brief Destroys the watcher. */
    virtual ~DirWatch() = default;

    DirWatch(const DirWatch&) = delete;
    DirWatch& operator=(const DirWatch&) = delete;
    DirWatch(DirWatch&&) = delete;
    DirWatch& operator=(DirWatch&&) = delete;

    /** @brief Reports whether the watcher is running and delivering changes. */
    [[nodiscard]] virtual bool active() const noexcept = 0;
    /**
     * @brief Moves all queued changes into a vector.
     * @param out Receives the changes, appended in arrival order.
     */
    virtual void drain(std::vector<RawChange>& out) = 0;
};

/**
 * @brief Starts watching a directory tree.
 * @param root Directory to watch recursively.
 * @param filter Selects which relative paths are reported.
 * @return The watcher, or nullptr where the platform has no backend or the
 * watch could not be started.
 */
[[nodiscard]] std::unique_ptr<DirWatch>
make_dir_watch(const std::filesystem::path& root, const DirWatchFilter& filter);

} // namespace voxel
