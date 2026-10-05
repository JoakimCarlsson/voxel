#include "ui/ui_native.hpp"

#include <voxel/ui_theme.hpp>

namespace voxel::ui {

Vec2 StyleBox::minimum_size() const noexcept {
    native::StyleBoxWire wire = native::to_wire(*this);
    return native::vec_of(
        native::Call{native::UiOp::SMinimumSize}.style(wire).run());
}

Rect2 StyleBox::content_rect(const Rect2& rect) const noexcept {
    native::StyleBoxWire wire = native::to_wire(*this);
    return native::rect_of(
        native::Call{native::UiOp::SContentRect}.style(wire).rect(rect).run());
}

StyleBox flat_style(Color4 color, float corner_radius, Margins content) {
    StyleBox style;
    style.kind = StyleBoxKind::Flat;
    style.color = color;
    style.corner_radius = corner_radius;
    style.content_margins = content;
    return style;
}

StyleBox empty_style(Margins content) {
    StyleBox style;
    style.kind = StyleBoxKind::Empty;
    style.content_margins = content;
    return style;
}

Theme::Theme() : id_{native::Call{native::UiOp::TCreate}.arg(0).run().id} {}

Theme::Theme(BuiltinTheme builtin)
    : id_{native::Call{native::UiOp::TCreate}.arg(1).run().id} {
    static_cast<void>(builtin);
}

Theme::~Theme() {
    static_cast<void>(native::Call{native::UiOp::TDestroy, id_}.run());
}

void Theme::set_stylebox(ThemeKey key, const StyleBox& value) {
    native::StyleBoxWire wire = native::to_wire(value);
    static_cast<void>(native::Call{native::UiOp::TSetStylebox, id_}
                          .text(key.type)
                          .text2(key.name)
                          .style(wire)
                          .run());
}

void Theme::set_color(ThemeKey key, Color4 value) {
    static_cast<void>(native::Call{native::UiOp::TSetColor, id_}
                          .text(key.type)
                          .text2(key.name)
                          .color(value)
                          .run());
}

void Theme::set_constant(ThemeKey key, float value) {
    static_cast<void>(native::Call{native::UiOp::TSetConstant, id_}
                          .text(key.type)
                          .text2(key.name)
                          .v(0, static_cast<double>(value))
                          .run());
}

void Theme::set_font_size(ThemeKey key, float value) {
    static_cast<void>(native::Call{native::UiOp::TSetFontSize, id_}
                          .text(key.type)
                          .text2(key.name)
                          .v(0, static_cast<double>(value))
                          .run());
}

void Theme::set_type_base(ThemeKey inheritance) {
    static_cast<void>(native::Call{native::UiOp::TSetTypeBase, id_}
                          .text(inheritance.type)
                          .text2(inheritance.name)
                          .run());
}

std::optional<StyleBox> Theme::stylebox(ThemeKey key) const {
    native::StyleBoxWire wire{};
    const native::ResultWire result =
        native::Call{native::UiOp::TGetStylebox, id_}
            .text(key.type)
            .text2(key.name)
            .style(wire)
            .run();
    if (result.id == 0) {
        return std::nullopt;
    }
    return native::from_wire(wire);
}

std::optional<Color4> Theme::color(ThemeKey key) const {
    const native::ResultWire result = native::Call{native::UiOp::TGetColor, id_}
                                          .text(key.type)
                                          .text2(key.name)
                                          .run();
    if (result.id == 0) {
        return std::nullopt;
    }
    return native::color_of(result);
}

std::optional<float> Theme::constant(ThemeKey key) const {
    const native::ResultWire result =
        native::Call{native::UiOp::TGetConstant, id_}
            .text(key.type)
            .text2(key.name)
            .run();
    if (result.id == 0) {
        return std::nullopt;
    }
    return static_cast<float>(result.v[0]);
}

std::optional<float> Theme::font_size(ThemeKey key) const {
    const native::ResultWire result =
        native::Call{native::UiOp::TGetFontSize, id_}
            .text(key.type)
            .text2(key.name)
            .run();
    if (result.id == 0) {
        return std::nullopt;
    }
    return static_cast<float>(result.v[0]);
}

std::string Theme::type_base(std::string_view type) const {
    return native::Call{native::UiOp::TGetTypeBase, id_}.text(type).run_text();
}

bool Theme::has_type(std::string_view type) const {
    return native::flag_of(
        native::Call{native::UiOp::THasType, id_}.text(type).run());
}

void Theme::clear() {
    static_cast<void>(native::Call{native::UiOp::TClear, id_}.run());
}

std::shared_ptr<Theme> default_theme() {
    return std::make_shared<Theme>(BuiltinTheme{});
}

} // namespace voxel::ui
