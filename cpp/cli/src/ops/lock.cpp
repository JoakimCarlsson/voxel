#include "ops/lock.hpp"

#include <charconv>
#include <cstdio>
#include <fstream>
#include <sstream>
#include <string>
#include <system_error>
#include <voxel/project.hpp>

#ifdef _WIN32
#include <fcntl.h>
#include <io.h>
#include <process.h>
#include <share.h>
#include <sys/stat.h>
#include <windows.h>
#else
#include <fcntl.h>
#include <signal.h>
#include <sys/stat.h>
#include <unistd.h>
#endif

namespace voxel::cli {
namespace {

/**
 * @brief Creates a file that must not exist and writes text into it.
 * @param path The file to create.
 * @param text The contents.
 * @return False when the file exists or cannot be written.
 */
[[nodiscard]] bool create_exclusive(const std::filesystem::path& path,
                                    const std::string& text) {
#ifdef _WIN32
    const HANDLE handle =
        CreateFileW(path.c_str(), GENERIC_WRITE, 0, nullptr, CREATE_NEW,
                    FILE_ATTRIBUTE_NORMAL, nullptr);
    if (handle == INVALID_HANDLE_VALUE) {
        return false;
    }
    DWORD written = 0;
    WriteFile(handle, text.data(), static_cast<DWORD>(text.size()), &written,
              nullptr);
    CloseHandle(handle);
    return true;
#else
    const int handle =
        ::open(path.c_str(), O_WRONLY | O_CREAT | O_EXCL, S_IRUSR | S_IWUSR);
    if (handle < 0) {
        return false;
    }
    const ssize_t written = ::write(handle, text.data(), text.size());
    ::close(handle);
    return written == static_cast<ssize_t>(text.size());
#endif
}

/**
 * @brief Reads the process identifier stored in a lock file.
 * @param path The lock file.
 * @return The identifier, or zero when the file is missing or malformed.
 */
[[nodiscard]] std::uint64_t read_owner(const std::filesystem::path& path) {
    std::ifstream stream{path, std::ios::binary};
    if (!stream) {
        return 0;
    }
    std::ostringstream buffer;
    buffer << stream.rdbuf();
    const std::string text = buffer.str();
    std::uint64_t owner = 0;
    const auto result =
        std::from_chars(text.data(), text.data() + text.size(), owner);
    return result.ec == std::errc{} ? owner : 0;
}

} // namespace

std::filesystem::path project_lock_path(const std::filesystem::path& root) {
    return project_state_directory(root) / "voxel.lock";
}

std::uint64_t current_process_id() noexcept {
#ifdef _WIN32
    return static_cast<std::uint64_t>(GetCurrentProcessId());
#else
    return static_cast<std::uint64_t>(::getpid());
#endif
}

bool process_alive(std::uint64_t id) noexcept {
    if (id == 0) {
        return false;
    }
#ifdef _WIN32
    const HANDLE handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE,
                                      static_cast<DWORD>(id));
    if (handle == nullptr) {
        return false;
    }
    DWORD code = 0;
    const bool queried = GetExitCodeProcess(handle, &code) != 0;
    CloseHandle(handle);
    return queried && code == STILL_ACTIVE;
#else
    return ::kill(static_cast<pid_t>(id), 0) == 0 || errno == EPERM;
#endif
}

ProjectLock::~ProjectLock() {
    release();
}

std::optional<Failure> ProjectLock::acquire(const std::filesystem::path& root) {
    ensure_project_state_directory(root);
    path_ = project_lock_path(root);
    const std::string owner = std::to_string(current_process_id());
    for (int attempt = 0; attempt < 2; ++attempt) {
        if (create_exclusive(path_, owner)) {
            held_ = true;
            return std::nullopt;
        }
        const std::uint64_t holder = read_owner(path_);
        if (holder == current_process_id()) {
            held_ = true;
            return std::nullopt;
        }
        if (process_alive(holder)) {
            return Failure{ExitCode::Locked,
                           "project_locked",
                           "Another voxel (process " + std::to_string(holder) +
                               ") is writing to this project",
                           {},
                           {}};
        }
        std::error_code problem;
        std::filesystem::remove(path_, problem);
    }
    return Failure{ExitCode::Locked,
                   "project_locked",
                   "Could not take the project lock at " + path_.string(),
                   {},
                   {}};
}

void ProjectLock::release() {
    if (!held_) {
        return;
    }
    std::error_code problem;
    std::filesystem::remove(path_, problem);
    held_ = false;
}

bool ProjectLock::held() const noexcept {
    return held_;
}

} // namespace voxel::cli
