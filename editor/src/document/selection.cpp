#include "document/selection.hpp"

#include <algorithm>

namespace voxel::editor {

void Selection::clear() noexcept {
    nodes_.clear();
    primary_ = -1;
}

void Selection::set(std::int32_t node) {
    nodes_.clear();
    if (node < 0) {
        primary_ = -1;
        return;
    }
    nodes_.push_back(node);
    primary_ = node;
}

void Selection::add(std::int32_t node) {
    if (node < 0 || contains(node)) {
        primary_ = node;
        return;
    }
    nodes_.push_back(node);
    primary_ = node;
}

void Selection::remove(std::int32_t node) {
    const auto position = std::ranges::find(nodes_, node);
    if (position == nodes_.end()) {
        return;
    }
    nodes_.erase(position);
    primary_ = nodes_.empty() ? -1 : nodes_.back();
}

void Selection::toggle(std::int32_t node) {
    if (contains(node)) {
        remove(node);
        return;
    }
    add(node);
}

bool Selection::contains(std::int32_t node) const noexcept {
    return std::ranges::find(nodes_, node) != nodes_.end();
}

bool Selection::empty() const noexcept {
    return nodes_.empty();
}

std::int32_t Selection::primary() const noexcept {
    return primary_;
}

std::span<const std::int32_t> Selection::nodes() const noexcept {
    return nodes_;
}

void Selection::retain_valid(std::size_t node_count) {
    const auto limit = static_cast<std::int32_t>(node_count);
    std::erase_if(nodes_, [limit](std::int32_t node) {
        return node < 0 || node >= limit;
    });
    if (primary_ >= limit || primary_ < 0) {
        primary_ = nodes_.empty() ? -1 : nodes_.back();
    }
}

} // namespace voxel::editor
