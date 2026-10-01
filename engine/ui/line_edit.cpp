#include <algorithm>
#include <utility>
#include <voxel/ui_line_edit.hpp>

namespace voxel::ui {
namespace {

/** @brief Reports whether @p value is a UTF-8 continuation byte. */
bool is_continuation(char value) {
    return (static_cast<unsigned char>(value) & 0xC0U) == 0x80U;
}

/** @brief Counts the characters shown before byte @p index, one per code point
 * when @p secret masks the text, otherwise the clamped byte index. */
std::size_t displayed_length(std::string_view text, std::size_t index,
                             bool secret) {
    const std::size_t limit = std::min(index, text.size());
    if (!secret) {
        return limit;
    }
    std::size_t count = 0;
    for (std::size_t position = 0; position < limit; ++position) {
        if (!is_continuation(text[position])) {
            ++count;
        }
    }
    return count;
}

} // namespace

LineEdit::LineEdit() {
    set_focus_mode(FocusMode::All);
    set_mouse_filter(MouseFilter::Stop);
    set_clip_contents(true);
}

void LineEdit::collect_theme_types(std::vector<std::string_view>& out) const {
    out.emplace_back("LineEdit");
    Control::collect_theme_types(out);
}

std::string LineEdit::displayed() const {
    if (!secret_) {
        return text_;
    }
    return std::string(displayed_length(text_, text_.size(), true), '*');
}

std::size_t LineEdit::previous_index(std::size_t index) const {
    if (index == 0) {
        return 0;
    }
    std::size_t result = index - 1;
    while (result > 0 && is_continuation(text_[result])) {
        --result;
    }
    return result;
}

std::size_t LineEdit::next_index(std::size_t index) const {
    if (index >= text_.size()) {
        return text_.size();
    }
    std::size_t result = index + 1;
    while (result < text_.size() && is_continuation(text_[result])) {
        ++result;
    }
    return result;
}

std::size_t LineEdit::index_at(float x) const {
    const float font_size = theme_font_size("font_size");
    const Canvas& target = canvas();
    const std::string shown = displayed();
    const Rect2 content =
        theme_stylebox("normal").content_rect(Rect2{{}, size()});
    const float origin = content.position.x - scroll_;

    std::size_t best = 0;
    float best_distance = std::abs(x - origin);
    std::size_t index = 0;
    while (index < text_.size()) {
        index = next_index(index);
        const std::string_view prefix = std::string_view{shown}.substr(
            0, displayed_length(text_, index, secret_));
        const float position =
            origin + target.measure_text(prefix, font_size).x;
        const float distance = std::abs(x - position);
        if (distance < best_distance) {
            best_distance = distance;
            best = index;
        }
    }
    return best;
}

std::size_t LineEdit::selection_begin() const noexcept {
    return std::min(caret_, selection_anchor_);
}

std::size_t LineEdit::selection_end() const noexcept {
    return std::max(caret_, selection_anchor_);
}

bool LineEdit::has_selection() const noexcept {
    return selecting_ && caret_ != selection_anchor_;
}

void LineEdit::select_all() {
    selection_anchor_ = 0;
    caret_ = text_.size();
    selecting_ = true;
}

void LineEdit::deselect() {
    selecting_ = false;
    selection_anchor_ = caret_;
}

void LineEdit::erase_selection() {
    if (!has_selection()) {
        return;
    }
    const std::size_t begin = selection_begin();
    const std::size_t end = selection_end();
    text_.erase(begin, end - begin);
    caret_ = begin;
    deselect();
}

void LineEdit::insert(std::string_view value) {
    if (!editable_) {
        return;
    }
    erase_selection();
    if (max_length_ > 0 && text_.size() + value.size() > max_length_) {
        const std::size_t room =
            max_length_ - std::min(max_length_, text_.size());
        if (room == 0) {
            return;
        }
        value = value.substr(0, room);
    }
    text_.insert(caret_, value);
    caret_ += value.size();
    deselect();
    changed();
}

void LineEdit::changed() {
    update_scroll();
    if (on_text_changed) {
        on_text_changed(text_);
    }
}

void LineEdit::update_scroll() {
    const float font_size = theme_font_size("font_size");
    const Canvas& target = canvas();
    const std::string shown = displayed();
    const Rect2 content =
        theme_stylebox("normal").content_rect(Rect2{{}, size()});
    const std::string_view prefix = std::string_view{shown}.substr(
        0, displayed_length(text_, caret_, secret_));
    const float caret_x = target.measure_text(prefix, font_size).x;
    if (caret_x - scroll_ > content.size.x) {
        scroll_ = caret_x - content.size.x;
    }
    if (caret_x - scroll_ < 0.0F) {
        scroll_ = caret_x;
    }
    const float width = target.measure_text(shown, font_size).x;
    scroll_ = std::clamp(scroll_, 0.0F, std::max(width - content.size.x, 0.0F));
}

void LineEdit::set_text(std::string text) {
    text_ = std::move(text);
    caret_ = text_.size();
    deselect();
    update_scroll();
}

const std::string& LineEdit::text() const noexcept {
    return text_;
}

void LineEdit::set_placeholder(std::string placeholder) {
    placeholder_ = std::move(placeholder);
}

const std::string& LineEdit::placeholder() const noexcept {
    return placeholder_;
}

void LineEdit::set_editable(bool editable) {
    editable_ = editable;
}

bool LineEdit::editable() const noexcept {
    return editable_;
}

void LineEdit::set_secret(bool secret) {
    secret_ = secret;
}

bool LineEdit::secret() const noexcept {
    return secret_;
}

void LineEdit::set_max_length(std::size_t length) {
    max_length_ = length;
}

void LineEdit::set_caret(std::size_t caret) {
    caret_ = std::min(caret, text_.size());
    update_scroll();
}

std::size_t LineEdit::caret() const noexcept {
    return caret_;
}

Vec2 LineEdit::get_minimum_size() const {
    const float font_size = theme_font_size("font_size");
    const Vec2 line{theme_constant("minimum_width"),
                    canvas().metrics(font_size).line_height};
    return line + theme_stylebox("normal").content_margins.size();
}

void LineEdit::draw(Canvas& canvas) const {
    const Color4 tint = effective_modulate();
    const Rect2 area{{}, size()};
    const std::string_view style =
        !editable_ ? "read_only" : (has_focus() ? "focus" : "normal");
    theme_stylebox(style).draw(canvas, area, tint);

    const StyleBox& frame = theme_stylebox("normal");
    const Rect2 content = frame.content_rect(area);
    const float font_size = theme_font_size("font_size");
    const std::string shown = displayed();
    const float line_height = canvas.metrics(font_size).line_height;
    const float baseline =
        content.position.y + (content.size.y - line_height) * 0.5F;

    canvas.push_clip(Rect2{canvas.offset() + content.position, content.size});

    if (shown.empty() && !placeholder_.empty()) {
        canvas.draw_text({content.position.x, baseline}, placeholder_,
                         font_size,
                         modulated(theme_color("placeholder_color"), tint));
    }

    if (has_selection()) {
        const std::string_view before = std::string_view{shown}.substr(
            0, displayed_length(text_, selection_begin(), secret_));
        const std::string_view through = std::string_view{shown}.substr(
            0, displayed_length(text_, selection_end(), secret_));
        const float from = canvas.measure_text(before, font_size).x;
        const float to = canvas.measure_text(through, font_size).x;
        canvas.fill_rect(Rect2{{content.position.x + from - scroll_, baseline},
                               {to - from, line_height}},
                         modulated(theme_color("selection_color"), tint));
    }

    canvas.draw_text({content.position.x - scroll_, baseline}, shown, font_size,
                     modulated(theme_color("font_color"), tint));

    if (has_focus() && editable_) {
        const std::string_view prefix = std::string_view{shown}.substr(
            0, displayed_length(text_, caret_, secret_));
        const float caret_x = canvas.measure_text(prefix, font_size).x;
        canvas.fill_rect(
            Rect2{{content.position.x + caret_x - scroll_, baseline},
                  {std::max(theme_constant("caret_width"), 1.0F), line_height}},
            modulated(theme_color("caret_color"), tint));
    }

    canvas.pop_clip();
}

void LineEdit::focus_entered() {
    update_scroll();
}

void LineEdit::focus_exited() {
    deselect();
    dragging_ = false;
}

void LineEdit::resized() {
    update_scroll();
}

bool LineEdit::gui_input(const Event& event) {
    switch (event.kind) {
    case EventKind::MouseButton: {
        if (event.button != MouseButton::left) {
            return false;
        }
        if (event.pressed) {
            grab_focus();
            caret_ = index_at(event.local.x);
            selection_anchor_ = caret_;
            selecting_ = true;
            dragging_ = true;
            update_scroll();
        } else {
            dragging_ = false;
            if (caret_ == selection_anchor_) {
                deselect();
            }
        }
        return true;
    }
    case EventKind::MouseMotion: {
        if (!dragging_) {
            return false;
        }
        caret_ = index_at(event.local.x);
        update_scroll();
        return true;
    }
    case EventKind::Text: {
        if (!editable_ || !has_focus()) {
            return false;
        }
        insert(event.text);
        return true;
    }
    case EventKind::Key: {
        if (!event.pressed || !has_focus()) {
            return false;
        }
        switch (event.key) {
        case Key::left: {
            const std::size_t target = previous_index(caret_);
            if (!event.shift) {
                caret_ = has_selection() ? selection_begin() : target;
                deselect();
            } else {
                if (!selecting_) {
                    selection_anchor_ = caret_;
                    selecting_ = true;
                }
                caret_ = target;
            }
            update_scroll();
            return true;
        }
        case Key::right: {
            const std::size_t target = next_index(caret_);
            if (!event.shift) {
                caret_ = has_selection() ? selection_end() : target;
                deselect();
            } else {
                if (!selecting_) {
                    selection_anchor_ = caret_;
                    selecting_ = true;
                }
                caret_ = target;
            }
            update_scroll();
            return true;
        }
        case Key::home:
            caret_ = 0;
            if (!event.shift) {
                deselect();
            }
            update_scroll();
            return true;
        case Key::end:
            caret_ = text_.size();
            if (!event.shift) {
                deselect();
            }
            update_scroll();
            return true;
        case Key::backspace: {
            if (!editable_) {
                return true;
            }
            if (has_selection()) {
                erase_selection();
            } else if (caret_ > 0) {
                const std::size_t target = previous_index(caret_);
                text_.erase(target, caret_ - target);
                caret_ = target;
            }
            deselect();
            changed();
            return true;
        }
        case Key::delete_key: {
            if (!editable_) {
                return true;
            }
            if (has_selection()) {
                erase_selection();
            } else if (caret_ < text_.size()) {
                const std::size_t target = next_index(caret_);
                text_.erase(caret_, target - caret_);
            }
            deselect();
            changed();
            return true;
        }
        case Key::a:
            if (event.control) {
                select_all();
                return true;
            }
            return false;
        case Key::enter:
            if (on_text_submitted) {
                on_text_submitted(text_);
            }
            return true;
        case Key::escape:
            release_focus();
            return true;
        default:
            return false;
        }
    }
    case EventKind::MouseWheel:
        return false;
    }
    return false;
}

} // namespace voxel::ui
