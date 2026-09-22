#pragma once

#include <memory>
#include <vector>
#include <voxel/ui_control.hpp>

namespace voxel::ui {

class Popup;

class Ui {
  public:
    Ui();
    ~Ui();

    Ui(const Ui&) = delete;
    Ui& operator=(const Ui&) = delete;

    void set_canvas(Canvas* canvas);
    [[nodiscard]] Canvas& canvas() const noexcept;

    [[nodiscard]] Control& root() noexcept;
    [[nodiscard]] const Control& root() const noexcept;
    template <typename T, typename... Args> T& add(Args&&... args) {
        return root().add<T>(std::forward<Args>(args)...);
    }

    void set_theme(std::shared_ptr<Theme> theme);
    [[nodiscard]] const std::shared_ptr<Theme>& theme() const noexcept;

    void set_viewport_size(Vec2 size);
    [[nodiscard]] Vec2 viewport_size() const noexcept;
    void set_viewport_rect(const Rect2& rect);
    [[nodiscard]] const Rect2& viewport_rect() const noexcept;

    void set_interactive(bool interactive) noexcept;
    [[nodiscard]] bool interactive() const noexcept;

    void push_event(Event event);
    void process_events();
    void update();
    void draw();

    [[nodiscard]] bool wants_mouse() const noexcept;
    [[nodiscard]] bool wants_keyboard() const noexcept;

    [[nodiscard]] Control* focused() const noexcept;
    void set_focus(Control* control);
    void focus_next();
    void focus_previous();
    void focus_direction(Side side);

    [[nodiscard]] Control* hovered() const noexcept;
    [[nodiscard]] Control* control_at(Vec2 position) const;

    void open_popup(Popup& popup, Vec2 position);
    void close_popup(Popup& popup);
    void close_all_popups();
    [[nodiscard]] bool has_open_popup() const noexcept;

    void queue_layout() noexcept;
    void forget(Control& control) noexcept;

  private:
    [[nodiscard]] Control* find_at(Control& control, Vec2 position) const;
    void deliver(Control& target, const Event& event);
    void route_mouse_motion(const Event& event);
    void route_mouse_button(const Event& event);
    void route_mouse_wheel(const Event& event);
    void route_key(const Event& event);
    void route_text(const Event& event);
    void set_hovered(Control* control);
    bool navigate(const Event& event);
    void collect_focusable(Control& control, std::vector<Control*>& out) const;
    void layout(Control& control);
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
