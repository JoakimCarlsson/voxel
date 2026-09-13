#include "document/command.hpp"

#include "document/prefab_edit.hpp"

#include <utility>

namespace voxel::editor {

SetNodeCommand::SetNodeCommand(std::int32_t node, PrefabNode before,
                               PrefabNode after, std::string name,
                               DocumentChange change)
    : node_{node}, before_{std::move(before)}, after_{std::move(after)},
      name_{std::move(name)}, change_{change} {}

std::string_view SetNodeCommand::name() const noexcept {
    return name_;
}

DocumentChange SetNodeCommand::change() const noexcept {
    return change_;
}

std::int32_t SetNodeCommand::touched_node() const noexcept {
    return node_;
}

void SetNodeCommand::redo(Prefab& prefab) {
    if (is_valid_node(prefab, node_)) {
        prefab.set_node(node_, after_);
    }
}

void SetNodeCommand::undo(Prefab& prefab) {
    if (is_valid_node(prefab, node_)) {
        prefab.set_node(node_, before_);
    }
}

AddNodeCommand::AddNodeCommand(PrefabNode node, std::int32_t parent,
                               std::string name)
    : node_{std::move(node)}, parent_{parent}, name_{std::move(name)} {}

std::string_view AddNodeCommand::name() const noexcept {
    return name_;
}

DocumentChange AddNodeCommand::change() const noexcept {
    return DocumentChange::Structure;
}

std::int32_t AddNodeCommand::touched_node() const noexcept {
    return added_;
}

void AddNodeCommand::redo(Prefab& prefab) {
    before_ = prefab;
    added_ = appended_node(prefab, node_, parent_);
    node_ = prefab.nodes()[static_cast<std::size_t>(added_)];
}

void AddNodeCommand::undo(Prefab& prefab) {
    prefab = before_;
}

ReplacePrefabCommand::ReplacePrefabCommand(Prefab after, std::string name)
    : after_{std::move(after)}, name_{std::move(name)} {}

std::string_view ReplacePrefabCommand::name() const noexcept {
    return name_;
}

DocumentChange ReplacePrefabCommand::change() const noexcept {
    return DocumentChange::Structure;
}

std::int32_t ReplacePrefabCommand::touched_node() const noexcept {
    return -1;
}

void ReplacePrefabCommand::redo(Prefab& prefab) {
    before_ = prefab;
    prefab = after_;
}

void ReplacePrefabCommand::undo(Prefab& prefab) {
    prefab = before_;
}

RemoveNodeCommand::RemoveNodeCommand(std::int32_t node, std::string name)
    : node_{node}, name_{std::move(name)} {}

std::string_view RemoveNodeCommand::name() const noexcept {
    return name_;
}

DocumentChange RemoveNodeCommand::change() const noexcept {
    return DocumentChange::Structure;
}

std::int32_t RemoveNodeCommand::touched_node() const noexcept {
    return -1;
}

void RemoveNodeCommand::redo(Prefab& prefab) {
    before_ = prefab;
    prefab = removed_node(prefab, node_);
}

void RemoveNodeCommand::undo(Prefab& prefab) {
    prefab = before_;
}

ReparentNodeCommand::ReparentNodeCommand(std::int32_t node, std::int32_t parent,
                                         std::string name)
    : node_{node}, parent_{node == parent ? -1 : parent},
      name_{std::move(name)} {}

std::string_view ReparentNodeCommand::name() const noexcept {
    return name_;
}

DocumentChange ReparentNodeCommand::change() const noexcept {
    return DocumentChange::Structure;
}

std::int32_t ReparentNodeCommand::touched_node() const noexcept {
    return moved_;
}

void ReparentNodeCommand::redo(Prefab& prefab) {
    before_ = prefab;
    const std::string moved_name =
        is_valid_node(prefab, node_)
            ? prefab.nodes()[static_cast<std::size_t>(node_)].name
            : std::string{};
    prefab = reparented_node(prefab, node_, parent_);
    moved_ = prefab.find(moved_name);
}

void ReparentNodeCommand::undo(Prefab& prefab) {
    prefab = before_;
}

} // namespace voxel::editor
