#include "platform/dir_watch.hpp"
#include "platform/rust/platform_bridge.hpp"

#include <array>
#include <cstring>
#include <string>
#include <utility>

namespace voxel {
namespace {

constexpr std::size_t message_capacity = 256;
constexpr std::size_t record_capacity = std::size_t{64} * 1024;
constexpr std::uint32_t overflow_code = 3;

/**
 * @brief Maps a change code from the bridge to a change kind.
 * @param code Bridge code: 0 created, 1 modified, 2 removed, 3 overflow.
 * @return The change kind.
 */
[[nodiscard]] RawChangeKind kind_of(std::uint32_t code) noexcept {
    switch (code) {
    case 0:
        return RawChangeKind::Created;
    case 2:
        return RawChangeKind::Removed;
    case overflow_code:
        return RawChangeKind::Overflow;
    default:
        break;
    }
    return RawChangeKind::Modified;
}

/** DirWatch backed by the Rust platform crate. */
class DirWatchRust final : public DirWatch {
  public:
    /**
     * @brief Starts the watch.
     * @param root Directory to watch.
     * @param filter Selects which relative paths are reported.
     */
    DirWatchRust(const std::filesystem::path& root, DirWatchFilter filter)
        : filter_{std::move(filter)} {
        const std::u8string text = root.u8string();
        std::string storage(message_capacity, '\0');
        VoxelPlatformBuffer message{
            reinterpret_cast<std::uint8_t*>(storage.data()), storage.size(), 0};
        token_ = voxel_dir_watch_start(
            reinterpret_cast<const std::uint8_t*>(text.data()), text.size(),
            &DirWatchRust::accepts, this, &message);
    }

    /** @brief Stops the watch. */
    ~DirWatchRust() override {
        if (token_ != 0) {
            voxel_dir_watch_close(token_);
        }
    }

    /** @brief Reports whether the watch was started and still delivers. */
    [[nodiscard]] bool active() const noexcept override {
        return token_ != 0 && voxel_dir_watch_active(token_) != 0;
    }

    /** @brief Moves queued changes to out. */
    void drain(std::vector<RawChange>& out) override {
        if (token_ == 0) {
            return;
        }
        std::vector<std::uint8_t> storage(record_capacity);
        while (true) {
            VoxelPlatformBuffer records{storage.data(), storage.size(), 0};
            voxel_dir_watch_drain(token_, &records);
            if (records.length == 0) {
                return;
            }
            append(storage.data(), records.length, out);
        }
    }

  private:
    /**
     * @brief Filter entry that runs on the watcher thread.
     * @param user The owning DirWatchRust.
     * @param path Relative path bytes.
     * @param length Size of the path.
     * @return Nonzero when the path is of interest.
     */
    static std::uint32_t accepts(void* user, const std::uint8_t* path,
                                 std::size_t length) {
        const auto* self = static_cast<const DirWatchRust*>(user);
        if (!self->filter_) {
            return 1;
        }
        return self->filter_(std::string_view{
                   reinterpret_cast<const char*>(path), length})
                   ? 1U
                   : 0U;
    }

    /**
     * @brief Decodes drained records and appends them to out.
     * @param data First record.
     * @param length Bytes of records.
     * @param out Receives the changes.
     */
    static void append(const std::uint8_t* data, std::size_t length,
                       std::vector<RawChange>& out) {
        constexpr std::size_t header = 2 * sizeof(std::uint32_t);
        std::size_t offset = 0;
        while (offset + header <= length) {
            std::uint32_t code = 0;
            std::uint32_t size = 0;
            std::memcpy(&code, data + offset, sizeof(code));
            std::memcpy(&size, data + offset + sizeof(code), sizeof(size));
            offset += header;
            if (offset + size > length) {
                return;
            }
            out.push_back(RawChange{
                std::string{reinterpret_cast<const char*>(data + offset), size},
                kind_of(code)});
            offset += size;
        }
    }

    DirWatchFilter filter_;
    std::uint64_t token_{};
};

} // namespace

std::unique_ptr<DirWatch> make_dir_watch(const std::filesystem::path& root,
                                         const DirWatchFilter& filter) {
    auto watch = std::make_unique<DirWatchRust>(root, filter);
    if (!watch->active()) {
        return nullptr;
    }
    return watch;
}

} // namespace voxel
