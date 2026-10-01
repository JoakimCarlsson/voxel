#include "assets/change_coalescer.hpp"
#include "platform/dir_watch.hpp"

#include <algorithm>
#include <array>
#include <cctype>
#include <string>
#include <system_error>
#include <utility>
#include <voxel/animation_clip.hpp>
#include <voxel/asset_meta.hpp>
#include <voxel/audio_clip.hpp>
#include <voxel/audio_resource.hpp>
#include <voxel/document_file.hpp>
#include <voxel/particle_effect.hpp>
#include <voxel/project_tree.hpp>

namespace voxel {
namespace {

/**
 * Directory names the project tree never lists or watches.
 */
constexpr std::array<std::string_view, 7> ignored_names{
    "build", ".git", ".voxel-editor", ".vs", ".idea", "out", ".cache"};

/**
 * @brief Lowercases text with the C locale ctype.
 * @param value Text to convert.
 * @return The lowercase text.
 */
[[nodiscard]] std::string lowered(std::string_view value) {
    std::string result;
    result.reserve(value.size());
    for (const char character : value) {
        result.push_back(static_cast<char>(
            std::tolower(static_cast<unsigned char>(character))));
    }
    return result;
}

/**
 * @brief Tests whether a path is a metadata sidecar.
 * @param path Path to test.
 * @return True when the extension is ".meta" in any case.
 */
[[nodiscard]] bool is_meta_path(const std::filesystem::path& path) {
    return lowered(path.extension().string()) == ".meta";
}

/**
 * @brief Computes a path relative to a root with forward slashes.
 * @param root Base directory.
 * @param path Path under the root.
 * @return The relative path, empty when it cannot be computed.
 */
[[nodiscard]] std::string relative_of(const std::filesystem::path& root,
                                      const std::filesystem::path& path) {
    std::error_code failure;
    return std::filesystem::relative(path, root, failure).generic_string();
}

/**
 * @brief Sorts entries by relative path.
 * @param entries Entries to sort in place.
 */
void sort_entries(std::vector<ProjectEntry>& entries) {
    std::ranges::sort(entries,
                      [](const ProjectEntry& a, const ProjectEntry& b) {
                          return a.relative < b.relative;
                      });
}

/**
 * @brief Tests whether a relative path lies strictly inside a folder.
 * @param relative Path to test.
 * @param folder Folder path.
 * @return True when the path is a descendant of the folder.
 */
[[nodiscard]] bool under(std::string_view relative, std::string_view folder) {
    return relative.size() > folder.size() && relative.starts_with(folder) &&
           relative[folder.size()] == '/';
}

} // namespace

EntryKind entry_kind_of(const std::filesystem::path& path) {
    const std::string extension = lowered(path.extension().string());
    if (extension == ".vox") {
        return EntryKind::Vox;
    }
    if (extension == ".scene") {
        return EntryKind::Scene;
    }
    if (extension == ".prefab") {
        return EntryKind::Prefab;
    }
    if (extension == ".ui") {
        return EntryKind::Ui;
    }
    if (extension == animation_clip_extension) {
        return EntryKind::Animation;
    }
    if (extension == audio_resource_extension) {
        return EntryKind::AudioResource;
    }
    if (extension == particle_effect_extension) {
        return EntryKind::Particles;
    }
    if (is_audio_extension(path)) {
        return EntryKind::Audio;
    }
    if (extension == ".cpp" || extension == ".hpp" || extension == ".h" ||
        extension == ".cc" || extension == ".cxx" || extension == ".ixx") {
        return EntryKind::Source;
    }
    if (extension == ".txt" || extension == ".md" || extension == ".json" ||
        extension == ".ini" || extension == ".voxel" || extension == ".cmake" ||
        extension == ".toml" || extension == ".yaml" || extension == ".yml") {
        return EntryKind::Text;
    }
    return EntryKind::Other;
}

bool is_document_entry(EntryKind kind) noexcept {
    return kind == EntryKind::Scene || kind == EntryKind::Prefab ||
           kind == EntryKind::Ui;
}

bool is_placeable_entry(EntryKind kind) noexcept {
    return kind == EntryKind::Vox || kind == EntryKind::Prefab ||
           kind == EntryKind::Ui || kind == EntryKind::Audio ||
           kind == EntryKind::AudioResource || kind == EntryKind::Particles;
}

bool is_editable_entry(EntryKind kind) noexcept {
    return kind == EntryKind::Source || kind == EntryKind::Text;
}

bool is_audio_entry(EntryKind kind) noexcept {
    return kind == EntryKind::Audio || kind == EntryKind::AudioResource;
}

bool is_ignored_directory(std::string_view name) noexcept {
    if (name.starts_with('.')) {
        return true;
    }
    return std::ranges::find(ignored_names, name) != ignored_names.end();
}

bool is_ignored_relative(std::string_view relative) noexcept {
    std::size_t start = 0;
    while (start <= relative.size()) {
        const std::size_t slash = relative.find('/', start);
        const std::size_t stop =
            slash == std::string_view::npos ? relative.size() : slash;
        if (is_ignored_directory(
                std::string_view{relative.data() + start, stop - start})) {
            return true;
        }
        if (slash == std::string_view::npos) {
            break;
        }
        start = slash + 1;
    }
    return false;
}

ProjectResult create_project_folder(const std::filesystem::path& folder) {
    std::error_code failure;
    if (std::filesystem::exists(folder, failure)) {
        return {false, folder.filename().string() + " already exists"};
    }
    std::filesystem::create_directories(folder, failure);
    if (failure) {
        return {false, "Could not create " + folder.string() + ": " +
                           failure.message()};
    }
    return {true, folder.filename().string()};
}

ProjectResult create_document_asset(const std::filesystem::path& path,
                                    DocumentAssetKind kind) {
    std::error_code failure;
    if (std::filesystem::exists(path, failure)) {
        return {false, path.filename().string() + " already exists"};
    }
    try {
        if (kind == DocumentAssetKind::Scene) {
            static_cast<void>(save_scene(SceneAsset{}, path));
        } else if (kind == DocumentAssetKind::Ui) {
            static_cast<void>(save_ui(UiAsset{}, path));
        } else if (kind == DocumentAssetKind::AudioResource) {
            static_cast<void>(save_audio_resource(AudioResourceAsset{}, path));
        } else if (kind == DocumentAssetKind::Animation) {
            AnimationClipAsset clip;
            clip.name = path.stem().string();
            static_cast<void>(save_animation_clip(clip, path));
        } else if (kind == DocumentAssetKind::Particles) {
            static_cast<void>(
                save_particle_effect(ParticleEffectAsset{}, path));
        } else {
            static_cast<void>(save_prefab(PrefabAsset{}, path));
        }
    } catch (const std::exception& problem) {
        return {false, problem.what()};
    }
    return {true, path.filename().string()};
}

ProjectResult remove_project_entry(const std::filesystem::path& path) {
    std::error_code failure;
    if (!std::filesystem::exists(path, failure)) {
        return {false, "no such entry " + path.string()};
    }
    if (std::filesystem::is_directory(path, failure)) {
        std::filesystem::remove_all(path, failure);
        if (failure) {
            return {false, "Could not delete " + path.string() + ": " +
                               failure.message()};
        }
        return {true, path.filename().string()};
    }
    std::filesystem::remove(path, failure);
    if (failure) {
        return {false,
                "Could not delete " + path.string() + ": " + failure.message()};
    }
    std::error_code sidecar;
    std::filesystem::remove(asset_meta_path(path), sidecar);
    return {true, path.filename().string()};
}

/**
 * Holds the project root, the listed files and folders, the directory watch and
 * the change coalescer.
 */
struct ProjectTree::Impl {
    std::filesystem::path root;
    std::vector<ProjectEntry> files;
    std::vector<ProjectEntry> folders;
    std::unique_ptr<DirWatch> watch;
    ChangeCoalescer coalescer;
    std::vector<RawChange> scratch;

    /**
     * @brief Rebuilds the file and folder lists from disk, skipping ignored
     * directories and metadata sidecars.
     */
    void scan();
    /**
     * @brief Applies a coalesced change to the lists and fills in its final
     * kind and entry kind.
     * @param change Change to apply; it becomes Removed when the path no longer
     * exists.
     */
    void apply(TreeChange& change);
    /**
     * @brief Adds a file or folder to the lists unless it is already known or
     * is a sidecar.
     * @param absolute Absolute path.
     * @param relative Path relative to the root.
     */
    void insert(const std::filesystem::path& absolute,
                const std::string& relative);
    /**
     * @brief Removes an entry and everything beneath it from the lists.
     * @param relative Path relative to the root.
     */
    void erase(const std::string& relative);
};

void ProjectTree::Impl::scan() {
    files.clear();
    folders.clear();
    std::error_code failure;
    if (root.empty() || !std::filesystem::is_directory(root, failure)) {
        return;
    }
    std::filesystem::recursive_directory_iterator iterator{
        root, std::filesystem::directory_options::skip_permission_denied,
        failure};
    const std::filesystem::recursive_directory_iterator end;
    for (; iterator != end; iterator.increment(failure)) {
        if (failure) {
            break;
        }
        const std::filesystem::path& path = iterator->path();
        if (iterator->is_directory(failure)) {
            if (is_ignored_directory(path.filename().string())) {
                iterator.disable_recursion_pending();
                continue;
            }
            folders.push_back(
                ProjectEntry{relative_of(root, path), path, EntryKind::Folder});
            continue;
        }
        if (!iterator->is_regular_file(failure) || is_meta_path(path)) {
            continue;
        }
        files.push_back(
            ProjectEntry{relative_of(root, path), path, entry_kind_of(path)});
    }
    sort_entries(files);
    sort_entries(folders);
}

void ProjectTree::Impl::insert(const std::filesystem::path& absolute,
                               const std::string& relative) {
    std::error_code failure;
    if (std::filesystem::is_directory(absolute, failure)) {
        if (std::ranges::find(folders, relative, &ProjectEntry::relative) !=
            folders.end()) {
            return;
        }
        folders.push_back(ProjectEntry{relative, absolute, EntryKind::Folder});
        sort_entries(folders);
        return;
    }
    if (is_meta_path(absolute) ||
        std::ranges::find(files, relative, &ProjectEntry::relative) !=
            files.end()) {
        return;
    }
    files.push_back(ProjectEntry{relative, absolute, entry_kind_of(absolute)});
    sort_entries(files);
}

void ProjectTree::Impl::erase(const std::string& relative) {
    const auto gone = [&relative](const ProjectEntry& entry) {
        return entry.relative == relative || under(entry.relative, relative);
    };
    static_cast<void>(std::erase_if(files, gone));
    static_cast<void>(std::erase_if(folders, gone));
}

void ProjectTree::Impl::apply(TreeChange& change) {
    const std::filesystem::path absolute =
        root / std::filesystem::path{change.relative};
    std::error_code failure;
    const bool present = std::filesystem::exists(absolute, failure);
    if (change.kind == TreeChangeKind::Removed || !present) {
        change.kind = TreeChangeKind::Removed;
        const auto found =
            std::ranges::find(files, change.relative, &ProjectEntry::relative);
        change.entry_kind =
            found != files.end() ? found->kind : entry_kind_of(absolute);
        erase(change.relative);
        return;
    }
    if (change.kind == TreeChangeKind::Created) {
        insert(absolute, change.relative);
    }
    change.entry_kind = std::filesystem::is_directory(absolute, failure)
                            ? EntryKind::Folder
                            : entry_kind_of(absolute);
}

ProjectTree::ProjectTree() : impl_{std::make_unique<Impl>()} {}

ProjectTree::~ProjectTree() = default;

ProjectTree::ProjectTree(ProjectTree&&) noexcept = default;

ProjectTree& ProjectTree::operator=(ProjectTree&&) noexcept = default;

void ProjectTree::set_root(std::filesystem::path root) {
    if (!impl_->root.empty() && impl_->root == root) {
        return;
    }
    impl_->watch.reset();
    impl_->coalescer.clear();
    impl_->scratch.clear();
    impl_->root = std::move(root);
    impl_->scan();
    if (impl_->root.empty()) {
        return;
    }
    impl_->watch = make_dir_watch(impl_->root, [](std::string_view relative) {
        return !is_ignored_relative(relative);
    });
}

const std::filesystem::path& ProjectTree::root() const noexcept {
    return impl_->root;
}

void ProjectTree::rescan() {
    impl_->scan();
}

std::vector<TreeChange> ProjectTree::take_changes() {
    if (impl_->watch == nullptr) {
        return {};
    }
    if (!impl_->watch->active()) {
        impl_->watch.reset();
        impl_->coalescer.clear();
        impl_->scan();
        return {TreeChange{TreeChangeKind::Rescanned, {}, EntryKind::Other}};
    }
    impl_->scratch.clear();
    impl_->watch->drain(impl_->scratch);
    const ChangeCoalescer::Clock::time_point now =
        ChangeCoalescer::Clock::now();
    for (const RawChange& change : impl_->scratch) {
        impl_->coalescer.push(change, now);
    }
    std::vector<TreeChange> ready = impl_->coalescer.take_ready(now);
    for (TreeChange& change : ready) {
        if (change.kind == TreeChangeKind::Rescanned) {
            impl_->scan();
            return {
                TreeChange{TreeChangeKind::Rescanned, {}, EntryKind::Other}};
        }
        impl_->apply(change);
    }
    return ready;
}

std::span<const ProjectEntry> ProjectTree::files() const noexcept {
    return impl_->files;
}

std::span<const ProjectEntry> ProjectTree::folders() const noexcept {
    return impl_->folders;
}

bool ProjectTree::watching() const noexcept {
    return impl_->watch != nullptr && impl_->watch->active();
}

} // namespace voxel
