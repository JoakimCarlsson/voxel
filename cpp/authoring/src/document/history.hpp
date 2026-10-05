#pragma once

#include "document/command.hpp"

#include <cstddef>
#include <cstdint>
#include <memory>
#include <string_view>
#include <vector>

namespace voxel::authoring {

/** @brief Outcome of one undo, redo or push: what kind of change happened and
 * which node it touched. */
struct HistoryStep {
    DocumentChange change{DocumentChange::None};
    Guid node{};
    bool applied{false};
};

/** @brief Linear undo and redo stack of commands with a saved marker. */
class History final {
  public:
    /**
     * @brief Discards any redo tail, executes the command and records it.
     * @param state State the command edits.
     * @param command Command to run; a null command does nothing.
     * @return The step, with applied false when nothing ran.
     */
    HistoryStep push(DocumentState& state, std::unique_ptr<Command> command);
    /**
     * @brief Reverts the most recent command, if any.
     * @param state State to revert.
     * @return The step, with applied false when there was nothing to undo.
     */
    HistoryStep undo(DocumentState& state);
    /**
     * @brief Re-applies the most recently undone command, if any.
     * @param state State to edit.
     * @return The step, with applied false when there was nothing to redo.
     */
    HistoryStep redo(DocumentState& state);

    /** @brief Tells whether a command can be undone. */
    [[nodiscard]] bool can_undo() const noexcept;
    /** @brief Tells whether a command can be redone. */
    [[nodiscard]] bool can_redo() const noexcept;
    /** @brief Returns the name of the command undo would revert, or an empty
     * string. */
    [[nodiscard]] std::string_view undo_name() const noexcept;
    /** @brief Returns the name of the command redo would apply, or an empty
     * string. */
    [[nodiscard]] std::string_view redo_name() const noexcept;

    /** @brief Records the current position as the saved state. */
    void mark_saved() noexcept;
    /** @brief Tells whether the current position is the saved state. */
    [[nodiscard]] bool saved() const noexcept;
    /** @brief Returns the number of commands currently applied. */
    [[nodiscard]] std::size_t depth() const noexcept;
    /** @brief Forgets all commands and the saved marker. */
    void clear() noexcept;

  private:
    /** @brief Returns the version stamp of the last applied command, or 0 when
     * none is applied. */
    [[nodiscard]] std::uint64_t current_version() const noexcept;

    std::vector<std::unique_ptr<Command>> commands_;
    std::vector<std::uint64_t> versions_;
    std::size_t position_{};
    std::uint64_t next_version_{1};
    std::uint64_t saved_version_{};
};

} // namespace voxel::authoring
