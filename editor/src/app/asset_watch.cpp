#include "app/asset_watch.hpp"

#include <algorithm>
#include <system_error>
#include <utility>

namespace voxel::editor {
namespace {

[[nodiscard]] std::string lowered_extension(const std::filesystem::path& path) {
    std::string extension = path.extension().string();
    std::ranges::transform(extension, extension.begin(), [](char value) {
        return static_cast<char>(
            std::tolower(static_cast<unsigned char>(value)));
    });
    return extension;
}

} // namespace

void AssetWatch::set_root(std::filesystem::path root) {
    root_ = std::move(root);
    entries_.clear();
}

const std::filesystem::path& AssetWatch::root() const noexcept {
    return root_;
}

std::vector<AssetEntry> AssetWatch::collect() const {
    std::vector<AssetEntry> found;
    if (root_.empty()) {
        return found;
    }
    std::error_code failure;
    if (!std::filesystem::is_directory(root_, failure)) {
        return found;
    }
    std::filesystem::recursive_directory_iterator iterator{
        root_, std::filesystem::directory_options::skip_permission_denied,
        failure};
    const std::filesystem::recursive_directory_iterator end;
    for (; iterator != end; iterator.increment(failure)) {
        if (failure) {
            break;
        }
        if (!iterator->is_regular_file(failure)) {
            continue;
        }
        const std::string extension = lowered_extension(iterator->path());
        if (extension != ".vox" && extension != ".prefab" &&
            extension != ".scene") {
            continue;
        }
        AssetEntry entry;
        entry.absolute = iterator->path();
        entry.relative =
            std::filesystem::relative(iterator->path(), root_, failure)
                .generic_string();
        entry.modified =
            std::filesystem::last_write_time(iterator->path(), failure);
        entry.kind = extension == ".vox"     ? AssetKind::Vox
                     : extension == ".scene" ? AssetKind::Scene
                                             : AssetKind::Prefab;
        found.push_back(std::move(entry));
    }
    std::ranges::sort(found, [](const AssetEntry& a, const AssetEntry& b) {
        return a.relative < b.relative;
    });
    return found;
}

void AssetWatch::scan() {
    entries_ = collect();
}

std::vector<std::string> AssetWatch::poll_changes() {
    std::vector<AssetEntry> found = collect();
    std::vector<std::string> changed;
    for (const AssetEntry& entry : found) {
        const auto previous =
            std::ranges::find(entries_, entry.relative, &AssetEntry::relative);
        if (previous == entries_.end() ||
            previous->modified != entry.modified) {
            changed.push_back(entry.relative);
        }
    }
    for (const AssetEntry& entry : entries_) {
        const auto still =
            std::ranges::find(found, entry.relative, &AssetEntry::relative);
        if (still == found.end()) {
            changed.push_back(entry.relative);
        }
    }
    entries_ = std::move(found);
    return changed;
}

const std::vector<AssetEntry>& AssetWatch::entries() const noexcept {
    return entries_;
}

} // namespace voxel::editor
