#pragma once

#include <cstddef>
#include <functional>
#include <string>
#include <vector>
#include <voxel/ui_container.hpp>

namespace voxel::ui {

/** @brief A top-level container shown above the tree at a position. */
class Popup : public Container {
  public:
    /** @brief Creates a hidden popup. */
    Popup();

    /**
     * @brief Appends Popup to the theme type list, followed by its base types.
     */
    void collect_theme_types(std::vector<std::string_view>& out) const override;
    /** @brief Returns the smallest size Popup needs to show its content. */
    [[nodiscard]] Vec2 get_minimum_size() const override;
    /** @brief Returns true: a popup is drawn and routed outside its parent. */
    [[nodiscard]] bool top_level() const noexcept override;
    /**
     * @brief Draws the popup panel, then Popup items with hover, check marks
     * and shortcuts.
     * @param canvas Target canvas.
     */
    void draw(Canvas& canvas) const override;

    /**
     * @brief Opens the popup at a position through the owning Ui; does nothing
     * when detached.
     */
    void popup_at(Vec2 position);
    /**
     * @brief Closes the popup through the owning Ui; does nothing when
     * detached.
     */
    void close();
    /** @brief Reports whether the popup is open. */
    [[nodiscard]] bool open() const noexcept;

    /** @brief Chooses whether a press outside the popup closes it. */
    void set_close_on_outside_click(bool close);
    /** @brief Reports whether a press outside closes the popup. */
    [[nodiscard]] bool close_on_outside_click() const noexcept;

    std::function<void()> on_closed;

  protected:
    /** @brief Arranges the visible children of Popup within its rect. */
    void sort_children() override;

  private:
    friend class Ui;

    bool open_{};
    bool close_on_outside_{true};
};

/** @brief One row of a popup menu. */
struct PopupItem {
    std::string label;
    std::string shortcut;
    bool separator{};
    bool disabled{};
    bool checked{};
    bool checkable{};
};

/** @brief A popup listing selectable, checkable and separator items. */
class PopupMenu final : public Popup {
  public:
    /** @brief Creates an empty menu. */
    PopupMenu();

    /**
     * @brief Appends PopupMenu to the theme type list, followed by its base
     * types.
     */
    void collect_theme_types(std::vector<std::string_view>& out) const override;
    /** @brief Returns the smallest size PopupMenu needs to show its content. */
    [[nodiscard]] Vec2 get_minimum_size() const override;
    /**
     * @brief Draws the popup panel, then PopupMenu items with hover, check
     * marks and shortcuts.
     * @param canvas Target canvas.
     */
    void draw(Canvas& canvas) const override;
    /**
     * @brief Tracks hover and, on left release over an enabled item, toggles
     * it, fires on_item_selected and closes.
     * @param event Event with positions local to this control.
     * @return True when the event was consumed.
     */
    bool gui_input(const Event& event) override;
    /** @brief Clears the hovered item when the pointer leaves PopupMenu. */
    void mouse_exited() override;

    /**
     * @brief Appends a selectable item.
     * @param label Item text.
     * @param shortcut Hint shown at the right.
     */
    void add_item(std::string label, std::string shortcut = {});
    /**
     * @brief Appends an item that toggles when selected.
     * @param label Item text.
     * @param checked Initial checked state.
     */
    void add_check_item(std::string label, bool checked = false);
    /** @brief Appends a separator line. */
    void add_separator();
    /** @brief Removes every item. */
    void clear_items();
    /** @brief Enables or disables an item; an out-of-range index is ignored. */
    void set_item_disabled(std::size_t index, bool disabled);
    /** @brief Sets an item checked state; an out-of-range index is ignored. */
    void set_item_checked(std::size_t index, bool checked);
    /**
     * @brief Reports whether an item is checked; false for an out-of-range
     * index.
     */
    [[nodiscard]] bool item_checked(std::size_t index) const;
    /** @brief Returns the number of items including separators. */
    [[nodiscard]] std::size_t item_count() const noexcept;

    std::function<void(std::size_t)> on_item_selected;

  private:
    /** @brief Returns the row height of an item. */
    [[nodiscard]] float item_height(const PopupItem& item) const;
    /**
     * @brief Returns the index of the selectable item at a local position, or
     * the none value.
     */
    [[nodiscard]] std::size_t item_at(Vec2 local) const;

    std::vector<PopupItem> items_;
    std::size_t hovered_item_{static_cast<std::size_t>(-1)};
};

} // namespace voxel::ui
