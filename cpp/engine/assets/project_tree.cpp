#include "assets/project_bridge.hpp"

#include <string>
#include <system_error>
#include <utility>
#include <voxel/project_tree.hpp>

namespace voxel {
namespace {

/**
 * @brief Reads an entry kind from an answer.
 * @param in Answer being read.
 * @return The kind.
 */
[[nodiscard]] EntryKind get_entry_kind(ByteReader& in) {
    return static_cast<EntryKind>(in.u8());
}

/**
 * @brief Runs an operation whose answer is a flag, treating a refusal as false.
 * @param op Operation to run.
 * @param text Text the operation takes.
 * @return The flag.
 */
[[nodiscard]] bool flag_of(ProjectOp op, std::string_view text) noexcept {
    try {
        ByteWriter request;
        request.string(text);
        const std::vector<std::uint8_t> answer = project_call(op, request);
        ByteReader reader{answer};
        return reader.boolean();
    } catch (const std::exception&) {
        return false;
    }
}

/**
 * @brief Reads one list of tree entries from an answer.
 * @param in Answer being read.
 * @param root Project root the relative paths belong to.
 * @return The entries.
 */
[[nodiscard]] std::vector<ProjectEntry>
get_entries(ByteReader& in, const std::filesystem::path& root) {
    const std::size_t count = in.count();
    std::vector<ProjectEntry> entries;
    entries.reserve(count);
    for (std::size_t index = 0; index < count; ++index) {
        ProjectEntry entry;
        entry.relative = in.string();
        entry.absolute = root / path_from_text(entry.relative);
        entry.kind = get_entry_kind(in);
        entries.push_back(std::move(entry));
    }
    return entries;
}

} // namespace

EntryKind entry_kind_of(const std::filesystem::path& path) {
    ByteWriter request;
    request.string(path_text(path));
    const std::vector<std::uint8_t> answer =
        project_call(ProjectOp::EntryKind, request);
    ByteReader reader{answer};
    return get_entry_kind(reader);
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
    return flag_of(ProjectOp::IgnoredDirectory, name);
}

bool is_ignored_relative(std::string_view relative) noexcept {
    return flag_of(ProjectOp::IgnoredRelative, relative);
}

ProjectResult create_project_folder(const std::filesystem::path& folder) {
    ByteWriter request;
    request.string(path_text(folder));
    return project_outcome(ProjectOp::CreateFolder, request);
}

ProjectResult create_document_asset(const std::filesystem::path& path,
                                    DocumentAssetKind kind) {
    ByteWriter request;
    request.string(path_text(path));
    request.u8(static_cast<std::uint8_t>(kind));
    return project_outcome(ProjectOp::CreateDocument, request);
}

ProjectResult remove_project_entry(const std::filesystem::path& path) {
    ByteWriter request;
    request.string(path_text(path));
    return project_outcome(ProjectOp::RemoveEntry, request);
}

/**
 * Holds the Rust tree's token and a read copy of its listing.
 */
struct ProjectTree::Impl {
    std::uint64_t token{voxel_project_tree_create()};
    std::filesystem::path root;
    std::vector<ProjectEntry> files;
    std::vector<ProjectEntry> folders;

    Impl() = default;
    /** @brief Drops the Rust tree and with it the directory watch. */
    ~Impl() {
        voxel_project_tree_close(token);
    }
    Impl(const Impl&) = delete;
    Impl& operator=(const Impl&) = delete;
    Impl(Impl&&) = delete;
    Impl& operator=(Impl&&) = delete;

    /**
     * @brief Runs an operation on the Rust tree.
     * @param op Operation to run.
     * @param request Request bytes.
     * @return The answer bytes.
     */
    [[nodiscard]] std::vector<std::uint8_t>
    call(ProjectOp op, const ByteWriter& request) const {
        return project_call(op, token, request);
    }

    /** @brief Copies the Rust tree's listing into the read copy. */
    void refresh() {
        const std::vector<std::uint8_t> answer =
            call(ProjectOp::TreeListing, ByteWriter{});
        ByteReader reader{answer};
        files = get_entries(reader, root);
        folders = get_entries(reader, root);
    }
};

ProjectTree::ProjectTree() : impl_{std::make_unique<Impl>()} {}

ProjectTree::~ProjectTree() = default;

ProjectTree::ProjectTree(ProjectTree&&) noexcept = default;

ProjectTree& ProjectTree::operator=(ProjectTree&&) noexcept = default;

void ProjectTree::set_root(std::filesystem::path root) {
    if (!impl_->root.empty() && impl_->root == root) {
        return;
    }
    ByteWriter request;
    request.string(path_text(root));
    static_cast<void>(impl_->call(ProjectOp::TreeSetRoot, request));
    impl_->root = std::move(root);
    impl_->refresh();
}

const std::filesystem::path& ProjectTree::root() const noexcept {
    return impl_->root;
}

void ProjectTree::rescan() {
    static_cast<void>(impl_->call(ProjectOp::TreeRescan, ByteWriter{}));
    impl_->refresh();
}

std::vector<TreeChange> ProjectTree::take_changes() {
    const std::vector<std::uint8_t> answer =
        impl_->call(ProjectOp::TreeChanges, ByteWriter{});
    ByteReader reader{answer};
    const std::size_t count = reader.count();
    std::vector<TreeChange> changes;
    changes.reserve(count);
    for (std::size_t index = 0; index < count; ++index) {
        TreeChange change;
        change.kind = static_cast<TreeChangeKind>(reader.u8());
        change.relative = reader.string();
        change.entry_kind = get_entry_kind(reader);
        changes.push_back(std::move(change));
    }
    if (!changes.empty()) {
        impl_->refresh();
    }
    return changes;
}

std::span<const ProjectEntry> ProjectTree::files() const noexcept {
    return impl_->files;
}

std::span<const ProjectEntry> ProjectTree::folders() const noexcept {
    return impl_->folders;
}

bool ProjectTree::watching() const noexcept {
    try {
        const std::vector<std::uint8_t> answer =
            impl_->call(ProjectOp::TreeWatching, ByteWriter{});
        ByteReader reader{answer};
        return reader.boolean();
    } catch (const std::exception&) {
        return false;
    }
}

} // namespace voxel
