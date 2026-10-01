#include "platform/dir_watch.hpp"

#include <algorithm>
#include <array>
#include <atomic>
#include <cstddef>
#include <exception>
#include <mutex>
#include <thread>
#include <utility>

#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>

namespace voxel {
namespace {

constexpr std::size_t watch_buffer_words = std::size_t{16} * 1024;
constexpr std::size_t max_pending_changes = 4096;
constexpr DWORD watch_wait_timeout = 2000;
constexpr DWORD notify_filter = FILE_NOTIFY_CHANGE_FILE_NAME |
                                FILE_NOTIFY_CHANGE_DIR_NAME |
                                FILE_NOTIFY_CHANGE_LAST_WRITE;

/** @brief Maps a Win32 file action to a change kind; renames become created or
 * removed. */
[[nodiscard]] RawChangeKind kind_of(DWORD action) noexcept {
    switch (action) {
    case FILE_ACTION_ADDED:
    case FILE_ACTION_RENAMED_NEW_NAME:
        return RawChangeKind::Created;
    case FILE_ACTION_REMOVED:
    case FILE_ACTION_RENAMED_OLD_NAME:
        return RawChangeKind::Removed;
    default:
        break;
    }
    return RawChangeKind::Modified;
}

/** @brief Converts a UTF-16 notification name to a UTF-8 path with forward
 * slashes. */
[[nodiscard]] std::string relative_of(const wchar_t* name, DWORD bytes) {
    const int characters = static_cast<int>(bytes / sizeof(wchar_t));
    if (characters <= 0) {
        return {};
    }
    const int needed = WideCharToMultiByte(CP_UTF8, 0, name, characters,
                                           nullptr, 0, nullptr, nullptr);
    if (needed <= 0) {
        return {};
    }
    std::string value(static_cast<std::size_t>(needed), '\0');
    static_cast<void>(WideCharToMultiByte(
        CP_UTF8, 0, name, characters, value.data(), needed, nullptr, nullptr));
    std::ranges::replace(value, '\\', '/');
    return value;
}

/** DirWatch backed by ReadDirectoryChangesW and a worker thread. */
class DirWatchWin32 final : public DirWatch {
  public:
    /**
     * @brief Opens the directory and starts the worker thread.
     * Leaves the watcher inactive if the directory or events cannot be opened.
     */
    DirWatchWin32(const std::filesystem::path& root,
                  const DirWatchFilter& filter)
        : filter_{filter}, root_{root} {
        directory_ = CreateFileW(
            root.wstring().c_str(), FILE_LIST_DIRECTORY,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, nullptr,
            OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED,
            nullptr);
        if (directory_ == INVALID_HANDLE_VALUE) {
            return;
        }
        ready_ = CreateEventW(nullptr, TRUE, FALSE, nullptr);
        stop_ = CreateEventW(nullptr, TRUE, FALSE, nullptr);
        if (ready_ == nullptr || stop_ == nullptr) {
            close();
            return;
        }
        buffer_.resize(watch_buffer_words);
        parse_.resize(watch_buffer_words);
        active_.store(true, std::memory_order_relaxed);
        worker_ = std::thread{[this]() { run_guarded(); }};
    }

    /** @brief Stops the worker thread and closes all handles. */
    ~DirWatchWin32() override {
        if (stop_ != nullptr) {
            static_cast<void>(SetEvent(stop_));
        }
        if (worker_.joinable()) {
            worker_.join();
        }
        close();
    }

    /** @brief Reports whether the worker is still running. */
    [[nodiscard]] bool active() const noexcept override {
        return active_.load(std::memory_order_relaxed);
    }

    /** @brief Moves queued changes to out; after a loss emits a single Overflow
     * change instead. */
    void drain(std::vector<RawChange>& out) override {
        if (lost_.exchange(false, std::memory_order_relaxed)) {
            const std::lock_guard<std::mutex> lock{mutex_};
            pending_.clear();
            out.push_back(RawChange{{}, RawChangeKind::Overflow});
            return;
        }
        const std::lock_guard<std::mutex> lock{mutex_};
        for (RawChange& change : pending_) {
            out.push_back(std::move(change));
        }
        pending_.clear();
    }

  private:
    /** @brief Runs the worker loop, flagging a loss if it throws, and marks the
     * watcher inactive afterwards. */
    void run_guarded() noexcept {
        try {
            run();
        } catch (const std::exception&) {
            lost_.store(true, std::memory_order_relaxed);
        }
        active_.store(false, std::memory_order_relaxed);
    }

    /** @brief Closes the directory and event handles. */
    void close() noexcept {
        if (directory_ != INVALID_HANDLE_VALUE) {
            static_cast<void>(CloseHandle(directory_));
            directory_ = INVALID_HANDLE_VALUE;
        }
        if (ready_ != nullptr) {
            static_cast<void>(CloseHandle(ready_));
            ready_ = nullptr;
        }
        if (stop_ != nullptr) {
            static_cast<void>(CloseHandle(stop_));
            stop_ = nullptr;
        }
    }

    /** @brief Appends a parsed batch to the pending queue, flagging a loss if
     * the queue would overflow. */
    void publish(std::vector<RawChange>& batch) {
        const std::lock_guard<std::mutex> lock{mutex_};
        if (pending_.size() + batch.size() > max_pending_changes) {
            pending_.clear();
            batch.clear();
            lost_.store(true, std::memory_order_relaxed);
            return;
        }
        for (RawChange& change : batch) {
            pending_.push_back(std::move(change));
        }
        batch.clear();
    }

    /** @brief Flags that changes were lost. */
    void report_overflow() noexcept {
        lost_.store(true, std::memory_order_relaxed);
    }

    /**
     * @brief Starts an asynchronous directory read.
     * @return True if the read was queued.
     */
    [[nodiscard]] bool arm(OVERLAPPED& overlapped) noexcept {
        static_cast<void>(ResetEvent(ready_));
        overlapped = OVERLAPPED{};
        overlapped.hEvent = ready_;
        return ReadDirectoryChangesW(
                   directory_, buffer_.data(),
                   static_cast<DWORD>(buffer_.size() * sizeof(DWORD)), TRUE,
                   notify_filter, nullptr, &overlapped, nullptr) != FALSE;
    }

    /**
     * @brief Decodes notification records from the parse buffer into a batch.
     * @param produced Number of valid bytes in the buffer.
     * @param batch Receives the changes accepted by the filter.
     */
    void parse_batch(DWORD produced, std::vector<RawChange>& batch) {
        const auto* cursor = reinterpret_cast<const std::byte*>(parse_.data());
        DWORD consumed = 0;
        while (consumed + sizeof(FILE_NOTIFY_INFORMATION) <= produced) {
            const auto* info =
                reinterpret_cast<const FILE_NOTIFY_INFORMATION*>(cursor);
            std::string relative = relative_of(
                reinterpret_cast<const wchar_t*>(
                    cursor + offsetof(FILE_NOTIFY_INFORMATION, FileName)),
                info->FileNameLength);
            if (!relative.empty() && (!filter_ || filter_(relative))) {
                batch.push_back(
                    RawChange{std::move(relative), kind_of(info->Action)});
            }
            if (info->NextEntryOffset == 0) {
                return;
            }
            consumed += info->NextEntryOffset;
            cursor += info->NextEntryOffset;
        }
    }

    /** @brief Reports whether the watched root still exists as a directory. */
    [[nodiscard]] bool root_present() const {
        std::error_code failure;
        return std::filesystem::is_directory(root_, failure);
    }

    /** @brief Worker loop: waits for notifications or stop, and publishes
     * parsed batches. */
    void run() {
        OVERLAPPED overlapped{};
        if (!arm(overlapped)) {
            return;
        }
        std::vector<RawChange> batch;
        const std::array<HANDLE, 2> handles{ready_, stop_};
        while (true) {
            const DWORD signalled = WaitForMultipleObjects(
                static_cast<DWORD>(handles.size()), handles.data(), FALSE,
                watch_wait_timeout);
            if (signalled == WAIT_OBJECT_0 + 1) {
                break;
            }
            if (signalled == WAIT_TIMEOUT) {
                if (!root_present()) {
                    report_overflow();
                    break;
                }
                continue;
            }
            if (signalled != WAIT_OBJECT_0) {
                break;
            }
            DWORD produced = 0;
            if (GetOverlappedResult(directory_, &overlapped, &produced,
                                    FALSE) == 0) {
                if (GetLastError() != ERROR_NOTIFY_ENUM_DIR) {
                    break;
                }
                report_overflow();
                if (!arm(overlapped)) {
                    break;
                }
                continue;
            }
            parse_.swap(buffer_);
            const DWORD copied = produced;
            if (!arm(overlapped)) {
                break;
            }
            if (copied == 0) {
                report_overflow();
                continue;
            }
            parse_batch(copied, batch);
            publish(batch);
        }
        static_cast<void>(CancelIoEx(directory_, &overlapped));
        DWORD discarded = 0;
        static_cast<void>(
            GetOverlappedResult(directory_, &overlapped, &discarded, TRUE));
    }

    DirWatchFilter filter_;
    std::filesystem::path root_;
    HANDLE directory_{INVALID_HANDLE_VALUE};
    HANDLE ready_{};
    HANDLE stop_{};
    std::vector<DWORD> buffer_;
    std::vector<DWORD> parse_;
    std::thread worker_;
    std::mutex mutex_;
    std::vector<RawChange> pending_;
    std::atomic<bool> active_{false};
    std::atomic<bool> lost_{false};
};

} // namespace

std::unique_ptr<DirWatch> make_dir_watch(const std::filesystem::path& root,
                                         const DirWatchFilter& filter) {
    std::error_code failure;
    if (root.empty() || !std::filesystem::is_directory(root, failure)) {
        return nullptr;
    }
    auto watch = std::make_unique<DirWatchWin32>(root, filter);
    if (!watch->active()) {
        return nullptr;
    }
    return watch;
}

} // namespace voxel
