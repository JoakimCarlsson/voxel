#include "tests/check.hpp"

#include <voxel/ui.hpp>

namespace voxel::test {

void test_ui_theme() {
    {
        ui::Ui interface;
        const ui::Node button = interface.add(ui::Kind::Button);
        button.set_text("Play");
        VOXEL_CHECK(button.theme_stylebox("normal").kind ==
                    ui::StyleBoxKind::Flat);
        VOXEL_CHECK(button.theme_font_size("font_size") > 0.0F);
    }

    {
        ui::Ui interface;
        const ui::Node button = interface.add(ui::Kind::Button);
        button.set_text("Play");
        button.add_color_override("font_color", ui::Color4{1.0F, 0.0F, 0.0F});
        VOXEL_CHECK(approx(button.theme_color("font_color").r, 1.0F));
        VOXEL_CHECK(approx(button.theme_color("font_color").g, 0.0F));
        button.clear_overrides();
        VOXEL_CHECK(!approx(button.theme_color("font_color").g, 0.0F));
    }

    {
        ui::Ui interface;
        auto theme = std::make_shared<ui::Theme>();
        theme->set_constant({"BoxContainer", "separation"}, 21.0F);
        const ui::Node root = interface.add(ui::Kind::VBoxContainer);
        root.set_theme(theme);
        const ui::Node nested = root.add(ui::Kind::VBoxContainer);
        VOXEL_CHECK(approx(nested.theme_constant("separation"), 21.0F));
        VOXEL_CHECK(approx(root.theme_constant("separation"), 21.0F));
    }

    {
        ui::Ui interface;
        auto theme = std::make_shared<ui::Theme>();
        theme->set_type_base({"DangerButton", "Button"});
        theme->set_color({"DangerButton", "font_color"},
                         ui::Color4{1.0F, 0.2F, 0.2F});
        const ui::Node button = interface.add(ui::Kind::Button);
        button.set_text("Delete");
        button.set_theme(theme);
        button.set_theme_type_variation("DangerButton");
        VOXEL_CHECK(approx(button.theme_color("font_color").g, 0.2F));
        VOXEL_CHECK(button.theme_stylebox("normal").kind ==
                    ui::StyleBoxKind::Flat);
    }

    {
        ui::StyleBox style = ui::flat_style(
            ui::Color4{}, 0.0F, ui::Margins{4.0F, 3.0F, 6.0F, 5.0F});
        VOXEL_CHECK(approx(style.minimum_size(), Vec2{10.0F, 8.0F}));
        const Rect2 content =
            style.content_rect(Rect2{{0.0F, 0.0F}, {100.0F, 50.0F}});
        VOXEL_CHECK(approx(content.position, Vec2{4.0F, 3.0F}));
        VOXEL_CHECK(approx(content.size, Vec2{90.0F, 42.0F}));
    }

    {
        ui::Ui interface;
        const ui::Node label = interface.add(ui::Kind::Label);
        label.set_text("hello");
        const Vec2 minimum = label.combined_minimum_size();
        VOXEL_CHECK(minimum.x > 0.0F);
        VOXEL_CHECK(minimum.y > 0.0F);
        label.set_text("hello world");
        VOXEL_CHECK(label.combined_minimum_size().x > minimum.x);
    }

    {
        ui::Ui interface;
        interface.set_theme(std::make_shared<ui::Theme>());
        const ui::Node label = interface.add(ui::Kind::Label);
        label.set_text("x");
        VOXEL_CHECK(approx(label.theme_constant("line_spacing"), 0.0F));
    }
}

} // namespace voxel::test
