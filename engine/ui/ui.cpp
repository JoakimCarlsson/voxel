#include <algorithm>
#include <cmath>
#include <limits>
#include <utility>
#include <voxel/ui.hpp>
#include <voxel/ui_popup.hpp>

namespace voxel::ui {
namespace {

/** @brief Reports whether @p key moves focus between controls. */
bool is_navigation_key(Key key) {
    return key == Key::tab || key == Key::left || key == Key::right ||
           key == Key::up || key == Key::down;
}

} // namespace

Ui::Ui() : root_{std::make_unique<Control>()}, theme_{default_theme()} {
    root_->attach(nullptr, this);
    root_->set_name("root");
    root_->set_mouse_filter(MouseFilter::Ignore);
}

Ui::~Ui() {
    root_->propagate_ui(nullptr);
}

void Ui::set_canvas(Canvas* canvas) {
    canvas_ = canvas;
    queue_layout();
}

Canvas& Ui::canvas() const noexcept {
    return canvas_ == nullptr ? const_cast<NullCanvas&>(null_canvas_)
                              : *canvas_;
}

Control& Ui::root() noexcept {
    return *root_;
}

const Control& Ui::root() const noexcept {
    return *root_;
}

void Ui::set_theme(std::shared_ptr<Theme> theme) {
    theme_ = std::move(theme);
    root_->propagate_theme_changed();
    queue_layout();
}

const std::shared_ptr<Theme>& Ui::theme() const noexcept {
    return theme_;
}

void Ui::set_viewport_size(Vec2 size) {
    set_viewport_rect(Rect2{{}, size});
}

Vec2 Ui::viewport_size() const noexcept {
    return viewport_rect_.size;
}

void Ui::set_viewport_rect(const Rect2& rect) {
    if (viewport_rect_ == rect) {
        return;
    }
    viewport_rect_ = rect;
    queue_layout();
}

const Rect2& Ui::viewport_rect() const noexcept {
    return viewport_rect_;
}

void Ui::set_interactive(bool interactive) noexcept {
    if (interactive_ == interactive) {
        return;
    }
    interactive_ = interactive;
    if (!interactive_) {
        events_.clear();
        set_hovered(nullptr);
        set_focus(nullptr);
        mouse_focus_ = nullptr;
        mouse_held_ = false;
        wants_mouse_ = false;
        wants_keyboard_ = false;
    }
}

bool Ui::interactive() const noexcept {
    return interactive_;
}

void Ui::queue_layout() noexcept {
    layout_dirty_ = true;
}

void Ui::forget(Control& control) noexcept {
    if (hovered_ != nullptr && control.is_ancestor_of(*hovered_)) {
        hovered_->hovered_ = false;
        hovered_ = nullptr;
    }
    if (mouse_focus_ != nullptr && control.is_ancestor_of(*mouse_focus_)) {
        mouse_focus_ = nullptr;
        mouse_held_ = false;
    }
    if (key_focus_ != nullptr && control.is_ancestor_of(*key_focus_)) {
        key_focus_ = nullptr;
    }
    const auto found =
        std::ranges::find_if(popups_, [&control](const Popup* popup) {
            return control.is_ancestor_of(*popup);
        });
    if (found != popups_.end()) {
        popups_.erase(found);
    }
}

void Ui::push_event(Event event) {
    events_.push_back(std::move(event));
}

void Ui::process_events() {
    if (!interactive_) {
        events_.clear();
        return;
    }
    std::vector<Event> pending;
    pending.swap(events_);
    for (const Event& event : pending) {
        switch (event.kind) {
        case EventKind::MouseMotion:
            route_mouse_motion(event);
            break;
        case EventKind::MouseButton:
            route_mouse_button(event);
            break;
        case EventKind::MouseWheel:
            route_mouse_wheel(event);
            break;
        case EventKind::Key:
            route_key(event);
            break;
        case EventKind::Text:
            route_text(event);
            break;
        }
    }
    wants_mouse_ = hovered_ != nullptr || mouse_held_ || !popups_.empty();
    wants_keyboard_ = key_focus_ != nullptr;
}

void Ui::layout(Control& control) {
    control.layout_children();
    for (const std::unique_ptr<Control>& child : control.children()) {
        if (child->visible()) {
            layout(*child);
        }
    }
}

void Ui::update() {
    root_->set_rect(viewport_rect_);
    if (!layout_dirty_) {
        return;
    }
    layout_dirty_ = false;
    layout(*root_);
    for (Popup* popup : popups_) {
        popup->set_size(popup->combined_minimum_size());
        layout(*popup);
    }
}

void Ui::paint(Control& control, Vec2 origin) {
    if (!control.visible()) {
        return;
    }
    Canvas& target = canvas();
    const Vec2 position = origin + control.position();
    target.push_offset(control.position());
    if (control.clip_contents()) {
        target.push_clip(Rect2{position, control.size()});
    }
    control.draw(target);
    for (const std::unique_ptr<Control>& child : control.children()) {
        if (!child->top_level()) {
            paint(*child, position);
        }
    }
    if (control.clip_contents()) {
        target.pop_clip();
    }
    target.pop_offset();
}

void Ui::draw() {
    paint(*root_, Vec2{});
    for (Popup* popup : popups_) {
        paint(*popup, Vec2{});
    }
}

bool Ui::wants_mouse() const noexcept {
    return wants_mouse_;
}

bool Ui::wants_keyboard() const noexcept {
    return wants_keyboard_;
}

Control* Ui::focused() const noexcept {
    return key_focus_;
}

void Ui::set_focus(Control* control) {
    if (key_focus_ == control) {
        return;
    }
    if (key_focus_ != nullptr) {
        Control* previous = key_focus_;
        key_focus_ = nullptr;
        previous->focus_exited();
        if (previous->on_focus_exited) {
            previous->on_focus_exited();
        }
    }
    key_focus_ = control;
    if (key_focus_ != nullptr) {
        key_focus_->focus_entered();
        if (key_focus_->on_focus_entered) {
            key_focus_->on_focus_entered();
        }
    }
}

Control* Ui::hovered() const noexcept {
    return hovered_;
}

Control* Ui::find_at(Control& control, Vec2 position) const {
    if (!control.visible()) {
        return nullptr;
    }
    const Vec2 local = position - control.global_position();
    if (control.clip_contents() && !control.has_point(local)) {
        return nullptr;
    }
    const std::span<const std::unique_ptr<Control>> children =
        control.children();
    for (auto entry = children.rbegin(); entry != children.rend(); ++entry) {
        if ((*entry)->top_level()) {
            continue;
        }
        if (Control* found = find_at(**entry, position); found != nullptr) {
            return found;
        }
    }
    if (control.mouse_filter() == MouseFilter::Ignore) {
        return nullptr;
    }
    return control.has_point(local) ? &control : nullptr;
}

Control* Ui::control_at(Vec2 position) const {
    for (auto entry = popups_.rbegin(); entry != popups_.rend(); ++entry) {
        if (Control* found = find_at(**entry, position); found != nullptr) {
            return found;
        }
    }
    return find_at(*root_, position);
}

void Ui::deliver(Control& target, const Event& event) {
    Control* current = &target;
    while (current != nullptr) {
        if (current->mouse_filter() != MouseFilter::Ignore) {
            Event local = event;
            local.local = event.position - current->global_position();
            if (current->gui_input(local)) {
                return;
            }
        }
        if (current->mouse_filter() == MouseFilter::Stop &&
            event.kind != EventKind::Key && event.kind != EventKind::Text) {
            return;
        }
        if (current->top_level()) {
            return;
        }
        current = current->parent();
    }
}

void Ui::set_hovered(Control* control) {
    if (hovered_ == control) {
        return;
    }
    if (hovered_ != nullptr) {
        Control* previous = hovered_;
        previous->hovered_ = false;
        hovered_ = nullptr;
        previous->mouse_exited();
        if (previous->on_mouse_exited) {
            previous->on_mouse_exited();
        }
    }
    hovered_ = control;
    if (hovered_ != nullptr) {
        hovered_->hovered_ = true;
        hovered_->mouse_entered();
        if (hovered_->on_mouse_entered) {
            hovered_->on_mouse_entered();
        }
    }
}

void Ui::route_mouse_motion(const Event& event) {
    last_mouse_position_ = event.position;
    Control* target = control_at(event.position);
    set_hovered(target);
    Control* receiver = mouse_held_ ? mouse_focus_ : target;
    if (receiver != nullptr) {
        deliver(*receiver, event);
    }
}

void Ui::route_mouse_button(const Event& event) {
    last_mouse_position_ = event.position;
    if (event.pressed) {
        Control* target = control_at(event.position);
        if (!popups_.empty()) {
            std::vector<Popup*> closing;
            for (Popup* popup : popups_) {
                const bool inside =
                    target != nullptr &&
                    (target == static_cast<Control*>(popup) ||
                     find_at(*popup, event.position) != nullptr);
                if (!inside && popup->close_on_outside_click()) {
                    closing.push_back(popup);
                }
            }
            for (Popup* popup : closing) {
                close_popup(*popup);
            }
            if (!closing.empty()) {
                target = control_at(event.position);
            }
        }
        mouse_focus_ = target;
        mouse_held_ = target != nullptr;
        mouse_focus_button_ = event.button;
        if (target == nullptr) {
            set_focus(nullptr);
        } else {
            Control* focusable = target;
            while (focusable != nullptr &&
                   focusable->focus_mode() == FocusMode::None) {
                focusable = focusable->parent();
            }
            set_focus(focusable);
        }
        if (target != nullptr) {
            deliver(*target, event);
        }
        return;
    }

    Control* receiver = mouse_focus_;
    if (event.button == mouse_focus_button_) {
        mouse_held_ = false;
    }
    if (receiver != nullptr) {
        deliver(*receiver, event);
    }
    if (!mouse_held_) {
        mouse_focus_ = nullptr;
        set_hovered(control_at(event.position));
    }
}

void Ui::route_mouse_wheel(const Event& event) {
    Control* target = control_at(event.position);
    if (target != nullptr) {
        deliver(*target, event);
    }
}

void Ui::route_key(const Event& event) {
    if (key_focus_ != nullptr) {
        Control* current = key_focus_;
        while (current != nullptr) {
            Event local = event;
            local.local = event.position - current->global_position();
            if (current->gui_input(local)) {
                return;
            }
            if (current->top_level()) {
                break;
            }
            current = current->parent();
        }
    }
    if (event.pressed && !popups_.empty() && event.key == Key::escape) {
        close_popup(*popups_.back());
        return;
    }
    if (event.pressed && is_navigation_key(event.key)) {
        navigate(event);
    }
}

void Ui::route_text(const Event& event) {
    if (key_focus_ == nullptr) {
        return;
    }
    Event local = event;
    local.local = event.position - key_focus_->global_position();
    static_cast<void>(key_focus_->gui_input(local));
}

bool Ui::navigate(const Event& event) {
    switch (event.key) {
    case Key::tab:
        if (event.shift) {
            focus_previous();
        } else {
            focus_next();
        }
        return true;
    case Key::left:
        focus_direction(Side::Left);
        return true;
    case Key::right:
        focus_direction(Side::Right);
        return true;
    case Key::up:
        focus_direction(Side::Top);
        return true;
    case Key::down:
        focus_direction(Side::Bottom);
        return true;
    default:
        return false;
    }
}

void Ui::collect_focusable(Control& control, std::vector<Control*>& out) const {
    if (!control.visible()) {
        return;
    }
    if (control.focus_mode() != FocusMode::None) {
        out.push_back(&control);
    }
    for (const std::unique_ptr<Control>& child : control.children()) {
        collect_focusable(*child, out);
    }
}

void Ui::focus_next() {
    if (key_focus_ != nullptr && key_focus_->focus_next() != nullptr) {
        set_focus(key_focus_->focus_next());
        return;
    }
    std::vector<Control*> order;
    if (popups_.empty()) {
        collect_focusable(*root_, order);
    } else {
        collect_focusable(*popups_.back(), order);
    }
    if (order.empty()) {
        return;
    }
    const auto current = std::ranges::find(order, key_focus_);
    if (current == order.end() || std::next(current) == order.end()) {
        set_focus(order.front());
        return;
    }
    set_focus(*std::next(current));
}

void Ui::focus_previous() {
    if (key_focus_ != nullptr && key_focus_->focus_previous() != nullptr) {
        set_focus(key_focus_->focus_previous());
        return;
    }
    std::vector<Control*> order;
    if (popups_.empty()) {
        collect_focusable(*root_, order);
    } else {
        collect_focusable(*popups_.back(), order);
    }
    if (order.empty()) {
        return;
    }
    const auto current = std::ranges::find(order, key_focus_);
    if (current == order.end() || current == order.begin()) {
        set_focus(order.back());
        return;
    }
    set_focus(*std::prev(current));
}

void Ui::focus_direction(Side side) {
    if (key_focus_ == nullptr) {
        focus_next();
        return;
    }
    if (Control* neighbor = key_focus_->focus_neighbor(side);
        neighbor != nullptr) {
        set_focus(neighbor);
        return;
    }

    std::vector<Control*> order;
    collect_focusable(*root_, order);
    const Vec2 from = key_focus_->global_rect().center();
    Control* best = nullptr;
    float best_score = std::numeric_limits<float>::max();
    for (Control* candidate : order) {
        if (candidate == key_focus_) {
            continue;
        }
        const Vec2 to = candidate->global_rect().center();
        const Vec2 delta = to - from;
        const bool matches = (side == Side::Left && delta.x < -0.5F) ||
                             (side == Side::Right && delta.x > 0.5F) ||
                             (side == Side::Top && delta.y < -0.5F) ||
                             (side == Side::Bottom && delta.y > 0.5F);
        if (!matches) {
            continue;
        }
        const bool horizontal = side == Side::Left || side == Side::Right;
        const float along = horizontal ? std::abs(delta.x) : std::abs(delta.y);
        const float across = horizontal ? std::abs(delta.y) : std::abs(delta.x);
        const float score = along + across * 4.0F;
        if (score < best_score) {
            best_score = score;
            best = candidate;
        }
    }
    if (best != nullptr) {
        set_focus(best);
    }
}

void Ui::open_popup(Popup& popup, Vec2 position) {
    if (std::ranges::find(popups_, &popup) == popups_.end()) {
        popups_.push_back(&popup);
    }
    popup.open_ = true;
    popup.set_visible(true);
    popup.set_position(position);
    popup.set_size(popup.combined_minimum_size());
    queue_layout();
}

void Ui::close_popup(Popup& popup) {
    const auto found = std::ranges::find(popups_, &popup);
    if (found == popups_.end()) {
        return;
    }
    popups_.erase(found);
    popup.open_ = false;
    popup.set_visible(false);
    if (popup.on_closed) {
        popup.on_closed();
    }
    queue_layout();
}

void Ui::close_all_popups() {
    while (!popups_.empty()) {
        close_popup(*popups_.back());
    }
}

bool Ui::has_open_popup() const noexcept {
    return !popups_.empty();
}

} // namespace voxel::ui
