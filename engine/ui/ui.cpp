#include "ui/ui_native.hpp"

#include <cstring>
#include <utility>
#include <voxel/ui.hpp>

namespace voxel::ui {
namespace {

using native::Call;
using native::UiOp;

constexpr std::uint64_t button_shift = 8;
constexpr std::uint64_t key_shift = 16;
constexpr std::uint64_t flag_shift = 24;
constexpr std::uint64_t flag_pressed = 1;
constexpr std::uint64_t flag_repeat = 2;
constexpr std::uint64_t flag_shift_key = 4;
constexpr std::uint64_t flag_control = 8;
constexpr std::uint64_t flag_alt = 16;

/** @brief Packs the kind, button, key and flags of an event into one integer.
 */
[[nodiscard]] std::uint64_t pack(const Event& event) noexcept {
    std::uint64_t flags = 0;
    flags |= event.pressed ? flag_pressed : 0;
    flags |= event.repeat ? flag_repeat : 0;
    flags |= event.shift ? flag_shift_key : 0;
    flags |= event.control ? flag_control : 0;
    flags |= event.alt ? flag_alt : 0;
    return static_cast<std::uint64_t>(event.kind) |
           (static_cast<std::uint64_t>(event.button) << button_shift) |
           (static_cast<std::uint64_t>(event.key) << key_shift) |
           (flags << flag_shift);
}

} // namespace

namespace {

/** @brief Appends a little-endian 32-bit value. */
void append_u32(std::string& out, std::uint32_t value) {
    for (std::uint32_t shift = 0; shift < 32; shift += 8) {
        out.push_back(static_cast<char>((value >> shift) & 0xFFU));
    }
}

/** @brief Appends length-prefixed bytes. */
void append_bytes(std::string& out, std::string_view value) {
    append_u32(out, static_cast<std::uint32_t>(value.size()));
    out.append(value);
}

/** @brief Appends a little-endian 32-bit float. */
void append_f32(std::string& out, float value) {
    std::uint32_t bits = 0;
    std::memcpy(&bits, &value, sizeof bits);
    append_u32(out, bits);
}

constexpr char number_tag = 0;
constexpr char text_tag = 1;
constexpr char color_tag = 2;
constexpr char list_tag = 3;

} // namespace

void Record::add_number(std::string_view key, double value) {
    append_bytes(bytes_, key);
    bytes_.push_back(number_tag);
    std::uint64_t bits = 0;
    std::memcpy(&bits, &value, sizeof bits);
    append_u32(bytes_, static_cast<std::uint32_t>(bits & 0xFFFFFFFFU));
    append_u32(bytes_, static_cast<std::uint32_t>(bits >> 32U));
}

void Record::add_text(const TextProperty& property) {
    append_bytes(bytes_, property.key);
    bytes_.push_back(text_tag);
    append_bytes(bytes_, property.value);
}

void Record::add_color(std::string_view key, Color4 value) {
    append_bytes(bytes_, key);
    bytes_.push_back(color_tag);
    append_f32(bytes_, value.r);
    append_f32(bytes_, value.g);
    append_f32(bytes_, value.b);
    append_f32(bytes_, value.a);
}

void Record::add_list(std::string_view key,
                      const std::vector<std::string>& values) {
    append_bytes(bytes_, key);
    bytes_.push_back(list_tag);
    append_u32(bytes_, static_cast<std::uint32_t>(values.size()));
    for (const std::string& value : values) {
        append_bytes(bytes_, value);
    }
}

const std::string& Record::bytes() const noexcept {
    return bytes_;
}

Ui::Ui() : theme_{default_theme()} {
    const native::ResultWire made = Call{UiOp::UiCreate}.arg(theme_->id_).run();
    id_ = made.id;
    root_ = Node{made.id2};
}

Ui::~Ui() {
    static_cast<void>(Call{UiOp::UiDestroy, id_}.run());
}

void Ui::enable_drawing(bool system_font) {
    static_cast<void>(
        Call{UiOp::UiEnableDrawing, id_}.arg(system_font ? 1 : 0).run());
}

void Ui::present(std::uint64_t renderer, std::uint32_t width,
                 std::uint32_t height) {
    static_cast<void>(Call{UiOp::UiPresent, id_}
                          .arg(renderer)
                          .v(0, static_cast<double>(width))
                          .v(1, static_cast<double>(height))
                          .run());
}

Node Ui::root() const noexcept {
    return root_;
}

Node Ui::add(Kind kind, bool vertical) const {
    return root_.add(kind, vertical);
}

Node Ui::create_component(std::string_view component) const {
    const Node made{Call{UiOp::CCreateComponent}.text(component).run().id};
    if (made) {
        static_cast<void>(
            Call{UiOp::CAddChild, root_.id()}.arg(made.id()).run());
    }
    return made;
}

void Ui::apply_record(Node control, std::string_view component,
                      const Record& record) const {
    static_cast<void>(Call{UiOp::CApplyRecord, control.id()}
                          .text(component)
                          .text2(record.bytes())
                          .run());
}

void Ui::set_theme(std::shared_ptr<Theme> theme) {
    theme_ = std::move(theme);
    static_cast<void>(
        Call{UiOp::UiSetTheme, id_}.arg(theme_ ? theme_->id_ : 0).run());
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
    static_cast<void>(Call{UiOp::UiSetViewport, id_}.rect(rect).run());
}

const Rect2& Ui::viewport_rect() const noexcept {
    return viewport_rect_;
}

void Ui::set_interactive(bool interactive) {
    if (interactive_ == interactive) {
        return;
    }
    interactive_ = interactive;
    static_cast<void>(
        Call{UiOp::UiSetInteractive, id_}.arg(interactive ? 1 : 0).run());
    if (!interactive_) {
        events_.clear();
    }
}

bool Ui::interactive() const noexcept {
    return interactive_;
}

void Ui::queue_layout() {
    static_cast<void>(Call{UiOp::UiQueueLayout, id_}.run());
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
        static_cast<void>(Call{UiOp::UiProcessEvent, id_}
                              .arg(pack(event))
                              .v(0, static_cast<double>(event.position.x))
                              .v(1, static_cast<double>(event.position.y))
                              .v(2, static_cast<double>(event.relative.x))
                              .v(3, static_cast<double>(event.relative.y))
                              .v(4, static_cast<double>(event.wheel.x))
                              .v(5, static_cast<double>(event.wheel.y))
                              .text(event.text)
                              .run());
    }
    static_cast<void>(Call{UiOp::UiFinishEvents, id_}.run());
}

void Ui::update() {
    static_cast<void>(Call{UiOp::UiUpdate, id_}.run());
}

void Ui::draw() {
    static_cast<void>(Call{UiOp::UiDraw, id_}.run());
}

DrawStats Ui::draw_stats() const {
    const native::ResultWire result = Call{UiOp::UiDrawStats, id_}.run();
    return {static_cast<std::size_t>(result.v[0]),
            static_cast<std::size_t>(result.v[1]),
            static_cast<std::size_t>(result.v[2])};
}

bool Ui::wants_mouse() const {
    return native::flag_of(Call{UiOp::UiState, id_}.run(), 0);
}

bool Ui::wants_keyboard() const {
    return native::flag_of(Call{UiOp::UiState, id_}.run(), 1);
}

Node Ui::focused() const {
    return Node{Call{UiOp::UiState, id_}.run().id2};
}

void Ui::set_focus(Node control) {
    static_cast<void>(Call{UiOp::UiSetFocus, id_}.arg(control.id()).run());
}

void Ui::focus_next() {
    static_cast<void>(Call{UiOp::UiFocusNext, id_}.run());
}

void Ui::focus_previous() {
    static_cast<void>(Call{UiOp::UiFocusPrevious, id_}.run());
}

void Ui::focus_direction(Side side) {
    static_cast<void>(Call{UiOp::UiFocusDirection, id_}
                          .arg(static_cast<std::uint64_t>(side))
                          .run());
}

Node Ui::hovered() const {
    return Node{Call{UiOp::UiState, id_}.run().id};
}

Node Ui::control_at(Vec2 position) const {
    return Node{Call{UiOp::UiControlAt, id_}.vec(position).run().id};
}

void Ui::close_all_popups() {
    static_cast<void>(Call{UiOp::UiCloseAllPopups, id_}.run());
}

bool Ui::has_open_popup() const {
    return native::flag_of(Call{UiOp::UiState, id_}.run(), 3);
}

} // namespace voxel::ui
