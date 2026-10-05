#include "ui/ui_native.hpp"

#include <stdexcept>
#include <unordered_map>
#include <vector>

namespace voxel::ui::native {
namespace {

constexpr std::size_t first_note_capacity = 64;
constexpr std::size_t first_text_capacity = 4096;
constexpr std::size_t text_growth = 4;

static_assert(static_cast<std::uint32_t>(Key::tab) == 39);
static_assert(static_cast<std::uint32_t>(Key::escape) == 37);
static_assert(static_cast<std::uint32_t>(Key::enter) == 38);
static_assert(static_cast<std::uint32_t>(Key::space) == 40);
static_assert(static_cast<std::uint32_t>(Key::backspace) == 41);
static_assert(static_cast<std::uint32_t>(Key::delete_key) == 43);
static_assert(static_cast<std::uint32_t>(Key::home) == 44);
static_assert(static_cast<std::uint32_t>(Key::end) == 45);
static_assert(static_cast<std::uint32_t>(Key::left) == 48);
static_assert(static_cast<std::uint32_t>(Key::right) == 49);
static_assert(static_cast<std::uint32_t>(Key::up) == 50);
static_assert(static_cast<std::uint32_t>(Key::down) == 51);
static_assert(static_cast<std::uint32_t>(Key::a) == 1);
static_assert(static_cast<std::uint32_t>(MouseButton::left) == 0);

/** @brief Returns what is kept for every control that has anything. */
std::unordered_map<std::uint64_t, NodeData>& registry() {
    static std::unordered_map<std::uint64_t, NodeData> kept;
    return kept;
}

/** @brief Returns text from a pointer and a length. */
std::string_view text_from(const std::uint8_t* bytes,
                           std::uint64_t length) noexcept {
    return {reinterpret_cast<const char*>(bytes),
            static_cast<std::size_t>(length)};
}

/** @brief Raises the callback a notification stands for. */
void raise(const NoteWire& note, std::string_view text) {
    const auto found = registry().find(note.node);
    if (found == registry().end()) {
        return;
    }
    const NodeData& kept = found->second;
    switch (static_cast<NoteKind>(note.kind)) {
    case NoteKind::Pressed:
        if (kept.pressed) {
            kept.pressed();
        }
        break;
    case NoteKind::Toggled:
        if (kept.toggled) {
            kept.toggled(note.value != 0.0);
        }
        break;
    case NoteKind::ValueChanged:
        if (kept.value_changed) {
            kept.value_changed(note.value);
        }
        break;
    case NoteKind::TextChanged:
        if (kept.text_changed) {
            kept.text_changed(std::string{text});
        }
        break;
    case NoteKind::TextSubmitted:
        if (kept.text_submitted) {
            kept.text_submitted(std::string{text});
        }
        break;
    case NoteKind::TabChanged:
        if (kept.tab_changed) {
            kept.tab_changed(static_cast<std::size_t>(note.index));
        }
        break;
    case NoteKind::PopupClosed:
        if (kept.closed) {
            kept.closed();
        }
        break;
    case NoteKind::ItemSelected:
        if (kept.item_selected) {
            kept.item_selected(static_cast<std::size_t>(note.index));
        }
        break;
    case NoteKind::Resized:
        if (kept.resized) {
            kept.resized();
        }
        break;
    case NoteKind::FocusEntered:
        if (kept.focus_entered) {
            kept.focus_entered();
        }
        break;
    case NoteKind::FocusExited:
        if (kept.focus_exited) {
            kept.focus_exited();
        }
        break;
    case NoteKind::MouseEntered:
        if (kept.mouse_entered) {
            kept.mouse_entered();
        }
        break;
    case NoteKind::MouseExited:
        if (kept.mouse_exited) {
            kept.mouse_exited();
        }
        break;
    case NoteKind::Destroyed:
        registry().erase(note.node);
        break;
    }
}

/** @brief Returns whether notifications are being raised, which makes a
 * nested raise return at once. */
bool& raising_flag() noexcept {
    static bool raising = false;
    return raising;
}

/** @brief Takes notifications and raises their callbacks until none wait. */
void drain_notifications() {
    std::vector<NoteWire> notes(first_note_capacity);
    std::vector<std::uint8_t> text(first_text_capacity);
    while (true) {
        std::uint64_t remaining = 0;
        const std::uint64_t count = voxel_ui_take_notes(
            notes.data(), notes.size(), text.data(), text.size(), &remaining);
        if (count == 0) {
            if (remaining == 0) {
                return;
            }
            text.resize(text.size() * text_growth);
            continue;
        }
        std::size_t offset = 0;
        for (std::uint64_t index = 0; index < count; ++index) {
            const NoteWire& note = notes[static_cast<std::size_t>(index)];
            raise(note, text_from(text.data() + offset, note.text_length));
            offset += note.text_length;
        }
    }
}

} // namespace

StyleBoxWire to_wire(const StyleBox& style) noexcept {
    StyleBoxWire wire{};
    wire.texture = style.texture;
    float* f = wire.f;
    f[0] = static_cast<float>(style.kind);
    f[1] = style.color.r;
    f[2] = style.color.g;
    f[3] = style.color.b;
    f[4] = style.color.a;
    f[5] = style.border_color.r;
    f[6] = style.border_color.g;
    f[7] = style.border_color.b;
    f[8] = style.border_color.a;
    f[9] = style.border_width;
    f[10] = style.corner_radius;
    f[11] = style.content_margins.left;
    f[12] = style.content_margins.top;
    f[13] = style.content_margins.right;
    f[14] = style.content_margins.bottom;
    f[15] = style.expand_margins.left;
    f[16] = style.expand_margins.top;
    f[17] = style.expand_margins.right;
    f[18] = style.expand_margins.bottom;
    f[19] = style.texture_region.position.x;
    f[20] = style.texture_region.position.y;
    f[21] = style.texture_region.size.x;
    f[22] = style.texture_region.size.y;
    f[23] = style.texture_margins.left;
    f[24] = style.texture_margins.top;
    f[25] = style.texture_margins.right;
    f[26] = style.texture_margins.bottom;
    f[27] = style.vertical ? 1.0F : 0.0F;
    f[28] = style.thickness;
    f[29] = style.grow_begin;
    f[30] = style.grow_end;
    return wire;
}

StyleBox from_wire(const StyleBoxWire& wire) noexcept {
    const float* f = wire.f;
    StyleBox style;
    style.kind = static_cast<StyleBoxKind>(static_cast<std::uint8_t>(f[0]));
    style.color = {f[1], f[2], f[3], f[4]};
    style.border_color = {f[5], f[6], f[7], f[8]};
    style.border_width = f[9];
    style.corner_radius = f[10];
    style.content_margins = {f[11], f[12], f[13], f[14]};
    style.expand_margins = {f[15], f[16], f[17], f[18]};
    style.texture = wire.texture;
    style.texture_region = {{f[19], f[20]}, {f[21], f[22]}};
    style.texture_margins = {f[23], f[24], f[25], f[26]};
    style.vertical = f[27] != 0.0F;
    style.thickness = f[28];
    style.grow_begin = f[29];
    style.grow_end = f[30];
    return style;
}

Call::Call(UiOp op) noexcept {
    wire_.op = static_cast<std::uint32_t>(op);
}

Call::Call(UiOp op, std::uint64_t& id) noexcept : Call{op} {
    wire_.id = id;
}

Call::Call(UiOp op, const std::uint64_t& id) noexcept : Call{op} {
    wire_.id = id;
}

Call& Call::arg(std::uint64_t value) noexcept {
    wire_.arg = value;
    return *this;
}

Call& Call::arg2(std::uint64_t value) noexcept {
    wire_.arg2 = value;
    return *this;
}

Call& Call::v(std::size_t index, double value) noexcept {
    wire_.v[index] = value;
    return *this;
}

Call& Call::vec(Vec2 value) noexcept {
    wire_.v[0] = static_cast<double>(value.x);
    wire_.v[1] = static_cast<double>(value.y);
    return *this;
}

Call& Call::rect(const Rect2& value) noexcept {
    wire_.v[0] = static_cast<double>(value.position.x);
    wire_.v[1] = static_cast<double>(value.position.y);
    wire_.v[2] = static_cast<double>(value.size.x);
    wire_.v[3] = static_cast<double>(value.size.y);
    return *this;
}

Call& Call::color(Color4 value) noexcept {
    wire_.v[0] = static_cast<double>(value.r);
    wire_.v[1] = static_cast<double>(value.g);
    wire_.v[2] = static_cast<double>(value.b);
    wire_.v[3] = static_cast<double>(value.a);
    return *this;
}

Call& Call::text(std::string_view value) noexcept {
    wire_.text = reinterpret_cast<const std::uint8_t*>(value.data());
    wire_.text_length = value.size();
    return *this;
}

Call& Call::text2(std::string_view value) noexcept {
    wire_.text2 = reinterpret_cast<const std::uint8_t*>(value.data());
    wire_.text2_length = value.size();
    return *this;
}

Call& Call::style(StyleBoxWire& value) noexcept {
    wire_.style = &value;
    return *this;
}

Call& Call::output(std::uint8_t* buffer, std::size_t capacity) noexcept {
    wire_.output = buffer;
    wire_.output_capacity = capacity;
    return *this;
}

ResultWire Call::run() {
    ResultWire result{};
    if (voxel_ui_call(&wire_, &result) != 0) {
        throw std::runtime_error{"the user interface call failed"};
    }
    if (result.pending > 0) {
        raise_notifications();
    }
    return result;
}

std::string Call::run_text() {
    constexpr std::size_t first_capacity = 256;
    std::string text(first_capacity, '\0');
    output(reinterpret_cast<std::uint8_t*>(text.data()), text.size());
    ResultWire result = run();
    if (result.length > text.size()) {
        text.assign(static_cast<std::size_t>(result.length), '\0');
        output(reinterpret_cast<std::uint8_t*>(text.data()), text.size());
        result = run();
    }
    text.resize(static_cast<std::size_t>(result.length));
    return text;
}

std::uint64_t node_kind_code(Kind kind) noexcept {
    switch (kind) {
    case Kind::Control:
        return 0;
    case Kind::Panel:
        return 1;
    case Kind::Label:
        return 2;
    case Kind::TextureRect:
        return 3;
    case Kind::Button:
        return 4;
    case Kind::CheckBox:
        return 5;
    case Kind::ProgressBar:
        return 6;
    case Kind::Slider:
        return 7;
    case Kind::LineEdit:
        return 9;
    case Kind::BoxContainer:
        return 10;
    case Kind::VBoxContainer:
        return 11;
    case Kind::HBoxContainer:
        return 12;
    case Kind::MarginContainer:
        return 13;
    case Kind::CenterContainer:
        return 14;
    case Kind::PanelContainer:
        return 15;
    case Kind::GridContainer:
        return 16;
    case Kind::ScrollContainer:
        return 17;
    case Kind::TabContainer:
        return 18;
    case Kind::Popup:
        return 19;
    case Kind::PopupMenu:
        return 20;
    }
    return 0;
}

void raise_notifications() {
    bool& raising = raising_flag();
    if (raising) {
        return;
    }
    raising = true;
    try {
        drain_notifications();
    } catch (...) {
        raising = false;
        throw;
    }
    raising = false;
}

NodeData& node_data(std::uint64_t node) {
    return registry()[node];
}

} // namespace voxel::ui::native
