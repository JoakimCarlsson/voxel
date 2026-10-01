#pragma once

#include <memory>
#include <vector>
#include <voxel/ui_control.hpp>

namespace voxel::ui {

class Popup;

/**
 * @brief Owner of a control tree: layout, input routing, focus, hover and
 * popups, drawn through a canvas.
 */
class Ui {
  public:
    /**
     * @brief Creates a Ui with an ignoring root control and the default theme.
     */
    Ui();
    /** @brief Detaches the control tree from this Ui. */
    ~Ui();

    /**
     * @brief Creates a Ui with an ignoring root control and the default theme.
     */
    Ui(const Ui&) = delete;
    /** @brief A Ui is not copyable. */
    Ui& operator=(const Ui&) = delete;

    /**
     * @brief Sets the drawing and measuring canvas and queues a layout; nullptr
     * selects a null canvas.
     */
    void set_canvas(Canvas* canvas);
    /** @brief Returns the current canvas, or a null canvas when none is set. */
    [[nodiscard]] Canvas& canvas() const noexcept;

    /** @brief Returns the root control. */
    [[nodiscard]] Control& root() noexcept;
    /** @brief Returns the root control. */
    [[nodiscard]] const Control& root() const noexcept;
    /**
     * @brief Constructs a child of type T under the root.
     * @return A reference to the new child.
     */
    template <typename T, typename... Args> T& add(Args&&... args) {
        return root().add<T>(std::forward<Args>(args)...);
    }

    /**
     * @brief Sets the fallback theme, notifies every control and queues a
     * layout.
     */
    void set_theme(std::shared_ptr<Theme> theme);
    /** @brief Returns the fallback theme. */
    [[nodiscard]] const std::shared_ptr<Theme>& theme() const noexcept;

    /**
     * @brief Sets the viewport to a rectangle at the origin of the given size.
     */
    void set_viewport_size(Vec2 size);
    /** @brief Returns the viewport size. */
    [[nodiscard]] Vec2 viewport_size() const noexcept;
    /**
     * @brief Sets the rectangle that the root control fills and queues a layout
     * when it changes.
     */
    void set_viewport_rect(const Rect2& rect);
    /** @brief Returns the viewport rectangle. */
    [[nodiscard]] const Rect2& viewport_rect() const noexcept;

    /**
     * @brief Enables or disables input; disabling drops queued events, hover
     * and focus.
     */
    void set_interactive(bool interactive) noexcept;
    /** @brief Reports whether input is processed. */
    [[nodiscard]] bool interactive() const noexcept;

    /** @brief Queues an input event for the next process_events. */
    void push_event(Event event);
    /**
     * @brief Routes queued events to controls and updates wants_mouse and
     * wants_keyboard.
     */
    void process_events();
    /**
     * @brief Fits the root to the viewport and, when a layout is queued, lays
     * out the tree and open popups.
     */
    void update();
    /** @brief Draws the tree and then the open popups on the canvas. */
    void draw();

    /**
     * @brief Reports whether the pointer is over a control, a button press is
     * held or a popup is open.
     */
    [[nodiscard]] bool wants_mouse() const noexcept;
    /** @brief Reports whether a control has keyboard focus. */
    [[nodiscard]] bool wants_keyboard() const noexcept;

    /** @brief Returns the focused control, or nullptr. */
    [[nodiscard]] Control* focused() const noexcept;
    /**
     * @brief Moves keyboard focus, firing exit and enter notifications.
     * @param control The new focus, or nullptr to clear it.
     */
    void set_focus(Control* control);
    /**
     * @brief Focuses the next control in tree order, or the override of the
     * focused control.
     */
    void focus_next();
    /**
     * @brief Focuses the previous control in tree order, or the override of the
     * focused control.
     */
    void focus_previous();
    /**
     * @brief Focuses the nearest control toward a side, or the explicit
     * neighbor.
     */
    void focus_direction(Side side);

    /** @brief Returns the control under the pointer, or nullptr. */
    [[nodiscard]] Control* hovered() const noexcept;
    /**
     * @brief Finds the topmost control that accepts the mouse at a viewport
     * position.
     * @return The control, or nullptr.
     */
    [[nodiscard]] Control* control_at(Vec2 position) const;

    /** @brief Shows a popup at a position and tracks it above the tree. */
    void open_popup(Popup& popup, Vec2 position);
    /** @brief Hides a popup and fires its on_closed callback. */
    void close_popup(Popup& popup);
    /** @brief Closes every open popup, topmost first. */
    void close_all_popups();
    /** @brief Reports whether any popup is open. */
    [[nodiscard]] bool has_open_popup() const noexcept;

    /** @brief Marks the tree for layout on the next update. */
    void queue_layout() noexcept;
    /**
     * @brief Drops hover, mouse capture, focus and popup tracking that refer to
     * a control or its descendants.
     */
    void forget(Control& control) noexcept;

  private:
    /**
     * @brief Finds the topmost accepting control inside a subtree at a
     * position.
     */
    [[nodiscard]] Control* find_at(Control& control, Vec2 position) const;
    /**
     * @brief Sends an event to a control and bubbles it up through ancestors
     * until consumed.
     */
    void deliver(Control& target, const Event& event);
    /**
     * @brief Updates hover and delivers motion to the captured or hovered
     * control.
     */
    void route_mouse_motion(const Event& event);
    /**
     * @brief Handles popup dismissal, focus and capture, then delivers a button
     * event.
     */
    void route_mouse_button(const Event& event);
    /** @brief Delivers a wheel event to the control under the pointer. */
    void route_mouse_wheel(const Event& event);
    /**
     * @brief Delivers a key event to the focused control, then handles Escape
     * and navigation keys.
     */
    void route_key(const Event& event);
    /** @brief Delivers text input to the focused control. */
    void route_text(const Event& event);
    /**
     * @brief Changes the hovered control, firing exit and enter notifications.
     */
    void set_hovered(Control* control);
    /**
     * @brief Maps Tab and arrow keys to focus movement.
     * @return True when the key was a navigation key.
     */
    bool navigate(const Event& event);
    /** @brief Appends visible focusable controls of a subtree in tree order. */
    void collect_focusable(Control& control, std::vector<Control*>& out) const;
    /** @brief Lays out a control and its visible descendants. */
    void layout(Control& control);
    /**
     * @brief Draws a control and its non-top-level children with offset and
     * clip handling.
     */
    void paint(Control& control, Vec2 origin);

    NullCanvas null_canvas_;
    Canvas* canvas_{};
    std::unique_ptr<Control> root_;
    std::shared_ptr<Theme> theme_;
    Rect2 viewport_rect_{};
    bool interactive_{true};
    bool layout_dirty_{true};

    std::vector<Event> events_;
    std::vector<Popup*> popups_;

    Control* hovered_{};
    Control* mouse_focus_{};
    Control* key_focus_{};
    MouseButton mouse_focus_button_{};
    Vec2 last_mouse_position_{};
    bool mouse_held_{};
    bool wants_mouse_{};
    bool wants_keyboard_{};
};

} // namespace voxel::ui
