#include "document/selection.hpp"

#include <algorithm>

namespace voxel::authoring {

void Selection::clear() noexcept {
    nodes_.clear();
    primary_ = Guid{};
}

void Selection::set(Guid node) {
    nodes_.clear();
    if (!node.valid()) {
        primary_ = Guid{};
        return;
    }
    nodes_.push_back(node);
    primary_ = node;
}

void Selection::add(Guid node) {
    if (!node.valid() || contains(node)) {
        primary_ = node;
        return;
    }
    nodes_.push_back(node);
    primary_ = node;
}

void Selection::remove(Guid node) {
    const auto position = std::ranges::find(nodes_, node);
    if (position == nodes_.end()) {
        return;
    }
    nodes_.erase(position);
    primary_ = nodes_.empty() ? Guid{} : nodes_.back();
}

void Selection::toggle(Guid node) {
    if (contains(node)) {
        remove(node);
        return;
    }
    add(node);
}

bool Selection::contains(Guid node) const noexcept {
    return std::ranges::find(nodes_, node) != nodes_.end();
}

bool Selection::empty() const noexcept {
    return nodes_.empty();
}

Guid Selection::primary() const noexcept {
    return primary_;
}

std::span<const Guid> Selection::nodes() const noexcept {
    return nodes_;
}

void Selection::retain_valid(const EntityDocument& document) {
    std::erase_if(nodes_,
                  [&document](Guid node) { return !has_node(document, node); });
    if (!has_node(document, primary_)) {
        primary_ = nodes_.empty() ? Guid{} : nodes_.back();
    }
}

} // namespace voxel::authoring
