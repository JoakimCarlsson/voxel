#pragma once

#include <cstdint>
#include <memory>
#include <string>
#include <string_view>
#include <voxel/entity_document.hpp>
#include <voxel/scene_asset.hpp>

namespace voxel::authoring {

/** @brief One component of one entity: the unit every component-level edit and
 * every inspector contribution addresses. */
struct ComponentTarget {
    Guid entity{};
    Guid component{};
};

/** @brief The kinds of document the editor opens. */
enum class DocumentKind : std::uint8_t { Scene, Prefab, Ui };
/** @brief How much of the realized scene a change invalidates: nothing, one
 * node's values, or the structure. */
enum class DocumentChange : std::uint8_t { None, Node, Structure };

/** @brief The undoable content of a document: its entities and its scene
 * settings. */
struct DocumentState {
    EntityDocument content;
    SceneSettings settings{};
};

/** @brief An undoable edit of a DocumentState, owned by a History. */
class Command {
  public:
    /** @brief Creates a command. */
    Command() = default;
    /** @brief Destroys the command. */
    virtual ~Command() = default;

    Command(const Command&) = delete;
    Command& operator=(const Command&) = delete;

    /** @brief Returns the label shown for this edit in undo and redo menus. */
    [[nodiscard]] virtual std::string_view name() const noexcept = 0;
    /** @brief Returns how much of the realized scene this edit invalidates. */
    [[nodiscard]] virtual DocumentChange change() const noexcept = 0;
    /** @brief Returns the node to focus after the edit, or an invalid Guid. */
    [[nodiscard]] virtual Guid touched() const noexcept = 0;
    /**
     * @brief Applies the edit; the first call captures whatever undo needs.
     * @param state State to edit.
     */
    virtual void redo(DocumentState& state) = 0;
    /**
     * @brief Reverts the edit applied by redo.
     * @param state State to revert.
     */
    virtual void undo(DocumentState& state) = 0;
};

/** @brief Replaces one entity record with a new value. */
class SetEntityCommand final : public Command {
  public:
    /**
     * @brief Captures the record before and after the edit.
     * @param before Record restored by undo.
     * @param after Record applied by redo.
     * @param name Undo menu label.
     * @param change Invalidation the edit causes.
     */
    SetEntityCommand(EntityRecord before, EntityRecord after, std::string name,
                     DocumentChange change);

    /** @brief Returns the undo menu label. */
    [[nodiscard]] std::string_view name() const noexcept override;
    /** @brief Returns the invalidation this edit causes. */
    [[nodiscard]] DocumentChange change() const noexcept override;
    /** @brief Returns the node to focus after the edit. */
    [[nodiscard]] Guid touched() const noexcept override;
    /**
     * @brief Writes the new record into the state.
     * @param state State to edit.
     */
    void redo(DocumentState& state) override;
    /**
     * @brief Restores the previous record.
     * @param state State to revert.
     */
    void undo(DocumentState& state) override;

  private:
    EntityRecord before_;
    EntityRecord after_;
    std::string name_;
    DocumentChange change_{DocumentChange::Node};
};

/** @brief Replaces one prefab instance record with a new value. */
class SetInstanceCommand final : public Command {
  public:
    /**
     * @brief Captures the instance before and after the edit.
     * @param before Instance restored by undo.
     * @param after Instance applied by redo.
     * @param name Undo menu label.
     * @param change Invalidation the edit causes.
     */
    SetInstanceCommand(PrefabInstanceRecord before, PrefabInstanceRecord after,
                       std::string name, DocumentChange change);

    /** @brief Returns the undo menu label. */
    [[nodiscard]] std::string_view name() const noexcept override;
    /** @brief Returns the invalidation this edit causes. */
    [[nodiscard]] DocumentChange change() const noexcept override;
    /** @brief Returns the node to focus after the edit. */
    [[nodiscard]] Guid touched() const noexcept override;
    /**
     * @brief Writes the new instance into the state.
     * @param state State to edit.
     */
    void redo(DocumentState& state) override;
    /**
     * @brief Restores the previous instance.
     * @param state State to revert.
     */
    void undo(DocumentState& state) override;

  private:
    PrefabInstanceRecord before_;
    PrefabInstanceRecord after_;
    std::string name_;
    DocumentChange change_{DocumentChange::Node};
};

/** @brief Replaces the whole document state, as one structural edit. */
class ReplaceStateCommand final : public Command {
  public:
    /**
     * @brief Captures the state to install.
     * @param after State applied by redo.
     * @param name Undo menu label.
     * @param focus Node to focus after the edit.
     */
    ReplaceStateCommand(DocumentState after, std::string name, Guid focus = {});

    /** @brief Returns the undo menu label. */
    [[nodiscard]] std::string_view name() const noexcept override;
    /** @brief Returns the invalidation this edit causes. */
    [[nodiscard]] DocumentChange change() const noexcept override;
    /** @brief Returns the node to focus after the edit. */
    [[nodiscard]] Guid touched() const noexcept override;
    /**
     * @brief Saves the current state and installs the new one.
     * @param state State to edit.
     */
    void redo(DocumentState& state) override;
    /**
     * @brief Restores the saved state.
     * @param state State to revert.
     */
    void undo(DocumentState& state) override;

  private:
    DocumentState after_;
    DocumentState before_;
    std::string name_;
    Guid focus_{};
};

/** @brief Replaces the scene settings. */
class SetSettingsCommand final : public Command {
  public:
    /**
     * @brief Captures the settings to install.
     * @param after Settings applied by redo.
     * @param name Undo menu label.
     */
    SetSettingsCommand(SceneSettings after, std::string name);

    /** @brief Returns the undo menu label. */
    [[nodiscard]] std::string_view name() const noexcept override;
    /** @brief Returns the invalidation this edit causes. */
    [[nodiscard]] DocumentChange change() const noexcept override;
    /** @brief Returns the node to focus after the edit. */
    [[nodiscard]] Guid touched() const noexcept override;
    /**
     * @brief Saves the current settings and installs the new ones.
     * @param state State to edit.
     */
    void redo(DocumentState& state) override;
    /**
     * @brief Restores the saved settings.
     * @param state State to revert.
     */
    void undo(DocumentState& state) override;

  private:
    SceneSettings after_{};
    SceneSettings before_{};
    std::string name_;
};

} // namespace voxel::authoring
