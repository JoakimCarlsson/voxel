#include "document/history.hpp"

#include <utility>

namespace voxel::authoring {

HistoryStep History::push(DocumentState& state,
                          std::unique_ptr<Command> command) {
    if (command == nullptr) {
        return {};
    }
    commands_.resize(position_);
    versions_.resize(position_);
    command->redo(state);
    const HistoryStep step{command->change(), command->touched(), true};
    commands_.push_back(std::move(command));
    versions_.push_back(next_version_++);
    position_ = commands_.size();
    return step;
}

HistoryStep History::undo(DocumentState& state) {
    if (!can_undo()) {
        return {};
    }
    --position_;
    Command& command = *commands_[position_];
    command.undo(state);
    return HistoryStep{command.change(), Guid{}, true};
}

HistoryStep History::redo(DocumentState& state) {
    if (!can_redo()) {
        return {};
    }
    Command& command = *commands_[position_];
    command.redo(state);
    ++position_;
    return HistoryStep{command.change(), command.touched(), true};
}

bool History::can_undo() const noexcept {
    return position_ > 0;
}

bool History::can_redo() const noexcept {
    return position_ < commands_.size();
}

std::string_view History::undo_name() const noexcept {
    return can_undo() ? commands_[position_ - 1]->name() : std::string_view{};
}

std::string_view History::redo_name() const noexcept {
    return can_redo() ? commands_[position_]->name() : std::string_view{};
}

void History::mark_saved() noexcept {
    saved_version_ = current_version();
}

bool History::saved() const noexcept {
    return saved_version_ == current_version();
}

std::size_t History::depth() const noexcept {
    return position_;
}

void History::clear() noexcept {
    commands_.clear();
    versions_.clear();
    position_ = 0;
    saved_version_ = 0;
}

std::uint64_t History::current_version() const noexcept {
    return position_ == 0 ? 0 : versions_[position_ - 1];
}

} // namespace voxel::authoring
