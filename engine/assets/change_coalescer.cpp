#include "assets/change_coalescer.hpp"

#include <algorithm>
#include <utility>

namespace voxel {
namespace {

/**
 * @brief Converts a raw event kind to a tree change kind.
 * @param kind Raw event kind.
 * @return The tree kind; Overflow maps to Modified.
 */
[[nodiscard]] TreeChangeKind translated(RawChangeKind kind) noexcept {
    switch (kind) {
    case RawChangeKind::Created:
        return TreeChangeKind::Created;
    case RawChangeKind::Removed:
        return TreeChangeKind::Removed;
    case RawChangeKind::Modified:
    case RawChangeKind::Overflow:
        break;
    }
    return TreeChangeKind::Modified;
}

/**
 * @brief Decides whether a newer change replaces the pending kind.
 * @param previous Pending kind.
 * @param next Newly arrived kind.
 * @return False only when a Created path is merely Modified.
 */
[[nodiscard]] bool supersedes(TreeChangeKind previous,
                              TreeChangeKind next) noexcept {
    return previous != TreeChangeKind::Created ||
           next != TreeChangeKind::Modified;
}

} // namespace

void ChangeCoalescer::push(const RawChange& change, Clock::time_point at) {
    if (change.kind == RawChangeKind::Overflow) {
        pending_.clear();
        overflow_ = true;
        return;
    }
    if (overflow_ || change.relative.empty()) {
        return;
    }
    const TreeChangeKind kind = translated(change.kind);
    const auto found =
        std::ranges::find(pending_, change.relative, &Pending::relative);
    if (found == pending_.end()) {
        pending_.push_back(Pending{change.relative, kind, at});
        return;
    }
    if (found->kind == TreeChangeKind::Created &&
        kind == TreeChangeKind::Removed) {
        pending_.erase(found);
        return;
    }
    if (supersedes(found->kind, kind)) {
        found->kind = kind;
    }
    found->at = at;
}

std::vector<TreeChange> ChangeCoalescer::take_ready(Clock::time_point now) {
    std::vector<TreeChange> ready;
    if (overflow_) {
        overflow_ = false;
        pending_.clear();
        ready.push_back(
            TreeChange{TreeChangeKind::Rescanned, {}, EntryKind::Other});
        return ready;
    }
    std::vector<Pending> remaining;
    remaining.reserve(pending_.size());
    for (Pending& entry : pending_) {
        if (entry.at + change_quiet_window <= now) {
            ready.push_back(TreeChange{entry.kind, std::move(entry.relative),
                                       EntryKind::Other});
        } else {
            remaining.push_back(std::move(entry));
        }
    }
    pending_ = std::move(remaining);
    return ready;
}

bool ChangeCoalescer::empty() const noexcept {
    return pending_.empty() && !overflow_;
}

void ChangeCoalescer::clear() noexcept {
    pending_.clear();
    overflow_ = false;
}

} // namespace voxel
