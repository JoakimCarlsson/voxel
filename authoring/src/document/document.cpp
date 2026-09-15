#include "document/document.hpp"

#include <algorithm>
#include <utility>

namespace voxel::authoring {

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

} // namespace voxel::authoring
