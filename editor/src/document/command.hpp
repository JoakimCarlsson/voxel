#pragma once

#include <cstdint>
#include <memory>
#include <string>
#include <string_view>
#include <voxel/prefab.hpp>

namespace voxel::editor {

enum class DocumentChange : std::uint8_t { None, Node, Structure };

class Command {
  public:
    Command() = default;
    virtual ~Command() = default;

    Command(const Command&) = delete;
    Command& operator=(const Command&) = delete;

    [[nodiscard]] virtual std::string_view name() const noexcept = 0;
    [[nodiscard]] virtual DocumentChange change() const noexcept = 0;
    [[nodiscard]] virtual std::int32_t touched_node() const noexcept = 0;
    virtual void redo(Prefab& prefab) = 0;
    virtual void undo(Prefab& prefab) = 0;
};

class SetNodeCommand final : public Command {
  public:
    SetNodeCommand(std::int32_t node, PrefabNode before, PrefabNode after,
                   std::string name, DocumentChange change);

    [[nodiscard]] std::string_view name() const noexcept override;
    [[nodiscard]] DocumentChange change() const noexcept override;
    [[nodiscard]] std::int32_t touched_node() const noexcept override;
    void redo(Prefab& prefab) override;
    void undo(Prefab& prefab) override;

  private:
    std::int32_t node_{};
    PrefabNode before_;
    PrefabNode after_;
    std::string name_;
    DocumentChange change_{DocumentChange::Node};
};

class AddNodeCommand final : public Command {
  public:
    AddNodeCommand(PrefabNode node, std::int32_t parent, std::string name);

    [[nodiscard]] std::string_view name() const noexcept override;
    [[nodiscard]] DocumentChange change() const noexcept override;
    [[nodiscard]] std::int32_t touched_node() const noexcept override;
    void redo(Prefab& prefab) override;
    void undo(Prefab& prefab) override;

  private:
    PrefabNode node_;
    std::int32_t parent_{-1};
    std::int32_t added_{-1};
    std::string name_;
    Prefab before_;
};

class ReplacePrefabCommand final : public Command {
  public:
    ReplacePrefabCommand(Prefab after, std::string name);

    [[nodiscard]] std::string_view name() const noexcept override;
    [[nodiscard]] DocumentChange change() const noexcept override;
    [[nodiscard]] std::int32_t touched_node() const noexcept override;
    void redo(Prefab& prefab) override;
    void undo(Prefab& prefab) override;

  private:
    Prefab after_;
    Prefab before_;
    std::string name_;
};

class RemoveNodeCommand final : public Command {
  public:
    RemoveNodeCommand(std::int32_t node, std::string name);

    [[nodiscard]] std::string_view name() const noexcept override;
    [[nodiscard]] DocumentChange change() const noexcept override;
    [[nodiscard]] std::int32_t touched_node() const noexcept override;
    void redo(Prefab& prefab) override;
    void undo(Prefab& prefab) override;

  private:
    std::int32_t node_{};
    std::string name_;
    Prefab before_;
};

class ReparentNodeCommand final : public Command {
  public:
    ReparentNodeCommand(std::int32_t node, std::int32_t parent,
                        std::string name);

    [[nodiscard]] std::string_view name() const noexcept override;
    [[nodiscard]] DocumentChange change() const noexcept override;
    [[nodiscard]] std::int32_t touched_node() const noexcept override;
    void redo(Prefab& prefab) override;
    void undo(Prefab& prefab) override;

  private:
    std::int32_t node_{};
    std::int32_t parent_{-1};
    std::int32_t moved_{-1};
    std::string name_;
    Prefab before_;
};

} // namespace voxel::editor
