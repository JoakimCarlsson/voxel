#include "document/document.hpp"

#include "document/prefab_edit.hpp"

#include <algorithm>
#include <utility>

namespace voxel::editor {

Document::Document(std::filesystem::path path, Prefab prefab)
    : prefab_{std::move(prefab)}, path_{std::move(path)} {}

const Prefab& Document::prefab() const noexcept {
    return prefab_;
}

const std::filesystem::path& Document::path() const noexcept {
    return path_;
}

void Document::set_path(std::filesystem::path path) {
    path_ = std::move(path);
}

std::string Document::title() const {
    if (path_.empty()) {
        return "Untitled";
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
    after(history_.push(prefab_, std::move(command)));
}

void Document::undo() {
    after(history_.undo(prefab_));
}

void Document::redo() {
    after(history_.redo(prefab_));
}

void Document::preview_node(std::int32_t node, const PrefabNode& value) {
    if (!is_valid_node(prefab_, node)) {
        return;
    }
    prefab_.set_node(node, value);
    note_change(DocumentChange::Node);
    focus_node_ = node;
}

DocumentChange Document::take_change() noexcept {
    return std::exchange(pending_, DocumentChange::None);
}

std::int32_t Document::take_focus_node() noexcept {
    return std::exchange(focus_node_, -1);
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

void Document::after(const HistoryStep& step) {
    if (!step.applied) {
        return;
    }
    note_change(step.change);
    if (step.node >= 0) {
        focus_node_ = step.node;
    }
    selection_.retain_valid(prefab_.nodes().size());
}

} // namespace voxel::editor
