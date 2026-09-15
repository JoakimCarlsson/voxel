#pragma once

#include <cstdint>
#include <filesystem>
#include <functional>
#include <memory>
#include <string>
#include <string_view>
#include <vector>

namespace voxel {

enum class RawChangeKind : std::uint8_t {
    Created,
    Modified,
    Removed,
    Overflow,
};

struct RawChange {
    std::string relative;
    RawChangeKind kind{RawChangeKind::Modified};
};

using DirWatchFilter = std::function<bool(std::string_view)>;

class DirWatch {
  public:
    DirWatch() = default;
    virtual ~DirWatch() = default;

    DirWatch(const DirWatch&) = delete;
    DirWatch& operator=(const DirWatch&) = delete;
    DirWatch(DirWatch&&) = delete;
    DirWatch& operator=(DirWatch&&) = delete;

    [[nodiscard]] virtual bool active() const noexcept = 0;
    virtual void drain(std::vector<RawChange>& out) = 0;
};

[[nodiscard]] std::unique_ptr<DirWatch>
make_dir_watch(const std::filesystem::path& root, const DirWatchFilter& filter);

} // namespace voxel
