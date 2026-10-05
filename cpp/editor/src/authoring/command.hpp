#pragma once

#include <cstdint>
#include <string>
#include <voxel/entity_document.hpp>
#include <voxel/scene_asset.hpp>

namespace voxel {
class ByteWriter;
} // namespace voxel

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

/** @brief An undoable edit of a document, described as data; the Rust history
 * runs it. */
class Command {
  public:
    /** @brief Creates a command. */
    Command() = default;
    /** @brief Destroys the command. */
    virtual ~Command() = default;

    Command(const Command&) = delete;
    Command& operator=(const Command&) = delete;

    /**
     * @brief Appends the command in the layout the Rust history reads.
     * @param out Request being built.
     */
    virtual void encode(ByteWriter& out) const = 0;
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

    /**
     * @brief Appends the command.
     * @param out Request being built.
     */
    void encode(ByteWriter& out) const override;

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

    /**
     * @brief Appends the command.
     * @param out Request being built.
     */
    void encode(ByteWriter& out) const override;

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

    /**
     * @brief Appends the command.
     * @param out Request being built.
     */
    void encode(ByteWriter& out) const override;

  private:
    DocumentState after_;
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

    /**
     * @brief Appends the command.
     * @param out Request being built.
     */
    void encode(ByteWriter& out) const override;

  private:
    SceneSettings after_{};
    std::string name_;
};

} // namespace voxel::authoring
