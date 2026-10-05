#pragma once

#include "app/authoring.hpp"
#include "app/editor_context.hpp"

#include <cstdint>
#include <imgui.h>
#include <span>
#include <string>
#include <string_view>
#include <voxel/component_type.hpp>
#include <voxel/entity_document.hpp>
#include <voxel/math.hpp>

namespace voxel::editor {

/** Identifies one widget on one node for the duration of an interactive edit.
 */
struct EditKey {
    ImGuiID id{};
    Guid node{};

    [[nodiscard]] bool operator==(const EditKey&) const noexcept = default;
};

/** Remembers the state of a node from before a drag or text edit began, so one
 * undo entry covers the whole gesture. */
class EditTracker final {
  public:
    /**
     * @brief Starts tracking a gesture on an entity.
     * @param key Widget and node being edited.
     * @param before Entity state to restore on undo.
     */
    void begin(EditKey key, const EntityRecord& before);
    /**
     * @brief Starts tracking a gesture on a prefab instance.
     * @param key Widget and node being edited.
     * @param before Instance state to restore on undo.
     */
    void begin(EditKey key, const PrefabInstanceRecord& before);
    /** @brief Tells whether a gesture is being tracked for `key`. */
    [[nodiscard]] bool active(EditKey key) const noexcept;
    /** @brief Returns the entity state captured when the gesture began. */
    [[nodiscard]] const EntityRecord& entity_before() const noexcept;
    /** @brief Returns the instance state captured when the gesture began. */
    [[nodiscard]] const PrefabInstanceRecord& instance_before() const noexcept;
    /** @brief Ends the tracked gesture. */
    void clear() noexcept;

  private:
    EditKey key_{};
    EntityRecord entity_before_;
    PrefabInstanceRecord instance_before_;
    bool active_{false};
};

/**
 * @brief Begins a two-column label and value table.
 * @param id ImGui table identifier.
 * @return False when the table is not visible, in which case
 * `end_property_table` must not be called.
 */
bool begin_property_table(const char* id);
/** @brief Ends a table begun by `begin_property_table`. */
void end_property_table();
/**
 * @brief Starts a new row, draws `label` in the first column and sizes the next
 * item to fill the second.
 * @param label Text shown in the label column.
 */
void property_label(const char* label);

/**
 * @brief Draws a single-line text input row.
 * @param label Row label.
 * @param value Edited text, truncated to the input buffer capacity while
 * editing.
 * @return True when the text changed this frame.
 */
bool property_text(const char* label, std::string& value);
/**
 * @brief Draws a drag-float row.
 * @param label Row label.
 * @param value Edited number.
 * @param speed Change per dragged pixel.
 * @param low Minimum value.
 * @param high Maximum value.
 * @param format printf format used to display the value.
 * @return True when the value changed this frame.
 */
bool property_float(const char* label, float& value, float speed, float low,
                    float high, const char* format = "%.3f");
/**
 * @brief Draws a drag-integer row for an unsigned count.
 * @param label Row label.
 * @param value Edited count.
 * @param low Minimum value.
 * @param high Maximum value.
 * @return True when the value changed this frame.
 */
bool property_count(const char* label, std::uint32_t& value, std::uint32_t low,
                    std::uint32_t high);
/**
 * @brief Draws a row of three axis-coloured drag fields.
 * @param label Row label.
 * @param value Edited vector.
 * @param speed Change per dragged pixel.
 * @return True when any component changed this frame.
 */
bool property_vector(const char* label, Vec3& value, float speed);
/**
 * @brief Draws a rotation row as Euler angles in degrees.
 * @param label Row label.
 * @param euler_degrees Edited angles.
 * @return True when any angle changed this frame.
 */
bool property_rotation(const char* label, Vec3& euler_degrees);
/**
 * @brief Draws an RGB colour swatch row.
 * @param label Row label.
 * @param value Edited colour.
 * @return True when the colour changed this frame.
 */
bool property_color(const char* label, Color& value);
/**
 * @brief Draws a checkbox row.
 * @param label Row label.
 * @param value Edited flag.
 * @return True when the flag toggled this frame.
 */
bool property_checkbox(const char* label, bool& value);
/**
 * @brief Draws a combo box row.
 * @param label Row label.
 * @param value Index of the selected item.
 * @param items Item labels.
 * @return True when the selection changed this frame.
 */
bool property_combo(const char* label, int& value,
                    std::span<const char* const> items);
/**
 * @brief Draws a text input row with a placeholder hint.
 * @param label Row label.
 * @param value Edited path text.
 * @param hint Placeholder shown while empty, or null for none.
 * @return True when the text changed this frame.
 */
bool property_path(const char* label, std::string& value,
                   const char* hint = nullptr);
/**
 * @brief Draws a row showing `value` as dimmed, non-editable text.
 * @param label Row label.
 * @param value Text shown.
 */
void property_readonly(const char* label, std::string_view value);

/**
 * @brief Draws the row matching the type of a schema property.
 * @param context Editor state, used to resolve assets and entities.
 * @param descriptor Schema entry providing label, key, range and options.
 * @param value Edited value; arrays are shown as an item count only.
 * @return True when the value changed this frame.
 */
bool property_value_row(EditorContext& context,
                        const PropertyDescriptor& descriptor,
                        PropertyValue& value);

/** Edits a copy of one entity and applies the result to the document as
 * undoable commands. */
class EntityEdit final {
  public:
    /**
     * @brief Copies the entity out of the active document.
     * @param context Editor state holding the document and edit tracker.
     * @param entity Entity to edit; `valid` is false when it or the document is
     * missing.
     */
    EntityEdit(EditorContext& context, Guid entity);

    /** @brief Tells whether the entity was found. */
    [[nodiscard]] bool valid() const noexcept;
    /** @brief Returns the working copy that widgets modify. */
    [[nodiscard]] EntityRecord& value() noexcept;
    /**
     * @brief Finds a component of the working copy.
     * @param id Component identifier.
     * @return The component, or null when absent.
     */
    [[nodiscard]] ComponentRecord* component(Guid id) noexcept;
    /**
     * @brief Folds the last widget's activity into one undo entry.
     * @param name Undo entry name.
     * @param change Kind of document change; `Node` also previews live while
     * dragging.
     */
    void track(const char* name, DocumentChange change = DocumentChange::Node);
    /**
     * @brief Applies the working copy as a single command when it differs from
     * the original.
     * @param name Undo entry name.
     * @param change Kind of document change.
     */
    void commit(const char* name,
                DocumentChange change = DocumentChange::Structure);

  private:
    EditorContext* context_{};
    Guid entity_{};
    bool valid_{false};
    EntityRecord original_;
    EntityRecord working_;
};

/** Edits a copy of one prefab instance and applies the result to the document
 * as undoable commands. */
class InstanceEdit final {
  public:
    /**
     * @brief Copies the prefab instance out of the active document.
     * @param context Editor state holding the document and edit tracker.
     * @param instance Instance to edit; `valid` is false when it or the
     * document is missing.
     */
    InstanceEdit(EditorContext& context, Guid instance);

    /** @brief Tells whether the instance was found. */
    [[nodiscard]] bool valid() const noexcept;
    /** @brief Returns the working copy that widgets modify. */
    [[nodiscard]] PrefabInstanceRecord& value() noexcept;
    /**
     * @brief Folds the last widget's activity into one undo entry.
     * @param name Undo entry name.
     * @param change Kind of document change; `Node` also previews live while
     * dragging.
     */
    void track(const char* name, DocumentChange change = DocumentChange::Node);
    /**
     * @brief Applies the working copy as a single command when it differs from
     * the original.
     * @param name Undo entry name.
     * @param change Kind of document change.
     */
    void commit(const char* name,
                DocumentChange change = DocumentChange::Structure);

  private:
    EditorContext* context_{};
    Guid instance_{};
    bool valid_{false};
    PrefabInstanceRecord original_;
    PrefabInstanceRecord working_;
};

} // namespace voxel::editor
