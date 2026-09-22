#pragma once

#include <cstdint>
#include <memory>
#include <string>
#include <string_view>
#include <voxel/entity_document.hpp>
#include <voxel/scene_asset.hpp>

namespace voxel::authoring {

// One component of one entity: the unit every component-level edit and every
// inspector contribution addresses.
struct ComponentTarget {
    Guid entity{};
    Guid component{};
};

enum class DocumentKind : std::uint8_t { Scene, Prefab, Ui };
enum class DocumentChange : std::uint8_t { None, Node, Structure };

struct DocumentState {
    EntityDocument content;
    SceneSettings settings{};
};

class Command {
  public:
    Command() = default;
    virtual ~Command() = default;

    Command(const Command&) = delete;
    Command& operator=(const Command&) = delete;

    [[nodiscard]] virtual std::string_view name() const noexcept = 0;
    [[nodiscard]] virtual DocumentChange change() const noexcept = 0;
    [[nodiscard]] virtual Guid touched() const noexcept = 0;
    virtual void redo(DocumentState& state) = 0;
    virtual void undo(DocumentState& state) = 0;
};

class SetEntityCommand final : public Command {
  public:
    SetEntityCommand(EntityRecord before, EntityRecord after, std::string name,
                     DocumentChange change);

    [[nodiscard]] std::string_view name() const noexcept override;
    [[nodiscard]] DocumentChange change() const noexcept override;
    [[nodiscard]] Guid touched() const noexcept override;
    void redo(DocumentState& state) override;
    void undo(DocumentState& state) override;

  private:
    EntityRecord before_;
    EntityRecord after_;
    std::string name_;
    DocumentChange change_{DocumentChange::Node};
};

class SetInstanceCommand final : public Command {
  public:
    SetInstanceCommand(PrefabInstanceRecord before, PrefabInstanceRecord after,
                       std::string name, DocumentChange change);

    [[nodiscard]] std::string_view name() const noexcept override;
    [[nodiscard]] DocumentChange change() const noexcept override;
    [[nodiscard]] Guid touched() const noexcept override;
    void redo(DocumentState& state) override;
    void undo(DocumentState& state) override;

  private:
    PrefabInstanceRecord before_;
    PrefabInstanceRecord after_;
    std::string name_;
    DocumentChange change_{DocumentChange::Node};
};

class ReplaceStateCommand final : public Command {
  public:
    ReplaceStateCommand(DocumentState after, std::string name, Guid focus = {});

    [[nodiscard]] std::string_view name() const noexcept override;
    [[nodiscard]] DocumentChange change() const noexcept override;
    [[nodiscard]] Guid touched() const noexcept override;
    void redo(DocumentState& state) override;
    void undo(DocumentState& state) override;

  private:
    DocumentState after_;
    DocumentState before_;
    std::string name_;
    Guid focus_{};
};

class SetSettingsCommand final : public Command {
  public:
    SetSettingsCommand(SceneSettings after, std::string name);

    [[nodiscard]] std::string_view name() const noexcept override;
    [[nodiscard]] DocumentChange change() const noexcept override;
    [[nodiscard]] Guid touched() const noexcept override;
    void redo(DocumentState& state) override;
    void undo(DocumentState& state) override;

  private:
    SceneSettings after_{};
    SceneSettings before_{};
    std::string name_;
};

} // namespace voxel::authoring
