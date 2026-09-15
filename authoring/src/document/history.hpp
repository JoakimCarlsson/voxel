#pragma once

#include "document/command.hpp"

#include <cstddef>
#include <cstdint>
#include <memory>
#include <string_view>
#include <vector>

namespace voxel::authoring {

struct HistoryStep {
    DocumentChange change{DocumentChange::None};
    Guid node{};
    bool applied{false};
};

class History final {
  public:
    HistoryStep push(DocumentState& state, std::unique_ptr<Command> command);
    HistoryStep undo(DocumentState& state);
    HistoryStep redo(DocumentState& state);

    [[nodiscard]] bool can_undo() const noexcept;
    [[nodiscard]] bool can_redo() const noexcept;
    [[nodiscard]] std::string_view undo_name() const noexcept;
    [[nodiscard]] std::string_view redo_name() const noexcept;

    void mark_saved() noexcept;
    [[nodiscard]] bool saved() const noexcept;
    [[nodiscard]] std::size_t depth() const noexcept;
    void clear() noexcept;

  private:
    [[nodiscard]] std::uint64_t current_version() const noexcept;

    std::vector<std::unique_ptr<Command>> commands_;
    std::vector<std::uint64_t> versions_;
    std::size_t position_{};
    std::uint64_t next_version_{1};
    std::uint64_t saved_version_{};
};

} // namespace voxel::authoring
