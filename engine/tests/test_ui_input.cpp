#include "tests/check.hpp"

#include <voxel/ui.hpp>
#include <voxel/ui_button.hpp>
#include <voxel/ui_container.hpp>
#include <voxel/ui_line_edit.hpp>
#include <voxel/ui_popup.hpp>
#include <voxel/ui_range.hpp>
#include <voxel/ui_tab_container.hpp>
#include <voxel/ui_widgets.hpp>

namespace voxel::test {
namespace {

ui::Event mouse_at(Vec2 position, bool pressed) {
    ui::Event event;
    event.kind = ui::EventKind::MouseButton;
    event.button = MouseButton::left;
    event.pressed = pressed;
    event.position = position;
    return event;
}

ui::Event motion_at(Vec2 position) {
    ui::Event event;
    event.kind = ui::EventKind::MouseMotion;
    event.position = position;
    return event;
}

ui::Event key_event(Key key, bool pressed, bool shift = false,
                    bool control = false) {
    ui::Event event;
    event.kind = ui::EventKind::Key;
    event.key = key;
    event.pressed = pressed;
    event.shift = shift;
    event.control = control;
    return event;
}

ui::Event text_event(std::string text) {
    ui::Event event;
    event.kind = ui::EventKind::Text;
    event.text = std::move(text);
    return event;
}

void click(ui::Ui& interface, Vec2 position) {
    interface.push_event(motion_at(position));
    interface.push_event(mouse_at(position, true));
    interface.push_event(mouse_at(position, false));
    interface.process_events();
}

} // namespace

void test_ui_input() {
    {
        ui::Ui interface;
        interface.set_viewport_size({400.0F, 300.0F});
        auto& button = interface.add<ui::Button>("Play");
        button.set_anchors_and_offsets_preset(ui::LayoutPreset::TopLeft);
        button.set_custom_minimum_size({100.0F, 40.0F});
        interface.update();

        int pressed = 0;
        button.on_pressed = [&pressed] { ++pressed; };
        click(interface, {50.0F, 20.0F});
        VOXEL_CHECK(pressed == 1);
        VOXEL_CHECK(button.has_focus());
        VOXEL_CHECK(interface.wants_mouse());

        click(interface, {350.0F, 250.0F});
        VOXEL_CHECK(pressed == 1);
        VOXEL_CHECK(!button.has_focus());
    }

    {
        ui::Ui interface;
        interface.set_viewport_size({400.0F, 300.0F});
        auto& button = interface.add<ui::Button>("Play");
        button.set_anchors_and_offsets_preset(ui::LayoutPreset::TopLeft);
        button.set_custom_minimum_size({100.0F, 40.0F});
        button.set_disabled(true);
        interface.update();
        int pressed = 0;
        button.on_pressed = [&pressed] { ++pressed; };
        click(interface, {50.0F, 20.0F});
        VOXEL_CHECK(pressed == 0);
    }

    {
        ui::Ui interface;
        interface.set_viewport_size({400.0F, 300.0F});
        auto& check = interface.add<ui::CheckBox>("Enabled");
        check.set_anchors_and_offsets_preset(ui::LayoutPreset::TopLeft);
        check.set_custom_minimum_size({120.0F, 30.0F});
        interface.update();
        bool toggled = false;
        check.on_toggled = [&toggled](bool value) { toggled = value; };
        click(interface, {20.0F, 10.0F});
        VOXEL_CHECK(toggled);
        VOXEL_CHECK(check.pressed());
    }

    {
        ui::Ui interface;
        interface.set_viewport_size({400.0F, 300.0F});
        auto& box = interface.add<ui::VBoxContainer>();
        box.set_anchors_and_offsets_preset(ui::LayoutPreset::FullRect);
        auto& first = box.add<ui::Button>("One");
        auto& second = box.add<ui::Button>("Two");
        auto& third = box.add<ui::Button>("Three");
        interface.update();

        first.grab_focus();
        VOXEL_CHECK(interface.focused() == &first);
        interface.push_event(key_event(Key::tab, true));
        interface.process_events();
        VOXEL_CHECK(interface.focused() == &second);
        interface.push_event(key_event(Key::tab, true, true));
        interface.process_events();
        VOXEL_CHECK(interface.focused() == &first);
        interface.push_event(key_event(Key::down, true));
        interface.process_events();
        VOXEL_CHECK(interface.focused() == &second);
        second.set_focus_neighbor(ui::Side::Bottom, &third);
        interface.push_event(key_event(Key::down, true));
        interface.process_events();
        VOXEL_CHECK(interface.focused() == &third);
    }

    {
        ui::Ui interface;
        interface.set_viewport_size({400.0F, 300.0F});
        auto& edit = interface.add<ui::LineEdit>();
        edit.set_anchors_and_offsets_preset(ui::LayoutPreset::TopLeft);
        edit.set_custom_minimum_size({200.0F, 30.0F});
        interface.update();
        edit.grab_focus();

        std::string observed;
        edit.on_text_changed = [&observed](const std::string& value) {
            observed = value;
        };
        interface.push_event(text_event("ab"));
        interface.push_event(text_event("c"));
        interface.process_events();
        VOXEL_CHECK(edit.text() == "abc");
        VOXEL_CHECK(observed == "abc");
        VOXEL_CHECK(interface.wants_keyboard());

        interface.push_event(key_event(Key::backspace, true));
        interface.process_events();
        VOXEL_CHECK(edit.text() == "ab");

        interface.push_event(key_event(Key::home, true));
        interface.push_event(key_event(Key::delete_key, true));
        interface.process_events();
        VOXEL_CHECK(edit.text() == "b");

        edit.select_all();
        interface.push_event(text_event("z"));
        interface.process_events();
        VOXEL_CHECK(edit.text() == "z");

        std::string submitted;
        edit.on_text_submitted = [&submitted](const std::string& value) {
            submitted = value;
        };
        interface.push_event(key_event(Key::enter, true));
        interface.process_events();
        VOXEL_CHECK(submitted == "z");
    }

    {
        ui::Ui interface;
        interface.set_viewport_size({400.0F, 300.0F});
        auto& slider = interface.add<ui::Slider>();
        slider.set_anchors_and_offsets_preset(ui::LayoutPreset::TopLeft);
        slider.set_custom_minimum_size({200.0F, 20.0F});
        slider.set_maximum(100.0);
        interface.update();

        interface.push_event(motion_at({100.0F, 10.0F}));
        interface.push_event(mouse_at({100.0F, 10.0F}, true));
        interface.process_events();
        VOXEL_CHECK(slider.value() > 40.0 && slider.value() < 60.0);
        interface.push_event(mouse_at({100.0F, 10.0F}, false));
        interface.process_events();

        slider.grab_focus();
        const double before = slider.value();
        interface.push_event(key_event(Key::right, true));
        interface.process_events();
        VOXEL_CHECK(slider.value() > before);
    }

    {
        ui::Ui interface;
        interface.set_viewport_size({400.0F, 300.0F});
        auto& tabs = interface.add<ui::TabContainer>();
        tabs.set_anchors_and_offsets_preset(ui::LayoutPreset::FullRect);
        auto& first = tabs.add<ui::Panel>();
        auto& second = tabs.add<ui::Panel>();
        tabs.set_tab_title(0, "First");
        tabs.set_tab_title(1, "Second");
        interface.update();
        VOXEL_CHECK(tabs.tab_count() == 2);
        VOXEL_CHECK(first.visible());
        VOXEL_CHECK(!second.visible());

        std::size_t changed = 0;
        tabs.on_tab_changed = [&changed](std::size_t index) {
            changed = index;
        };
        tabs.set_current_tab(1);
        interface.update();
        VOXEL_CHECK(changed == 1);
        VOXEL_CHECK(!first.visible());
        VOXEL_CHECK(second.visible());
    }

    {
        ui::Ui interface;
        interface.set_viewport_size({400.0F, 300.0F});
        auto& menu = interface.add<ui::PopupMenu>();
        menu.add_item("Open", "Ctrl+O");
        menu.add_separator();
        menu.add_item("Quit");
        VOXEL_CHECK(menu.item_count() == 3);

        std::size_t selected = 99;
        menu.on_item_selected = [&selected](std::size_t index) {
            selected = index;
        };
        menu.popup_at({50.0F, 50.0F});
        interface.update();
        VOXEL_CHECK(interface.has_open_popup());
        VOXEL_CHECK(menu.open());

        const Vec2 inside = menu.global_position() + Vec2{10.0F, 12.0F};
        interface.push_event(motion_at(inside));
        interface.push_event(mouse_at(inside, true));
        interface.push_event(mouse_at(inside, false));
        interface.process_events();
        VOXEL_CHECK(selected == 0);
        VOXEL_CHECK(!interface.has_open_popup());

        menu.popup_at({50.0F, 50.0F});
        interface.update();
        click(interface, {350.0F, 280.0F});
        VOXEL_CHECK(!interface.has_open_popup());
    }

    {
        ui::Ui interface;
        interface.set_viewport_size({400.0F, 300.0F});
        auto& panel = interface.add<ui::Panel>();
        panel.set_anchors_and_offsets_preset(ui::LayoutPreset::FullRect);
        panel.set_mouse_filter(ui::MouseFilter::Ignore);
        interface.update();
        interface.push_event(motion_at({100.0F, 100.0F}));
        interface.process_events();
        VOXEL_CHECK(interface.hovered() == nullptr);
        VOXEL_CHECK(!interface.wants_mouse());
    }

    {
        ui::Ui interface;
        interface.set_viewport_size({400.0F, 300.0F});
        auto& panel = interface.add<ui::Panel>();
        panel.set_anchors_and_offsets_preset(ui::LayoutPreset::FullRect);
        interface.update();
        interface.push_event(motion_at({100.0F, 100.0F}));
        interface.process_events();
        VOXEL_CHECK(interface.hovered() == &panel);
        VOXEL_CHECK(panel.hovered());
        interface.push_event(motion_at({-10.0F, -10.0F}));
        interface.process_events();
        VOXEL_CHECK(!panel.hovered());
    }
}

} // namespace voxel::test
