#pragma once

#include <cstddef>
#include <cstdint>
#include <memory>
#include <string>
#include <string_view>
#include <vector>
#include <voxel/ui_node.hpp>

namespace voxel::ui {

/** @brief How much the last draw recorded. */
struct DrawStats {
    std::size_t vertices{};
    std::size_t indices{};
    std::size_t commands{};
};

/** @brief A property whose value is text. */
struct TextProperty {
    std::string_view key;
    std::string_view value;
};

/**
 * @brief The properties of an authored component record, by key, ready to be
 * applied to a control.
 */
class Record {
  public:
    /** @brief Adds a number property; flags are zero and one. */
    void add_number(std::string_view key, double value);
    /** @brief Adds a text property; enumerations are their keys. */
    void add_text(const TextProperty& property);
    /** @brief Adds a color property. */
    void add_color(std::string_view key, Color4 value);
    /** @brief Adds a list of texts. */
    void add_list(std::string_view key, const std::vector<std::string>& values);
    /** @brief Returns the encoded properties. */
    [[nodiscard]] const std::string& bytes() const noexcept;

  private:
    std::string bytes_;
};

/**
 * @brief Owner of a control tree: layout, input routing, focus, hover and
 * popups, drawn into draw data the renderer shows over the world. The tree
 * lives in the Rust control tree.
 */
class Ui {
  public:
    /** @brief Creates a Ui with an ignoring root control and the default
     * theme. */
    Ui();
    /** @brief Removes the control tree. */
    ~Ui();

    /** @brief A Ui is not copyable. */
    Ui(const Ui&) = delete;
    /** @brief A Ui is not copyable. */
    Ui& operator=(const Ui&) = delete;

    /**
     * @brief Makes the Ui measure and draw text through a font of its own
     * instead of fixed ratios, and queues a layout.
     * @param system_font Load the first common system font that exists.
     */
    void enable_drawing(bool system_font);
    /**
     * @brief Hands what the last draw recorded to the renderer that a token
     * names, to show over the world.
     */
    void present(std::uint64_t renderer, std::uint32_t width,
                 std::uint32_t height);

    /** @brief Returns the root control. */
    [[nodiscard]] Node root() const noexcept;
    /** @brief Makes a control of a kind under the root. */
    [[nodiscard]] Node add(Kind kind, bool vertical = false) const;
    /**
     * @brief Makes a control for an authored component type under the root.
     * @param component The component type key, such as `voxel.ui_label`.
     * @return The control, or an empty handle for a type that is not a control.
     */
    [[nodiscard]] Node create_component(std::string_view component) const;
    /**
     * @brief Applies an authored component record to a control: the shared
     * layout properties, then those of the component type.
     */
    void apply_record(Node control, std::string_view component,
                      const Record& record) const;

    /** @brief Sets the fallback theme and queues a layout. */
    void set_theme(std::shared_ptr<Theme> theme);
    /** @brief Returns the fallback theme. */
    [[nodiscard]] const std::shared_ptr<Theme>& theme() const noexcept;

    /** @brief Sets the viewport to a rectangle at the origin of the given
     * size. */
    void set_viewport_size(Vec2 size);
    /** @brief Returns the viewport size. */
    [[nodiscard]] Vec2 viewport_size() const noexcept;
    /** @brief Sets the rectangle that the root control fills. */
    void set_viewport_rect(const Rect2& rect);
    /** @brief Returns the viewport rectangle. */
    [[nodiscard]] const Rect2& viewport_rect() const noexcept;

    /** @brief Enables or disables input; disabling drops queued events, hover
     * and focus. */
    void set_interactive(bool interactive);
    /** @brief Reports whether input is processed. */
    [[nodiscard]] bool interactive() const noexcept;

    /** @brief Queues an input event for the next process_events. */
    void push_event(Event event);
    /** @brief Routes queued events to controls and updates wants_mouse and
     * wants_keyboard. */
    void process_events();
    /** @brief Fits the root to the viewport and lays out the tree when a layout
     * is queued. */
    void update();
    /** @brief Records the tree and then the open popups as draw data. */
    void draw();
    /** @brief Returns what the last draw recorded. */
    [[nodiscard]] DrawStats draw_stats() const;

    /** @brief Reports whether the pointer is over a control, a button press is
     * held or a popup is open. */
    [[nodiscard]] bool wants_mouse() const;
    /** @brief Reports whether a control has keyboard focus. */
    [[nodiscard]] bool wants_keyboard() const;
    /** @brief Returns the focused control. */
    [[nodiscard]] Node focused() const;
    /** @brief Moves keyboard focus to a control, or clears it. */
    void set_focus(Node control);
    /** @brief Focuses the next control in tree order. */
    void focus_next();
    /** @brief Focuses the previous control in tree order. */
    void focus_previous();
    /** @brief Focuses the nearest control toward a side. */
    void focus_direction(Side side);
    /** @brief Returns the control under the pointer. */
    [[nodiscard]] Node hovered() const;
    /** @brief Finds the topmost control that accepts the mouse at a viewport
     * position. */
    [[nodiscard]] Node control_at(Vec2 position) const;

    /** @brief Closes every open popup, topmost first. */
    void close_all_popups();
    /** @brief Reports whether any popup is open. */
    [[nodiscard]] bool has_open_popup() const;
    /** @brief Marks the tree for layout on the next update. */
    void queue_layout();

  private:
    std::uint64_t id_{};
    Node root_;
    std::shared_ptr<Theme> theme_;
    Rect2 viewport_rect_{};
    bool interactive_{true};
    std::vector<Event> events_;
};

} // namespace voxel::ui
