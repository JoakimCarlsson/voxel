#include "ui/ui_native.hpp"

#include <cstring>
#include <utility>
#include <voxel/ui_node.hpp>

namespace voxel::ui {
namespace {

using native::Call;
using native::UiOp;

constexpr std::uint64_t horizontal_axis = 0;
constexpr std::uint64_t vertical_axis = 1;
constexpr std::uint64_t number_value = 0;
constexpr std::uint64_t text_value = 1;
constexpr std::uint64_t color_value = 2;
constexpr std::uint64_t text_field = 0;
constexpr std::uint64_t tab_title_field = 2;
constexpr std::uint64_t separator_item = 1;
constexpr std::uint64_t checkable_item = 2;
constexpr std::uint64_t checked_item = 4;

/** @brief Returns the integer a side is named by. */
[[nodiscard]] std::uint64_t side_index(Side side) noexcept {
    return static_cast<std::uint64_t>(side);
}

} // namespace

PresetAnchors preset_anchors(LayoutPreset preset) noexcept {
    const native::ResultWire result =
        Call{UiOp::PPresetAnchors}
            .arg(static_cast<std::uint64_t>(preset))
            .run();
    return {static_cast<float>(result.v[0]), static_cast<float>(result.v[1]),
            static_cast<float>(result.v[2]), static_cast<float>(result.v[3])};
}

Node::Node(std::uint64_t id) noexcept : id_{id} {}

Node::operator bool() const noexcept {
    return id_ != 0;
}

std::uint64_t Node::id() const noexcept {
    return id_;
}

Node Node::add(Kind kind, bool vertical) const {
    const Node made{Call{UiOp::CCreate}
                        .arg(native::node_kind_code(kind))
                        .v(0, vertical ? 1.0 : 0.0)
                        .run()
                        .id};
    static_cast<void>(Call{UiOp::CAddChild, id_}.arg(made.id_).run());
    return made;
}

void Node::destroy() const {
    static_cast<void>(Call{UiOp::CDestroy, id_}.run());
}

void Node::set_parent(Node parent) const {
    static_cast<void>(Call{UiOp::CReparent, id_}.arg(parent.id_).run());
}

Node Node::parent() const {
    return Node{Call{UiOp::CParent, id_}.run().id};
}

std::vector<Node> Node::children() const {
    const std::string raw = Call{UiOp::CChildren, id_}.run_text();
    std::vector<Node> result;
    result.reserve(raw.size() / sizeof(std::uint64_t));
    for (std::size_t offset = 0; offset + sizeof(std::uint64_t) <= raw.size();
         offset += sizeof(std::uint64_t)) {
        std::uint64_t id = 0;
        std::memcpy(&id, raw.data() + offset, sizeof id);
        result.emplace_back(id);
    }
    return result;
}

bool Node::is_ancestor_of(Node other) const {
    return native::flag_of(Call{UiOp::CIsAncestor, id_}.arg(other.id_).run());
}

void Node::set_name(std::string_view name) const {
    static_cast<void>(Call{UiOp::CSetName, id_}.text(name).run());
}

std::string Node::name() const {
    return Call{UiOp::CGetName, id_}.run_text();
}

Node Node::find(std::string_view name) const {
    return Node{Call{UiOp::CFind, id_}.text(name).run().id};
}

void Node::set_anchor(Side side, float value, bool keep_offset) const {
    static_cast<void>(Call{UiOp::CSetAnchor, id_}
                          .arg(side_index(side))
                          .v(0, static_cast<double>(value))
                          .v(1, keep_offset ? 1.0 : 0.0)
                          .run());
}

float Node::anchor(Side side) const {
    return static_cast<float>(
        Call{UiOp::CGetAnchor, id_}.arg(side_index(side)).run().v[0]);
}

void Node::set_offset(Side side, float value) const {
    static_cast<void>(Call{UiOp::CSetOffset, id_}
                          .arg(side_index(side))
                          .v(0, static_cast<double>(value))
                          .run());
}

float Node::offset(Side side) const {
    return static_cast<float>(
        Call{UiOp::CGetOffset, id_}.arg(side_index(side)).run().v[0]);
}

void Node::set_anchors_preset(LayoutPreset preset, bool keep_offsets) const {
    static_cast<void>(Call{UiOp::CSetAnchorsPreset, id_}
                          .arg(static_cast<std::uint64_t>(preset))
                          .v(0, keep_offsets ? 1.0 : 0.0)
                          .run());
}

void Node::set_offsets_preset(LayoutPreset preset, float margin) const {
    static_cast<void>(Call{UiOp::CSetOffsetsPreset, id_}
                          .arg(static_cast<std::uint64_t>(preset))
                          .v(0, static_cast<double>(margin))
                          .run());
}

void Node::set_anchors_and_offsets_preset(LayoutPreset preset,
                                          float margin) const {
    static_cast<void>(Call{UiOp::CSetAnchorsAndOffsetsPreset, id_}
                          .arg(static_cast<std::uint64_t>(preset))
                          .v(0, static_cast<double>(margin))
                          .run());
}

void Node::set_position(Vec2 position) const {
    static_cast<void>(Call{UiOp::CSetPosition, id_}.vec(position).run());
}

void Node::set_size(Vec2 size) const {
    static_cast<void>(Call{UiOp::CSetSize, id_}.vec(size).run());
}

void Node::set_rect(const Rect2& rect) const {
    static_cast<void>(Call{UiOp::CSetRect, id_}.rect(rect).run());
}

Vec2 Node::position() const {
    return native::vec_of(Call{UiOp::CGetGeometry, id_}.run(), 0);
}

Vec2 Node::size() const {
    return native::vec_of(Call{UiOp::CGetGeometry, id_}.run(), 2);
}

Rect2 Node::rect() const {
    return native::rect_of(Call{UiOp::CGetGeometry, id_}.run());
}

Vec2 Node::global_position() const {
    return native::vec_of(Call{UiOp::CGetGeometry, id_}.run(), 4);
}

Rect2 Node::global_rect() const {
    const native::ResultWire result = Call{UiOp::CGetGeometry, id_}.run();
    return {native::vec_of(result, 4), native::vec_of(result, 2)};
}

bool Node::has_point(Vec2 local) const {
    const Vec2 extent = size();
    return local.x >= 0.0F && local.y >= 0.0F && local.x < extent.x &&
           local.y < extent.y;
}

void Node::set_custom_minimum_size(Vec2 size) const {
    static_cast<void>(Call{UiOp::CSetCustomMinimum, id_}.vec(size).run());
}

Vec2 Node::custom_minimum_size() const {
    return native::vec_of(Call{UiOp::CGetCustomMinimum, id_}.run());
}

Vec2 Node::combined_minimum_size() const {
    return native::vec_of(Call{UiOp::CGetCombinedMinimum, id_}.run());
}

void Node::update_minimum_size() const {
    static_cast<void>(Call{UiOp::CUpdateMinimum, id_}.run());
}

void Node::queue_layout() const {
    static_cast<void>(Call{UiOp::CQueueLayout, id_}.run());
}

void Node::set_h_size_flags(SizeFlags flags) const {
    static_cast<void>(Call{UiOp::CSetSizeFlags, id_}
                          .arg(horizontal_axis)
                          .v(0, static_cast<double>(flags))
                          .run());
}

void Node::set_v_size_flags(SizeFlags flags) const {
    static_cast<void>(Call{UiOp::CSetSizeFlags, id_}
                          .arg(vertical_axis)
                          .v(0, static_cast<double>(flags))
                          .run());
}

SizeFlags Node::h_size_flags() const {
    return static_cast<SizeFlags>(static_cast<std::uint8_t>(
        Call{UiOp::CGetSizeFlags, id_}.arg(horizontal_axis).run().v[0]));
}

SizeFlags Node::v_size_flags() const {
    return static_cast<SizeFlags>(static_cast<std::uint8_t>(
        Call{UiOp::CGetSizeFlags, id_}.arg(vertical_axis).run().v[0]));
}

void Node::set_stretch_ratio(float ratio) const {
    static_cast<void>(
        Call{UiOp::CSetStretch, id_}.v(0, static_cast<double>(ratio)).run());
}

float Node::stretch_ratio() const {
    return static_cast<float>(Call{UiOp::CGetStretch, id_}.run().v[0]);
}

void Node::set_h_grow_direction(GrowDirection direction) const {
    static_cast<void>(Call{UiOp::CSetGrow, id_}
                          .arg(horizontal_axis)
                          .v(0, static_cast<double>(direction))
                          .run());
}

void Node::set_v_grow_direction(GrowDirection direction) const {
    static_cast<void>(Call{UiOp::CSetGrow, id_}
                          .arg(vertical_axis)
                          .v(0, static_cast<double>(direction))
                          .run());
}

void Node::set_visible(bool visible) const {
    static_cast<void>(
        Call{UiOp::CSetVisible, id_}.v(0, visible ? 1.0 : 0.0).run());
}

bool Node::visible() const {
    return native::flag_of(Call{UiOp::CGetVisible, id_}.run(), 0);
}

bool Node::visible_in_tree() const {
    return native::flag_of(Call{UiOp::CGetVisible, id_}.run(), 1);
}

void Node::set_clip_contents(bool clip) const {
    static_cast<void>(Call{UiOp::CSetClip, id_}.v(0, clip ? 1.0 : 0.0).run());
}

bool Node::clip_contents() const {
    return native::flag_of(Call{UiOp::CGetClip, id_}.run());
}

void Node::set_modulate(Color4 modulate) const {
    static_cast<void>(Call{UiOp::CSetModulate, id_}.color(modulate).run());
}

Color4 Node::modulate() const {
    return native::color_of(Call{UiOp::CGetModulate, id_}.run(), 0);
}

Color4 Node::effective_modulate() const {
    return native::color_of(Call{UiOp::CGetModulate, id_}.run(), 4);
}

void Node::set_mouse_filter(MouseFilter filter) const {
    static_cast<void>(Call{UiOp::CSetMouseFilter, id_}
                          .arg(static_cast<std::uint64_t>(filter))
                          .run());
}

MouseFilter Node::mouse_filter() const {
    return static_cast<MouseFilter>(
        static_cast<std::uint8_t>(Call{UiOp::CGetMouseFilter, id_}.run().v[0]));
}

void Node::set_focus_mode(FocusMode mode) const {
    static_cast<void>(Call{UiOp::CSetFocusMode, id_}
                          .arg(static_cast<std::uint64_t>(mode))
                          .run());
}

FocusMode Node::focus_mode() const {
    return static_cast<FocusMode>(
        static_cast<std::uint8_t>(Call{UiOp::CGetFocusMode, id_}.run().v[0]));
}

void Node::set_focus_neighbor(Side side, Node neighbor) const {
    static_cast<void>(Call{UiOp::CSetFocusNeighbor, id_}
                          .arg(side_index(side))
                          .arg2(neighbor.id_)
                          .run());
}

Node Node::focus_neighbor(Side side) const {
    return Node{
        Call{UiOp::CGetFocusNeighbor, id_}.arg(side_index(side)).run().id};
}

void Node::set_focus_next(Node next) const {
    static_cast<void>(Call{UiOp::CSetFocusNext, id_}.arg2(next.id_).run());
}

void Node::set_focus_previous(Node previous) const {
    static_cast<void>(
        Call{UiOp::CSetFocusPrevious, id_}.arg2(previous.id_).run());
}

Node Node::focus_next() const {
    return Node{Call{UiOp::CGetFocusLinks, id_}.run().id};
}

Node Node::focus_previous() const {
    return Node{Call{UiOp::CGetFocusLinks, id_}.run().id2};
}

void Node::grab_focus() const {
    static_cast<void>(Call{UiOp::CGrabFocus, id_}.run());
}

void Node::release_focus() const {
    static_cast<void>(Call{UiOp::CReleaseFocus, id_}.run());
}

bool Node::has_focus() const {
    return native::flag_of(Call{UiOp::CGetFocusState, id_}.run(), 0);
}

bool Node::hovered() const {
    return native::flag_of(Call{UiOp::CGetFocusState, id_}.run(), 1);
}

void Node::set_theme(const std::shared_ptr<Theme>& theme) const {
    native::node_data(id_).theme = theme;
    static_cast<void>(
        Call{UiOp::CSetTheme, id_}.arg2(theme ? theme->id_ : 0).run());
}

std::shared_ptr<Theme> Node::theme() const {
    return native::node_data(id_).theme;
}

void Node::set_theme_type_variation(std::string_view type) const {
    static_cast<void>(Call{UiOp::CSetVariation, id_}.text(type).run());
}

void Node::add_stylebox_override(std::string_view name,
                                 const StyleBox& value) const {
    native::StyleBoxWire wire = native::to_wire(value);
    static_cast<void>(
        Call{UiOp::COverrideStylebox, id_}.text(name).style(wire).run());
}

void Node::add_color_override(std::string_view name, Color4 value) const {
    static_cast<void>(
        Call{UiOp::COverrideColor, id_}.text(name).color(value).run());
}

void Node::add_constant_override(std::string_view name, float value) const {
    static_cast<void>(Call{UiOp::COverrideConstant, id_}
                          .text(name)
                          .v(0, static_cast<double>(value))
                          .run());
}

void Node::add_font_size_override(std::string_view name, float value) const {
    static_cast<void>(Call{UiOp::COverrideFontSize, id_}
                          .text(name)
                          .v(0, static_cast<double>(value))
                          .run());
}

void Node::clear_overrides() const {
    static_cast<void>(Call{UiOp::CClearOverrides, id_}.run());
}

StyleBox Node::theme_stylebox(std::string_view name) const {
    native::StyleBoxWire wire{};
    static_cast<void>(
        Call{UiOp::CThemeStylebox, id_}.text(name).style(wire).run());
    return native::from_wire(wire);
}

Color4 Node::theme_color(std::string_view name) const {
    return native::color_of(Call{UiOp::CThemeColor, id_}.text(name).run());
}

float Node::theme_constant(std::string_view name) const {
    return static_cast<float>(
        Call{UiOp::CThemeConstant, id_}.text(name).run().v[0]);
}

float Node::theme_font_size(std::string_view name) const {
    return static_cast<float>(
        Call{UiOp::CThemeFontSize, id_}.text(name).run().v[0]);
}

bool Node::set(std::string_view key, double value) const {
    return native::flag_of(Call{UiOp::CSetProperty, id_}
                               .text(key)
                               .arg(number_value)
                               .v(0, value)
                               .run());
}

bool Node::set_flag(std::string_view key, bool value) const {
    return set(key, value ? 1.0 : 0.0);
}

bool Node::set(std::string_view key, std::string_view value) const {
    return native::flag_of(Call{UiOp::CSetProperty, id_}
                               .text(key)
                               .arg(text_value)
                               .text2(value)
                               .run());
}

bool Node::set(std::string_view key, Color4 value) const {
    return native::flag_of(Call{UiOp::CSetProperty, id_}
                               .text(key)
                               .arg(color_value)
                               .color(value)
                               .run());
}

double Node::number(std::string_view key) const {
    const native::ResultWire result =
        Call{UiOp::CGetProperty, id_}.text(key).run();
    return result.id == 1 ? result.v[0] : 0.0;
}

bool Node::flag(std::string_view key) const {
    return number(key) != 0.0;
}

std::string Node::text(std::string_view key) const {
    return Call{UiOp::CGetProperty, id_}.text(key).run_text();
}

void Node::set_text(std::string_view text) const {
    static_cast<void>(Call{UiOp::WSetText, id_}.text(text).run());
}

std::string Node::text() const {
    return Call{UiOp::WGetText, id_}.arg(text_field).run_text();
}

void Node::set_value(double value) const {
    static_cast<void>(set("value", value));
}

double Node::value() const {
    return number("value");
}

void Node::set_tab_title(std::size_t index, std::string_view title) const {
    static_cast<void>(
        Call{UiOp::WTabSetTitle, id_}.arg2(index).text(title).run());
}

std::string Node::tab_title(std::size_t index) const {
    return Call{UiOp::WGetText, id_}
        .arg(tab_title_field)
        .arg2(index)
        .run_text();
}

void Node::set_scroll(Vec2 scroll) const {
    static_cast<void>(Call{UiOp::WScrollSet, id_}.vec(scroll).run());
}

Vec2 Node::scroll() const {
    return native::vec_of(Call{UiOp::WScrollGet, id_}.run(), 2);
}

void Node::set_texture(TextureId texture, Vec2 size) const {
    static_cast<void>(
        Call{UiOp::WSetTexture, id_}.arg(texture).vec(size).run());
}

void Node::set_icon(TextureId icon, Vec2 size) const {
    static_cast<void>(Call{UiOp::WSetIcon, id_}.arg(icon).vec(size).run());
}

void Node::set_caret(std::size_t caret) const {
    static_cast<void>(Call{UiOp::WEditSetCaret, id_}.arg2(caret).run());
}

void Node::select_all() const {
    static_cast<void>(Call{UiOp::WEditSelectAll, id_}.run());
}

void Node::deselect() const {
    static_cast<void>(Call{UiOp::WEditDeselect, id_}.run());
}

void Node::add_item(std::string_view label, std::string_view shortcut) const {
    static_cast<void>(
        Call{UiOp::WMenuAdd, id_}.text(label).text2(shortcut).arg(0).run());
}

void Node::add_check_item(std::string_view label, bool checked) const {
    static_cast<void>(Call{UiOp::WMenuAdd, id_}
                          .text(label)
                          .arg(checkable_item | (checked ? checked_item : 0))
                          .run());
}

void Node::add_separator() const {
    static_cast<void>(Call{UiOp::WMenuAdd, id_}.arg(separator_item).run());
}

void Node::clear_items() const {
    static_cast<void>(Call{UiOp::WMenuClear, id_}.run());
}

void Node::set_item_disabled(std::size_t index, bool disabled) const {
    static_cast<void>(Call{UiOp::WMenuSetDisabled, id_}
                          .arg2(index)
                          .v(0, disabled ? 1.0 : 0.0)
                          .run());
}

void Node::set_item_checked(std::size_t index, bool checked) const {
    static_cast<void>(Call{UiOp::WMenuSetChecked, id_}
                          .arg2(index)
                          .v(0, checked ? 1.0 : 0.0)
                          .run());
}

bool Node::item_checked(std::size_t index) const {
    return native::flag_of(Call{UiOp::WMenuGet, id_}.arg2(index).run(), 1);
}

void Node::popup_at(Vec2 position) const {
    static_cast<void>(Call{UiOp::CPopup, id_}.arg(0).vec(position).run());
}

void Node::close() const {
    static_cast<void>(Call{UiOp::CPopup, id_}.arg(1).run());
}

void Node::on_pressed(std::function<void()> callback) const {
    native::node_data(id_).pressed = std::move(callback);
}

void Node::on_toggled(std::function<void(bool)> callback) const {
    native::node_data(id_).toggled = std::move(callback);
}

void Node::on_value_changed(std::function<void(double)> callback) const {
    native::node_data(id_).value_changed = std::move(callback);
}

void Node::on_text_changed(
    std::function<void(const std::string&)> callback) const {
    native::node_data(id_).text_changed = std::move(callback);
}

void Node::on_text_submitted(
    std::function<void(const std::string&)> callback) const {
    native::node_data(id_).text_submitted = std::move(callback);
}

void Node::on_tab_changed(std::function<void(std::size_t)> callback) const {
    native::node_data(id_).tab_changed = std::move(callback);
}

void Node::on_closed(std::function<void()> callback) const {
    native::node_data(id_).closed = std::move(callback);
}

void Node::on_item_selected(std::function<void(std::size_t)> callback) const {
    native::node_data(id_).item_selected = std::move(callback);
}

void Node::on_resized(std::function<void()> callback) const {
    native::node_data(id_).resized = std::move(callback);
}

void Node::on_focus_entered(std::function<void()> callback) const {
    native::node_data(id_).focus_entered = std::move(callback);
}

void Node::on_focus_exited(std::function<void()> callback) const {
    native::node_data(id_).focus_exited = std::move(callback);
}

void Node::on_mouse_entered(std::function<void()> callback) const {
    native::node_data(id_).mouse_entered = std::move(callback);
}

void Node::on_mouse_exited(std::function<void()> callback) const {
    native::node_data(id_).mouse_exited = std::move(callback);
}

} // namespace voxel::ui
