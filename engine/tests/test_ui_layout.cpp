#include "tests/check.hpp"

#include <voxel/ui.hpp>

namespace voxel::test {

void test_ui_layout() {
    {
        ui::Ui interface;
        interface.set_viewport_size({800.0F, 600.0F});
        const ui::Node panel = interface.add(ui::Kind::Panel);
        panel.set_anchors_and_offsets_preset(ui::LayoutPreset::FullRect);
        interface.update();
        VOXEL_CHECK(approx(panel.position(), Vec2{0.0F, 0.0F}));
        VOXEL_CHECK(approx(panel.size(), Vec2{800.0F, 600.0F}));
    }

    {
        ui::Ui interface;
        interface.set_viewport_size({800.0F, 600.0F});
        const ui::Node panel = interface.add(ui::Kind::Panel);
        panel.set_anchors_and_offsets_preset(ui::LayoutPreset::FullRect, 16.0F);
        interface.update();
        VOXEL_CHECK(approx(panel.position(), Vec2{16.0F, 16.0F}));
        VOXEL_CHECK(approx(panel.size(), Vec2{768.0F, 568.0F}));
    }

    {
        ui::Ui interface;
        interface.set_viewport_size({800.0F, 600.0F});
        const ui::Node panel = interface.add(ui::Kind::Panel);
        panel.set_custom_minimum_size({100.0F, 40.0F});
        panel.set_anchors_and_offsets_preset(ui::LayoutPreset::TopRight);
        interface.update();
        VOXEL_CHECK(approx(panel.position(), Vec2{700.0F, 0.0F}));
        VOXEL_CHECK(approx(panel.size(), Vec2{100.0F, 40.0F}));
    }

    {
        ui::Ui interface;
        interface.set_viewport_size({800.0F, 600.0F});
        const ui::Node panel = interface.add(ui::Kind::Panel);
        panel.set_custom_minimum_size({100.0F, 40.0F});
        panel.set_anchors_and_offsets_preset(ui::LayoutPreset::Center);
        interface.update();
        VOXEL_CHECK(approx(panel.position(), Vec2{350.0F, 280.0F}));
    }

    {
        ui::Ui interface;
        interface.set_viewport_size({400.0F, 300.0F});
        const ui::Node box = interface.add(ui::Kind::VBoxContainer);
        box.set_anchors_and_offsets_preset(ui::LayoutPreset::FullRect);
        box.add_constant_override("separation", 10.0F);
        const ui::Node first = box.add(ui::Kind::Panel);
        const ui::Node second = box.add(ui::Kind::Panel);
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
        const ui::Node box = interface.add(ui::Kind::HBoxContainer);
        box.set_anchors_and_offsets_preset(ui::LayoutPreset::FullRect);
        box.add_constant_override("separation", 0.0F);
        const ui::Node first = box.add(ui::Kind::Panel);
        const ui::Node second = box.add(ui::Kind::Panel);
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
        const ui::Node margin = interface.add(ui::Kind::MarginContainer);
        margin.set_anchors_and_offsets_preset(ui::LayoutPreset::FullRect);
        margin.add_constant_override("margin_left", 10.0F);
        margin.add_constant_override("margin_top", 20.0F);
        margin.add_constant_override("margin_right", 30.0F);
        margin.add_constant_override("margin_bottom", 40.0F);
        const ui::Node child = margin.add(ui::Kind::Panel);
        interface.update();
        VOXEL_CHECK(approx(child.position(), Vec2{10.0F, 20.0F}));
        VOXEL_CHECK(approx(child.size(), Vec2{360.0F, 240.0F}));
    }

    {
        ui::Ui interface;
        interface.set_viewport_size({400.0F, 300.0F});
        const ui::Node center = interface.add(ui::Kind::CenterContainer);
        center.set_anchors_and_offsets_preset(ui::LayoutPreset::FullRect);
        const ui::Node child = center.add(ui::Kind::Panel);
        child.set_custom_minimum_size({100.0F, 60.0F});
        interface.update();
        VOXEL_CHECK(approx(child.position(), Vec2{150.0F, 120.0F}));
        VOXEL_CHECK(approx(child.size(), Vec2{100.0F, 60.0F}));
    }

    {
        ui::Ui interface;
        interface.set_viewport_size({400.0F, 300.0F});
        const ui::Node grid = interface.add(ui::Kind::GridContainer);
        grid.set_anchors_and_offsets_preset(ui::LayoutPreset::TopLeft);
        grid.set("columns", 2.0);
        grid.add_constant_override("h_separation", 4.0F);
        grid.add_constant_override("v_separation", 6.0F);
        for (int index = 0; index < 4; ++index) {
            grid.add(ui::Kind::Panel).set_custom_minimum_size({50.0F, 20.0F});
        }
        interface.update();
        VOXEL_CHECK(approx(grid.combined_minimum_size(), Vec2{104.0F, 46.0F}));
    }

    {
        ui::Ui interface;
        interface.set_viewport_size({400.0F, 300.0F});
        const ui::Node box = interface.add(ui::Kind::VBoxContainer);
        box.set_anchors_and_offsets_preset(ui::LayoutPreset::FullRect);
        const ui::Node child = box.add(ui::Kind::Panel);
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
        const ui::Node scroll = interface.add(ui::Kind::ScrollContainer);
        scroll.set_anchors_and_offsets_preset(ui::LayoutPreset::FullRect);
        const ui::Node content = scroll.add(ui::Kind::Panel);
        content.set_custom_minimum_size({100.0F, 400.0F});
        interface.update();
        VOXEL_CHECK(scroll.find("vertical_scroll").visible());
        VOXEL_CHECK(!scroll.find("horizontal_scroll").visible());
        VOXEL_CHECK(approx(content.size().y, 400.0F));
        scroll.set_scroll({0.0F, 50.0F});
        interface.update();
        VOXEL_CHECK(approx(content.position().y, -50.0F));
    }

    {
        ui::Ui interface;
        interface.set_viewport_size({400.0F, 300.0F});
        const ui::Node outer = interface.add(ui::Kind::VBoxContainer);
        outer.set_anchors_and_offsets_preset(ui::LayoutPreset::FullRect);
        const ui::Node inner = outer.add(ui::Kind::HBoxContainer);
        inner.add_constant_override("separation", 0.0F);
        const ui::Node leaf = inner.add(ui::Kind::Panel);
        leaf.set_custom_minimum_size({80.0F, 25.0F});
        interface.update();
        VOXEL_CHECK(approx(inner.combined_minimum_size(), Vec2{80.0F, 25.0F}));
        VOXEL_CHECK(approx(outer.combined_minimum_size(), Vec2{80.0F, 25.0F}));
        leaf.set_custom_minimum_size({80.0F, 90.0F});
        VOXEL_CHECK(approx(outer.combined_minimum_size().y, 90.0F));
    }
}

} // namespace voxel::test
