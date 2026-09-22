#include "tests/check.hpp"

#include <voxel/ui.hpp>
#include <voxel/ui_container.hpp>
#include <voxel/ui_scroll_container.hpp>
#include <voxel/ui_widgets.hpp>

namespace voxel::test {

void test_ui_layout() {
    {
        ui::Ui interface;
        interface.set_viewport_size({800.0F, 600.0F});
        auto& panel = interface.add<ui::Panel>();
        panel.set_anchors_and_offsets_preset(ui::LayoutPreset::FullRect);
        interface.update();
        VOXEL_CHECK(approx(panel.position(), Vec2{0.0F, 0.0F}));
        VOXEL_CHECK(approx(panel.size(), Vec2{800.0F, 600.0F}));
    }

    {
        ui::Ui interface;
        interface.set_viewport_size({800.0F, 600.0F});
        auto& panel = interface.add<ui::Panel>();
        panel.set_anchors_and_offsets_preset(ui::LayoutPreset::FullRect, 16.0F);
        interface.update();
        VOXEL_CHECK(approx(panel.position(), Vec2{16.0F, 16.0F}));
        VOXEL_CHECK(approx(panel.size(), Vec2{768.0F, 568.0F}));
    }

    {
        ui::Ui interface;
        interface.set_viewport_size({800.0F, 600.0F});
        auto& panel = interface.add<ui::Panel>();
        panel.set_custom_minimum_size({100.0F, 40.0F});
        panel.set_anchors_and_offsets_preset(ui::LayoutPreset::TopRight);
        interface.update();
        VOXEL_CHECK(approx(panel.position(), Vec2{700.0F, 0.0F}));
        VOXEL_CHECK(approx(panel.size(), Vec2{100.0F, 40.0F}));
    }

    {
        ui::Ui interface;
        interface.set_viewport_size({800.0F, 600.0F});
        auto& panel = interface.add<ui::Panel>();
        panel.set_custom_minimum_size({100.0F, 40.0F});
        panel.set_anchors_and_offsets_preset(ui::LayoutPreset::Center);
        interface.update();
        VOXEL_CHECK(approx(panel.position(), Vec2{350.0F, 280.0F}));
    }

    {
        ui::Ui interface;
        interface.set_viewport_size({400.0F, 300.0F});
        auto& box = interface.add<ui::VBoxContainer>();
        box.set_anchors_and_offsets_preset(ui::LayoutPreset::FullRect);
        box.add_constant_override("separation", 10.0F);
        auto& first = box.add<ui::Panel>();
        auto& second = box.add<ui::Panel>();
        first.set_custom_minimum_size({0.0F, 50.0F});
        second.set_custom_minimum_size({0.0F, 30.0F});
        second.set_v_size_flags(ui::SizeFlags::ExpandFill);
        interface.update();
        VOXEL_CHECK(approx(first.position(), Vec2{0.0F, 0.0F}));
        VOXEL_CHECK(approx(first.size(), Vec2{400.0F, 50.0F}));
        VOXEL_CHECK(approx(second.position(), Vec2{0.0F, 60.0F}));
        VOXEL_CHECK(approx(second.size(), Vec2{400.0F, 240.0F}));
    }

    {
        ui::Ui interface;
        interface.set_viewport_size({400.0F, 300.0F});
        auto& box = interface.add<ui::HBoxContainer>();
        box.set_anchors_and_offsets_preset(ui::LayoutPreset::FullRect);
        box.add_constant_override("separation", 0.0F);
        auto& first = box.add<ui::Panel>();
        auto& second = box.add<ui::Panel>();
        first.set_h_size_flags(ui::SizeFlags::ExpandFill);
        second.set_h_size_flags(ui::SizeFlags::ExpandFill);
        second.set_stretch_ratio(3.0F);
        interface.update();
        VOXEL_CHECK(approx(first.size().x, 100.0F));
        VOXEL_CHECK(approx(second.size().x, 300.0F));
        VOXEL_CHECK(approx(second.position().x, 100.0F));
    }

    {
        ui::Ui interface;
        interface.set_viewport_size({400.0F, 300.0F});
        auto& margin = interface.add<ui::MarginContainer>();
        margin.set_anchors_and_offsets_preset(ui::LayoutPreset::FullRect);
        margin.add_constant_override("margin_left", 10.0F);
        margin.add_constant_override("margin_top", 20.0F);
        margin.add_constant_override("margin_right", 30.0F);
        margin.add_constant_override("margin_bottom", 40.0F);
        auto& child = margin.add<ui::Panel>();
        interface.update();
        VOXEL_CHECK(approx(child.position(), Vec2{10.0F, 20.0F}));
        VOXEL_CHECK(approx(child.size(), Vec2{360.0F, 240.0F}));
    }

    {
        ui::Ui interface;
        interface.set_viewport_size({400.0F, 300.0F});
        auto& center = interface.add<ui::CenterContainer>();
        center.set_anchors_and_offsets_preset(ui::LayoutPreset::FullRect);
        auto& child = center.add<ui::Panel>();
        child.set_custom_minimum_size({100.0F, 60.0F});
        interface.update();
        VOXEL_CHECK(approx(child.position(), Vec2{150.0F, 120.0F}));
        VOXEL_CHECK(approx(child.size(), Vec2{100.0F, 60.0F}));
    }

    {
        ui::Ui interface;
        interface.set_viewport_size({400.0F, 300.0F});
        auto& grid = interface.add<ui::GridContainer>();
        grid.set_anchors_and_offsets_preset(ui::LayoutPreset::TopLeft);
        grid.set_columns(2);
        grid.add_constant_override("h_separation", 4.0F);
        grid.add_constant_override("v_separation", 6.0F);
        for (int index = 0; index < 4; ++index) {
            grid.add<ui::Panel>().set_custom_minimum_size({50.0F, 20.0F});
        }
        interface.update();
        VOXEL_CHECK(approx(grid.combined_minimum_size(), Vec2{104.0F, 46.0F}));
    }

    {
        ui::Ui interface;
        interface.set_viewport_size({400.0F, 300.0F});
        auto& box = interface.add<ui::VBoxContainer>();
        box.set_anchors_and_offsets_preset(ui::LayoutPreset::FullRect);
        auto& child = box.add<ui::Panel>();
        child.set_custom_minimum_size({10.0F, 10.0F});
        child.set_v_size_flags(ui::SizeFlags::None);
        child.set_h_size_flags(ui::SizeFlags::ShrinkCenter);
        interface.update();
        VOXEL_CHECK(approx(child.size(), Vec2{10.0F, 10.0F}));
        VOXEL_CHECK(approx(child.position().x, 195.0F));
    }

    {
        ui::Ui interface;
        interface.set_viewport_size({200.0F, 100.0F});
        auto& scroll = interface.add<ui::ScrollContainer>();
        scroll.set_anchors_and_offsets_preset(ui::LayoutPreset::FullRect);
        auto& content = scroll.add<ui::Panel>();
        content.set_custom_minimum_size({100.0F, 400.0F});
        interface.update();
        VOXEL_CHECK(scroll.vertical_bar().visible());
        VOXEL_CHECK(!scroll.horizontal_bar().visible());
        VOXEL_CHECK(approx(content.size().y, 400.0F));
        scroll.set_scroll({0.0F, 50.0F});
        interface.update();
        VOXEL_CHECK(approx(content.position().y, -50.0F));
    }

    {
        ui::Ui interface;
        interface.set_viewport_size({400.0F, 300.0F});
        auto& outer = interface.add<ui::VBoxContainer>();
        outer.set_anchors_and_offsets_preset(ui::LayoutPreset::FullRect);
        auto& inner = outer.add<ui::HBoxContainer>();
        inner.add_constant_override("separation", 0.0F);
        auto& leaf = inner.add<ui::Panel>();
        leaf.set_custom_minimum_size({80.0F, 25.0F});
        interface.update();
        VOXEL_CHECK(approx(inner.combined_minimum_size(), Vec2{80.0F, 25.0F}));
        VOXEL_CHECK(approx(outer.combined_minimum_size(), Vec2{80.0F, 25.0F}));
        leaf.set_custom_minimum_size({80.0F, 90.0F});
        VOXEL_CHECK(approx(outer.combined_minimum_size().y, 90.0F));
    }
}

} // namespace voxel::test
