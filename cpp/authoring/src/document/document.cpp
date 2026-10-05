#include "document/document.hpp"

#include <algorithm>
#include <utility>

namespace voxel::authoring {

std::string_view document_extension(DocumentKind kind) noexcept {
    switch (kind) {
    case DocumentKind::Scene:
        return ".scene";
    case DocumentKind::Prefab:
        return ".prefab";
    case DocumentKind::Ui:
        return ".ui";
    }
    return ".scene";
}

std::string_view document_label(DocumentKind kind) noexcept {
    switch (kind) {
    case DocumentKind::Scene:
        return "Scene";
    case DocumentKind::Prefab:
        return "Prefab";
    case DocumentKind::Ui:
        return "Interface";
    }
    return "Scene";
}

DocumentKind document_kind_of(const std::filesystem::path& path) noexcept {
    const std::string extension = path.extension().string();
    if (extension == ".prefab") {
        return DocumentKind::Prefab;
    }
    if (extension == ".ui") {
        return DocumentKind::Ui;
    }
    return DocumentKind::Scene;
}

Document::Document(DocumentKind kind, std::filesystem::path path,
                   DocumentState state, Guid asset)
    : kind_{kind}, state_{std::move(state)}, asset_{asset},
      path_{std::move(path)} {}

Document Document::scene(std::filesystem::path path, SceneAsset asset) {
    return Document{DocumentKind::Scene, std::move(path),
                    DocumentState{std::move(asset.content), asset.settings},
                    asset.id};
}

Document Document::prefab(std::filesystem::path path, PrefabAsset asset) {
    return Document{DocumentKind::Prefab, std::move(path),
                    DocumentState{std::move(asset.content), SceneSettings{}},
                    asset.id};
}

Document Document::ui(std::filesystem::path path, UiAsset asset) {
    return Document{DocumentKind::Ui, std::move(path),
                    DocumentState{std::move(asset.content), SceneSettings{}},
                    asset.id};
}

DocumentKind Document::kind() const noexcept {
    return kind_;
}

const EntityDocument& Document::content() const noexcept {
    return state_.content;
}

const SceneSettings& Document::settings() const noexcept {
    return state_.settings;
}

const DocumentState& Document::state() const noexcept {
    return state_;
}

Guid Document::asset() const noexcept {
    return asset_;
}

void Document::set_asset(Guid asset) noexcept {
    asset_ = asset;
}

SceneAsset Document::as_scene() const {
    return SceneAsset{asset_, state_.content, state_.settings};
}

PrefabAsset Document::as_prefab() const {
    return PrefabAsset{asset_, state_.content};
}

UiAsset Document::as_ui() const {
    return UiAsset{asset_, state_.content};
}

std::string Document::text() const {
    switch (kind_) {
    case DocumentKind::Prefab:
        return write_prefab_text(as_prefab());
    case DocumentKind::Ui:
        return write_ui_text(as_ui());
    case DocumentKind::Scene:
        break;
    }
    return write_scene_text(as_scene());
}

const std::filesystem::path& Document::path() const noexcept {
    return path_;
}

void Document::set_path(std::filesystem::path path) {
    path_ = std::move(path);
}

std::string Document::title() const {
    if (path_.empty()) {
        return kind_ == DocumentKind::Scene ? "Untitled Scene"
                                            : "Untitled Prefab";
    }
    return path_.filename().string();
}

std::string Document::tab_label() const {
    return modified() ? title() + " *" : title();
}

bool Document::modified() const noexcept {
    return !history_.saved();
}

History& Document::history() noexcept {
    return history_;
}

const History& Document::history() const noexcept {
    return history_;
}

Selection& Document::selection() noexcept {
    return selection_;
}

const Selection& Document::selection() const noexcept {
    return selection_;
}

void Document::apply(std::unique_ptr<Command> command) {
    after(history_.push(state_, std::move(command)));
}

void Document::undo() {
    after(history_.undo(state_));
}

void Document::redo() {
    after(history_.redo(state_));
}

void Document::preview_entity(Guid id, const EntityRecord& value) {
    EntityRecord* record = find_entity(state_.content, id);
    if (record == nullptr) {
        return;
    }
    *record = value;
    note_change(DocumentChange::Node);
    focus_ = id;
}

void Document::preview_instance(Guid id, const PrefabInstanceRecord& value) {
    PrefabInstanceRecord* record = find_instance(state_.content, id);
    if (record == nullptr) {
        return;
    }
    *record = value;
    note_change(DocumentChange::Node);
    focus_ = id;
}

DocumentChange Document::take_change() noexcept {
    return std::exchange(pending_, DocumentChange::None);
}

Guid Document::take_focus() noexcept {
    return std::exchange(focus_, Guid{});
}

void Document::note_change(DocumentChange change) noexcept {
    if (change == DocumentChange::Structure ||
        pending_ == DocumentChange::None) {
        pending_ = std::max(pending_, change);
    }
}

void Document::mark_saved() {
    history_.mark_saved();
}

std::filesystem::file_time_type Document::saved_at() const noexcept {
    return saved_at_;
}

void Document::set_saved_at(std::filesystem::file_time_type stamp) noexcept {
    saved_at_ = stamp;
}

void Document::after(const HistoryStep& step) {
    if (!step.applied) {
        return;
    }
    note_change(step.change);
    if (step.node.valid()) {
        focus_ = step.node;
    }
    selection_.retain_valid(state_.content);
}

Document load_document(const std::filesystem::path& path) {
    switch (document_kind_of(path)) {
    case DocumentKind::Prefab:
        return Document::prefab(path, load_prefab(path));
    case DocumentKind::Ui:
        return Document::ui(path, load_ui(path));
    case DocumentKind::Scene:
        break;
    }
    return Document::scene(path, load_scene(path));
}

DocumentState read_document_text(DocumentKind kind, std::string_view text,
                                 const SceneSettings& fallback) {
    DocumentState next;
    switch (kind) {
    case DocumentKind::Prefab: {
        PrefabAsset asset = read_prefab_text(text);
        next.content = std::move(asset.content);
        next.settings = fallback;
        return next;
    }
    case DocumentKind::Ui: {
        UiAsset asset = read_ui_text(text);
        next.content = std::move(asset.content);
        next.settings = fallback;
        return next;
    }
    case DocumentKind::Scene:
        break;
    }
    SceneAsset asset = read_scene_text(text);
    next.content = std::move(asset.content);
    next.settings = asset.settings;
    return next;
}

Guid save_document_file(const Document& document,
                        const std::filesystem::path& path,
                        const std::filesystem::path& backup_directory) {
    switch (document.kind()) {
    case DocumentKind::Prefab:
        return save_prefab(document.as_prefab(), path, backup_directory);
    case DocumentKind::Ui:
        return save_ui(document.as_ui(), path, backup_directory);
    case DocumentKind::Scene:
        break;
    }
    return save_scene(document.as_scene(), path, backup_directory);
}

} // namespace voxel::authoring
