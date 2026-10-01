#include <algorithm>
#include <array>
#include <utility>
#include <voxel/ui.hpp>
#include <voxel/ui_control.hpp>

namespace voxel::ui {
namespace {

constexpr std::size_t max_type_depth = 8;

template <typename Value, typename Lookup>
/**
 * @brief Looks up a theme item for a control, trying its type variation and
 * theme types up each base chain. Searches the control's own theme and its
 * ancestors' themes before the Ui fallback theme.
 * @param lookup Callable taking a Theme and ThemeKey that returns a pointer to
 * the item or null.
 * @return The first matching item, or null.
 */
const Value* find_in_themes(const Control& control, std::string_view name,
                            Lookup lookup) {
    std::vector<std::string_view> types;
    if (!control.theme_type_variation().empty()) {
        types.push_back(control.theme_type_variation());
    }
    control.collect_theme_types(types);

    const Control* owner = &control;
    while (owner != nullptr) {
        const std::shared_ptr<Theme>& theme = owner->theme();
        if (theme) {
            for (std::string_view type : types) {
                std::string_view current = type;
                for (std::size_t depth = 0; depth < max_type_depth; ++depth) {
                    if (const Value* found =
                            lookup(*theme, ThemeKey{current, name});
                        found != nullptr) {
                        return found;
                    }
                    const std::string_view base = theme->type_base(current);
                    if (base.empty()) {
                        break;
                    }
                    current = base;
                }
            }
        }
        owner = owner->parent();
    }

    const Ui* ui = control.ui();
    if (ui == nullptr || !ui->theme()) {
        return nullptr;
    }
    const Theme& fallback = *ui->theme();
    for (std::string_view type : types) {
        std::string_view current = type;
        for (std::size_t depth = 0; depth < max_type_depth; ++depth) {
            if (const Value* found = lookup(fallback, ThemeKey{current, name});
                found != nullptr) {
                return found;
            }
            const std::string_view base = fallback.type_base(current);
            if (base.empty()) {
                break;
            }
            current = base;
        }
    }
    return nullptr;
}

} // namespace

PresetAnchors preset_anchors(LayoutPreset preset) noexcept {
    switch (preset) {
    case LayoutPreset::TopLeft:
        return {0.0F, 0.0F, 0.0F, 0.0F};
    case LayoutPreset::TopRight:
        return {1.0F, 0.0F, 1.0F, 0.0F};
    case LayoutPreset::BottomLeft:
        return {0.0F, 1.0F, 0.0F, 1.0F};
    case LayoutPreset::BottomRight:
        return {1.0F, 1.0F, 1.0F, 1.0F};
    case LayoutPreset::CenterLeft:
        return {0.0F, 0.5F, 0.0F, 0.5F};
    case LayoutPreset::CenterTop:
        return {0.5F, 0.0F, 0.5F, 0.0F};
    case LayoutPreset::CenterRight:
        return {1.0F, 0.5F, 1.0F, 0.5F};
    case LayoutPreset::CenterBottom:
        return {0.5F, 1.0F, 0.5F, 1.0F};
    case LayoutPreset::Center:
        return {0.5F, 0.5F, 0.5F, 0.5F};
    case LayoutPreset::LeftWide:
        return {0.0F, 0.0F, 0.0F, 1.0F};
    case LayoutPreset::TopWide:
        return {0.0F, 0.0F, 1.0F, 0.0F};
    case LayoutPreset::RightWide:
        return {1.0F, 0.0F, 1.0F, 1.0F};
    case LayoutPreset::BottomWide:
        return {0.0F, 1.0F, 1.0F, 1.0F};
    case LayoutPreset::VCenterWide:
        return {0.0F, 0.5F, 1.0F, 0.5F};
    case LayoutPreset::HCenterWide:
        return {0.5F, 0.0F, 0.5F, 1.0F};
    case LayoutPreset::FullRect:
        return {0.0F, 0.0F, 1.0F, 1.0F};
    }
    return {};
}

Control::Control() = default;

Control::~Control() {
    if (ui_ != nullptr) {
        ui_->forget(*this);
    }
}

Control& Control::add_child(std::unique_ptr<Control> child) {
    Control& reference = *child;
    children_.push_back(std::move(child));
    reference.attach(this, ui_);
    update_minimum_size();
    queue_layout();
    return reference;
}

std::unique_ptr<Control> Control::take_child(Control& child) {
    const auto found =
        std::ranges::find_if(children_, [&child](const auto& entry) {
            return entry.get() == &child;
        });
    if (found == children_.end()) {
        return nullptr;
    }
    std::unique_ptr<Control> owned = std::move(*found);
    children_.erase(found);
    owned->detach();
    update_minimum_size();
    queue_layout();
    return owned;
}

void Control::clear_children() {
    while (!children_.empty()) {
        std::unique_ptr<Control> owned = std::move(children_.back());
        children_.pop_back();
        owned->detach();
    }
    update_minimum_size();
    queue_layout();
}

std::span<const std::unique_ptr<Control>> Control::children() const noexcept {
    return children_;
}

Control* Control::parent() const noexcept {
    return parent_;
}

bool Control::is_ancestor_of(const Control& other) const noexcept {
    const Control* current = &other;
    while (current != nullptr) {
        if (current == this) {
            return true;
        }
        current = current->parent_;
    }
    return false;
}

Ui* Control::ui() const noexcept {
    return ui_;
}

void Control::set_name(std::string name) {
    name_ = std::move(name);
}

const std::string& Control::name() const noexcept {
    return name_;
}

Control* Control::find(std::string_view name) const {
    for (const std::unique_ptr<Control>& child : children_) {
        if (child->name_ == name) {
            return child.get();
        }
        if (Control* found = child->find(name); found != nullptr) {
            return found;
        }
    }
    return nullptr;
}

void Control::attach(Control* parent, Ui* ui) {
    parent_ = parent;
    propagate_ui(ui);
    propagate_theme_changed();
}

void Control::detach() {
    propagate_ui(nullptr);
    parent_ = nullptr;
}

void Control::propagate_ui(Ui* ui) {
    if (ui_ == ui) {
        return;
    }
    if (ui_ != nullptr) {
        ui_->forget(*this);
    }
    ui_ = ui;
    for (const std::unique_ptr<Control>& child : children_) {
        child->propagate_ui(ui);
    }
}

void Control::set_anchor(Side side, float value, bool keep_offset) {
    const auto index = static_cast<std::size_t>(side);
    const float previous = anchor_[index];
    anchor_[index] = std::clamp(value, 0.0F, 1.0F);
    if (keep_offset && parent_ != nullptr) {
        const float area =
            (index % 2 == 0) ? parent_->size_.x : parent_->size_.y;
        offset_[index] -= (anchor_[index] - previous) * area;
    }
    queue_layout();
}

float Control::anchor(Side side) const noexcept {
    return anchor_[static_cast<std::size_t>(side)];
}

void Control::set_offset(Side side, float value) {
    offset_[static_cast<std::size_t>(side)] = value;
    queue_layout();
}

float Control::offset(Side side) const noexcept {
    return offset_[static_cast<std::size_t>(side)];
}

void Control::set_anchors_preset(LayoutPreset preset, bool keep_offsets) {
    const PresetAnchors anchors = preset_anchors(preset);
    set_anchor(Side::Left, anchors.left, keep_offsets);
    set_anchor(Side::Top, anchors.top, keep_offsets);
    set_anchor(Side::Right, anchors.right, keep_offsets);
    set_anchor(Side::Bottom, anchors.bottom, keep_offsets);
}

void Control::set_offsets_preset(LayoutPreset preset, float margin) {
    const PresetAnchors anchors = preset_anchors(preset);
    const Vec2 minimum = combined_minimum_size();
    const Vec2 target = max(size_, minimum);

    const bool stretch_h = anchors.left != anchors.right;
    const bool stretch_v = anchors.top != anchors.bottom;

    if (stretch_h) {
        offset_[0] = margin;
        offset_[2] = -margin;
    } else if (anchors.left == 0.0F) {
        offset_[0] = margin;
        offset_[2] = margin + target.x;
    } else if (anchors.left == 1.0F) {
        offset_[0] = -margin - target.x;
        offset_[2] = -margin;
    } else {
        offset_[0] = -target.x * 0.5F;
        offset_[2] = target.x * 0.5F;
    }

    if (stretch_v) {
        offset_[1] = margin;
        offset_[3] = -margin;
    } else if (anchors.top == 0.0F) {
        offset_[1] = margin;
        offset_[3] = margin + target.y;
    } else if (anchors.top == 1.0F) {
        offset_[1] = -margin - target.y;
        offset_[3] = -margin;
    } else {
        offset_[1] = -target.y * 0.5F;
        offset_[3] = target.y * 0.5F;
    }
    queue_layout();
}

void Control::set_anchors_and_offsets_preset(LayoutPreset preset,
                                             float margin) {
    set_anchors_preset(preset, false);
    set_offsets_preset(preset, margin);
}

void Control::set_position(Vec2 position) {
    const Vec2 delta = position - position_;
    offset_[0] += delta.x;
    offset_[1] += delta.y;
    offset_[2] += delta.x;
    offset_[3] += delta.y;
    position_ = position;
    queue_layout();
}

void Control::set_size(Vec2 size) {
    const Vec2 target = max(size, combined_minimum_size());
    offset_[2] = offset_[0] + target.x;
    offset_[3] = offset_[1] + target.y;
    if (size_ != target) {
        size_ = target;
        resized();
        if (on_resized) {
            on_resized();
        }
    }
    queue_layout();
}

void Control::set_rect(const Rect2& rect) {
    const Vec2 target = max(rect.size, combined_minimum_size());
    position_ = rect.position;
    offset_[0] = rect.position.x;
    offset_[1] = rect.position.y;
    offset_[2] = rect.position.x + target.x;
    offset_[3] = rect.position.y + target.y;
    if (size_ != target) {
        size_ = target;
        resized();
        if (on_resized) {
            on_resized();
        }
    }
}

Vec2 Control::position() const noexcept {
    return position_;
}

Vec2 Control::size() const noexcept {
    return size_;
}

Rect2 Control::rect() const noexcept {
    return {position_, size_};
}

Vec2 Control::global_position() const noexcept {
    Vec2 result = position_;
    const Control* current = parent_;
    while (current != nullptr) {
        result = result + current->position_;
        current = current->parent_;
    }
    return result;
}

Rect2 Control::global_rect() const noexcept {
    return {global_position(), size_};
}

void Control::set_custom_minimum_size(Vec2 size) {
    if (custom_minimum_size_ == size) {
        return;
    }
    custom_minimum_size_ = size;
    update_minimum_size();
}

Vec2 Control::custom_minimum_size() const noexcept {
    return custom_minimum_size_;
}

Vec2 Control::combined_minimum_size() const {
    if (!minimum_size_valid_) {
        minimum_size_cache_ = max(custom_minimum_size_, get_minimum_size());
        minimum_size_valid_ = true;
    }
    return minimum_size_cache_;
}

void Control::invalidate_minimum_size() {
    minimum_size_valid_ = false;
}

void Control::update_minimum_size() {
    minimum_size_valid_ = false;
    Control* current = parent_;
    while (current != nullptr) {
        current->minimum_size_valid_ = false;
        current = current->parent_;
    }
    queue_layout();
}

void Control::set_h_size_flags(SizeFlags flags) {
    h_size_flags_ = flags;
    queue_layout();
}

void Control::set_v_size_flags(SizeFlags flags) {
    v_size_flags_ = flags;
    queue_layout();
}

SizeFlags Control::h_size_flags() const noexcept {
    return h_size_flags_;
}

SizeFlags Control::v_size_flags() const noexcept {
    return v_size_flags_;
}

void Control::set_stretch_ratio(float ratio) {
    stretch_ratio_ = std::max(ratio, 0.0F);
    queue_layout();
}

float Control::stretch_ratio() const noexcept {
    return stretch_ratio_;
}

void Control::set_h_grow_direction(GrowDirection direction) {
    h_grow_ = direction;
    queue_layout();
}

void Control::set_v_grow_direction(GrowDirection direction) {
    v_grow_ = direction;
    queue_layout();
}

void Control::set_visible(bool visible) {
    if (visible_ == visible) {
        return;
    }
    visible_ = visible;
    if (!visible && ui_ != nullptr) {
        ui_->forget(*this);
    }
    update_minimum_size();
}

bool Control::visible() const noexcept {
    return visible_;
}

bool Control::visible_in_tree() const noexcept {
    const Control* current = this;
    while (current != nullptr) {
        if (!current->visible_) {
            return false;
        }
        current = current->parent_;
    }
    return true;
}

void Control::set_clip_contents(bool clip) {
    clip_contents_ = clip;
}

bool Control::clip_contents() const noexcept {
    return clip_contents_;
}

void Control::set_modulate(Color4 modulate) {
    modulate_ = modulate;
}

Color4 Control::modulate() const noexcept {
    return modulate_;
}

Color4 Control::effective_modulate() const noexcept {
    Color4 result = modulate_;
    const Control* current = parent_;
    while (current != nullptr) {
        result = modulated(result, current->modulate_);
        current = current->parent_;
    }
    return result;
}

void Control::set_mouse_filter(MouseFilter filter) {
    mouse_filter_ = filter;
}

MouseFilter Control::mouse_filter() const noexcept {
    return mouse_filter_;
}

void Control::set_focus_mode(FocusMode mode) {
    focus_mode_ = mode;
    if (mode == FocusMode::None && has_focus()) {
        release_focus();
    }
}

FocusMode Control::focus_mode() const noexcept {
    return focus_mode_;
}

void Control::set_focus_neighbor(Side side, Control* neighbor) {
    focus_neighbor_[static_cast<std::size_t>(side)] = neighbor;
}

Control* Control::focus_neighbor(Side side) const noexcept {
    return focus_neighbor_[static_cast<std::size_t>(side)];
}

void Control::set_focus_next(Control* next) {
    focus_next_ = next;
}

void Control::set_focus_previous(Control* previous) {
    focus_previous_ = previous;
}

Control* Control::focus_next() const noexcept {
    return focus_next_;
}

Control* Control::focus_previous() const noexcept {
    return focus_previous_;
}

void Control::grab_focus() {
    if (ui_ != nullptr && focus_mode_ != FocusMode::None) {
        ui_->set_focus(this);
    }
}

void Control::release_focus() {
    if (ui_ != nullptr && has_focus()) {
        ui_->set_focus(nullptr);
    }
}

bool Control::has_focus() const noexcept {
    return ui_ != nullptr && ui_->focused() == this;
}

bool Control::hovered() const noexcept {
    return hovered_;
}

void Control::set_theme(std::shared_ptr<Theme> theme) {
    theme_ = std::move(theme);
    propagate_theme_changed();
}

const std::shared_ptr<Theme>& Control::theme() const noexcept {
    return theme_;
}

void Control::set_theme_type_variation(std::string type) {
    theme_type_variation_ = std::move(type);
    propagate_theme_changed();
}

const std::string& Control::theme_type_variation() const noexcept {
    return theme_type_variation_;
}

void Control::add_stylebox_override(std::string_view name, StyleBox value) {
    stylebox_overrides_.insert_or_assign(std::string{name}, value);
    notify_theme_changed();
}

void Control::add_color_override(std::string_view name, Color4 value) {
    color_overrides_.insert_or_assign(std::string{name}, value);
    notify_theme_changed();
}

void Control::add_constant_override(std::string_view name, float value) {
    constant_overrides_.insert_or_assign(std::string{name}, value);
    notify_theme_changed();
}

void Control::add_font_size_override(std::string_view name, float value) {
    font_size_overrides_.insert_or_assign(std::string{name}, value);
    notify_theme_changed();
}

void Control::clear_overrides() {
    stylebox_overrides_.clear();
    color_overrides_.clear();
    constant_overrides_.clear();
    font_size_overrides_.clear();
    notify_theme_changed();
}

void Control::notify_theme_changed() {
    theme_changed();
    update_minimum_size();
}

void Control::propagate_theme_changed() {
    notify_theme_changed();
    for (const std::unique_ptr<Control>& child : children_) {
        child->propagate_theme_changed();
    }
}

const StyleBox& Control::theme_stylebox(std::string_view name) const {
    static const StyleBox fallback{};
    const auto override_found = stylebox_overrides_.find(name);
    if (override_found != stylebox_overrides_.end()) {
        return override_found->second;
    }
    const StyleBox* found = find_in_themes<StyleBox>(
        *this, name,
        [](const Theme& theme, ThemeKey key) { return theme.stylebox(key); });
    return found == nullptr ? fallback : *found;
}

Color4 Control::theme_color(std::string_view name) const {
    const auto override_found = color_overrides_.find(name);
    if (override_found != color_overrides_.end()) {
        return override_found->second;
    }
    const Color4* found = find_in_themes<Color4>(
        *this, name,
        [](const Theme& theme, ThemeKey key) { return theme.color(key); });
    return found == nullptr ? Color4{} : *found;
}

float Control::theme_constant(std::string_view name) const {
    const auto override_found = constant_overrides_.find(name);
    if (override_found != constant_overrides_.end()) {
        return override_found->second;
    }
    const float* found = find_in_themes<float>(
        *this, name,
        [](const Theme& theme, ThemeKey key) { return theme.constant(key); });
    return found == nullptr ? 0.0F : *found;
}

float Control::theme_font_size(std::string_view name) const {
    const auto override_found = font_size_overrides_.find(name);
    if (override_found != font_size_overrides_.end()) {
        return override_found->second;
    }
    const float* found = find_in_themes<float>(
        *this, name,
        [](const Theme& theme, ThemeKey key) { return theme.font_size(key); });
    return found == nullptr ? 16.0F : *found;
}

const Canvas& Control::canvas() const {
    static const NullCanvas fallback;
    return ui_ == nullptr ? static_cast<const Canvas&>(fallback)
                          : ui_->canvas();
}

void Control::queue_layout() {
    if (ui_ != nullptr) {
        ui_->queue_layout();
    }
}

void Control::apply_anchors(Vec2 parent_size) {
    std::array<float, 4> edges{};
    for (std::size_t i = 0; i < 4; ++i) {
        const float area = (i % 2 == 0) ? parent_size.x : parent_size.y;
        edges.at(i) = offset_[i] + anchor_[i] * area;
    }

    Vec2 new_position{edges.at(0), edges.at(1)};
    Vec2 new_size{edges.at(2) - edges.at(0), edges.at(3) - edges.at(1)};
    const Vec2 minimum = combined_minimum_size();

    if (minimum.x > new_size.x) {
        if (h_grow_ == GrowDirection::Begin) {
            new_position.x += new_size.x - minimum.x;
        } else if (h_grow_ == GrowDirection::Both) {
            new_position.x += (new_size.x - minimum.x) * 0.5F;
        }
        new_size.x = minimum.x;
    }
    if (minimum.y > new_size.y) {
        if (v_grow_ == GrowDirection::Begin) {
            new_position.y += new_size.y - minimum.y;
        } else if (v_grow_ == GrowDirection::Both) {
            new_position.y += (new_size.y - minimum.y) * 0.5F;
        }
        new_size.y = minimum.y;
    }

    position_ = new_position;
    if (size_ != new_size) {
        size_ = new_size;
        resized();
        if (on_resized) {
            on_resized();
        }
    }
}

void Control::collect_theme_types(std::vector<std::string_view>& out) const {
    out.emplace_back("Control");
}

Vec2 Control::get_minimum_size() const {
    return {};
}

bool Control::top_level() const noexcept {
    return false;
}

bool Control::has_point(Vec2 local) const {
    return local.x >= 0.0F && local.y >= 0.0F && local.x < size_.x &&
           local.y < size_.y;
}

void Control::draw(Canvas& canvas) const {
    static_cast<void>(canvas);
}

bool Control::gui_input(const Event& event) {
    static_cast<void>(event);
    return false;
}

void Control::layout_children() {
    for (const std::unique_ptr<Control>& child : children_) {
        child->apply_anchors(size_);
    }
}

void Control::theme_changed() {}

void Control::resized() {}

void Control::focus_entered() {}

void Control::focus_exited() {}

void Control::mouse_entered() {}

void Control::mouse_exited() {}

} // namespace voxel::ui
