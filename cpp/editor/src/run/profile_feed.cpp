#include "run/profile_feed.hpp"

#include <exception>
#include <fstream>
#include <iterator>
#include <stdexcept>
#include <system_error>

namespace voxel::editor {
namespace {

/**
 * @brief Reads a file from a byte offset to its end.
 * @param path File to read.
 * @param offset First byte to read.
 * @throws std::runtime_error when the file cannot be opened.
 */
[[nodiscard]] std::string read_from(const std::filesystem::path& path,
                                    std::uintmax_t offset) {
    std::ifstream file{path, std::ios::binary};
    if (!file) {
        throw std::runtime_error{"could not open " + path.string()};
    }
    file.seekg(static_cast<std::streamoff>(offset));
    std::string bytes{std::istreambuf_iterator<char>{file},
                      std::istreambuf_iterator<char>{}};
    return bytes;
}

} // namespace

ProfileFeed::ProfileFeed()
    : reader_{std::make_unique<ProfileCaptureReader>(live_frame_limit)} {}

void ProfileFeed::follow(const std::filesystem::path& path) {
    std::error_code failure;
    std::filesystem::remove(path, failure);
    reader_ = std::make_unique<ProfileCaptureReader>(live_frame_limit);
    load_error_.clear();
    path_ = path;
    offset_ = 0;
    following_ = true;
    ++revision_;
}

void ProfileFeed::load(const std::filesystem::path& path) {
    following_ = false;
    path_ = path;
    offset_ = 0;
    load_error_.clear();
    reader_ = std::make_unique<ProfileCaptureReader>(0);
    try {
        reader_->feed(read_from(path, 0));
    } catch (const std::exception& problem) {
        load_error_ = problem.what();
    }
    if (load_error_.empty() && !reader_->has_header()) {
        load_error_ = path.string() + " is not a voxel profile capture";
    }
    ++revision_;
}

void ProfileFeed::stop_following() noexcept {
    following_ = false;
}

void ProfileFeed::clear() {
    reader_ = std::make_unique<ProfileCaptureReader>(
        following_ ? live_frame_limit : 0);
    load_error_.clear();
    if (!following_) {
        path_.clear();
    }
    ++revision_;
}

void ProfileFeed::poll() {
    if (following_) {
        read_appended();
    }
}

void ProfileFeed::read_appended() {
    if (path_.empty()) {
        return;
    }
    std::error_code failure;
    const std::uintmax_t size = std::filesystem::file_size(path_, failure);
    if (failure) {
        return;
    }
    if (size < offset_) {
        reader_ = std::make_unique<ProfileCaptureReader>(live_frame_limit);
        offset_ = 0;
    }
    if (size == offset_) {
        return;
    }
    std::string bytes;
    try {
        bytes = read_from(path_, offset_);
    } catch (const std::exception&) {
        return;
    }
    offset_ += bytes.size();
    const std::size_t before = reader_->capture().frames.size();
    const std::uint64_t last_index =
        before == 0 ? 0 : reader_->capture().frames.back().index;
    reader_->feed(bytes);
    const ProfileCapture& capture = reader_->capture();
    if (capture.frames.size() != before ||
        (!capture.frames.empty() &&
         capture.frames.back().index != last_index)) {
        ++revision_;
    }
}

const ProfileCapture& ProfileFeed::capture() const noexcept {
    return reader_->capture();
}

const std::string& ProfileFeed::error() const noexcept {
    return load_error_.empty() ? reader_->error() : load_error_;
}

} // namespace voxel::editor
