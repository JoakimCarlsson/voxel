#include "app/authoring.hpp"
#include "app/settings.hpp"
#include "subsystems/ui/ui_layout.hpp"
#include "tests/check.hpp"
#include "tests/document_fixtures.hpp"

#include <array>
#include <string>
#include <utility>
#include <vector>

namespace voxel::editor::test {
namespace {

[[nodiscard]] EntityRecord widget(std::string name, std::string_view type) {
    EntityRecord entity = make_entity(std::move(name));
    const ComponentTypeDescriptor* descriptor = registry().find(type);
    VOXEL_CHECK(descriptor != nullptr);
    if (descriptor != nullptr) {
        entity.components.push_back(make_component(*descriptor));
    }
    return entity;
}

[[nodiscard]] ControlLayout free_layout() {
    ControlLayout layout;
    layout.anchors = {0.0F, 0.0F, 0.0F, 0.0F};
    layout.offsets = {20.0F, 30.0F, 120.0F, 70.0F};
    return layout;
}

} // namespace

void test_ui_layout() {
    const Vec2 parent{800.0F, 600.0F};
    const ControlLayout layout = free_layout();
    const Rect2 rect = rect_of(layout, parent);
    VOXEL_CHECK(approx(rect.left(), 20.0F));
    VOXEL_CHECK(approx(rect.top(), 30.0F));
    VOXEL_CHECK(approx(rect.size.x, 100.0F));
    VOXEL_CHECK(approx(rect.size.y, 40.0F));

    const OffsetDrag still{Vec2{}, true, true, true, true};
    VOXEL_CHECK(offset_dragged(layout, still) == layout);

    const OffsetDrag move{Vec2{40.0F, 60.0F}, true, true, true, true};
    const ControlLayout moved = offset_dragged(layout, move);
    VOXEL_CHECK(rect_of(moved, parent).size == rect.size);
    VOXEL_CHECK(approx(rect_of(moved, parent).left(), 60.0F));
    VOXEL_CHECK(approx(rect_of(moved, parent).top(), 90.0F));

    const OffsetDrag pull_right{Vec2{25.0F, 0.0F}, false, false, true, false};
    const ControlLayout wider = offset_dragged(layout, pull_right);
    VOXEL_CHECK(
        approx(wider.offsets.at(side_left), layout.offsets.at(side_left)));
    VOXEL_CHECK(
        approx(wider.offsets.at(side_top), layout.offsets.at(side_top)));
    VOXEL_CHECK(
        approx(wider.offsets.at(side_bottom), layout.offsets.at(side_bottom)));
    VOXEL_CHECK(approx(rect_of(wider, parent).size.x, rect.size.x + 25.0F));

    ControlLayout anchored = layout;
    anchored.anchors = {1.0F, 1.0F, 1.0F, 1.0F};
    VOXEL_CHECK(rect_of(offset_dragged(anchored, move), parent).size ==
                rect_of(anchored, parent).size);

    const ControlLayout dragged =
        anchor_dragged(layout, ui::Side::Left, 0.5F, parent);
    VOXEL_CHECK(approx(dragged.anchors.at(side_left), 0.5F));
    VOXEL_CHECK(approx(rect_of(dragged, parent).left(), rect.left()));

    const ControlLayout clamped =
        anchor_dragged(layout, ui::Side::Top, 4.0F, parent);
    VOXEL_CHECK(approx(clamped.anchors.at(side_top), 1.0F));

    const ControlLayout full =
        preset_layout(ui::LayoutPreset::FullRect, rect.size);
    const Rect2 whole{Vec2{}, parent};
    VOXEL_CHECK(rect_of(full, parent) == whole);

    const ControlLayout bottom_right =
        preset_layout(ui::LayoutPreset::BottomRight, rect.size);
    const Rect2 corner = rect_of(bottom_right, parent);
    VOXEL_CHECK(approx(corner.right(), parent.x));
    VOXEL_CHECK(approx(corner.bottom(), parent.y));
    VOXEL_CHECK(approx(corner.size.x, rect.size.x));

    const ControlLayout centred =
        preset_layout(ui::LayoutPreset::Center, rect.size);
    const Rect2 middle = rect_of(centred, parent);
    VOXEL_CHECK(approx(middle.center().x, parent.x * 0.5F));
    VOXEL_CHECK(approx(middle.center().y, parent.y * 0.5F));

    VOXEL_CHECK(preset_choices().size() == 16);
}

void test_ui_letterbox() {
    const Rect2 wide =
        letterboxed_rect(Vec2{}, Vec2{1600.0F, 600.0F}, Vec2{1920.0F, 1080.0F});
    VOXEL_CHECK(approx(wide.size.y, 600.0F));
    VOXEL_CHECK(approx(wide.size.x, 600.0F * 1920.0F / 1080.0F, 1e-2F));
    VOXEL_CHECK(approx(wide.center().x, 800.0F));

    const Rect2 none =
        letterboxed_rect(Vec2{4.0F, 5.0F}, Vec2{100.0F, 50.0F}, Vec2{});
    const Rect2 panel{Vec2{4.0F, 5.0F}, Vec2{100.0F, 50.0F}};
    VOXEL_CHECK(none == panel);
}

void test_ui_snapping() {
    SnapSettings settings;
    settings.guides = true;
    settings.threshold = 6.0F;
    const std::array<float, 2> edges{102.0F, 202.0F};
    const std::array<float, 2> candidates{100.0F, 300.0F};

    const SnapResult guided = snap_axis(SnapInput{edges, candidates}, settings);
    VOXEL_CHECK(guided.guided);
    VOXEL_CHECK(approx(guided.delta, -2.0F));
    VOXEL_CHECK(approx(guided.line, 100.0F));

    const std::array<float, 1> far_edges{500.0F};
    const SnapInput far_input{far_edges, candidates};
    VOXEL_CHECK(!snap_axis(far_input, settings).guided);
    VOXEL_CHECK(approx(snap_axis(far_input, settings).delta, 0.0F));

    settings.guides = false;
    settings.grid = true;
    settings.step = 8.0F;
    const std::array<float, 1> loose{19.0F};
    const SnapInput loose_input{loose, candidates};
    const SnapResult grid = snap_axis(loose_input, settings);
    VOXEL_CHECK(!grid.guided);
    VOXEL_CHECK(approx(grid.delta, -3.0F));

    settings.grid = false;
    VOXEL_CHECK(approx(snap_axis(loose_input, settings).delta, 0.0F));
}

void test_ui_layout_record() {
    EntityRecord entity = widget("Label", component_keys::ui_label);
    VOXEL_CHECK(entity.components.size() == 1);
    ComponentRecord& record = entity.components.front();

    record.set("preset", make_enum(std::string{"full_rect"}));
    const ControlLayout from_preset = layout_of(record);
    VOXEL_CHECK(approx(from_preset.anchors.at(side_right), 1.0F));
    VOXEL_CHECK(approx(from_preset.anchors.at(side_bottom), 1.0F));

    write_layout(record, free_layout());
    VOXEL_CHECK(property_string(record, "preset") == "custom");
    VOXEL_CHECK(approx(property_float(record, "offset_right"), 120.0F));
    VOXEL_CHECK(layout_of(record) == free_layout());

    write_layout(record, preset_layout(ui::LayoutPreset::TopWide, Vec2{}),
                 "top_wide");
    VOXEL_CHECK(property_string(record, "preset") == "top_wide");
    VOXEL_CHECK(approx(layout_of(record).anchors.at(side_right), 1.0F));
}

void test_ui_creation_parent() {
    EntityDocument document;
    EntityRecord root = widget("Hud", component_keys::ui_margin_container);
    EntityRecord stack = widget("Stack", component_keys::ui_box_container);
    stack.parent = root.id;
    EntityRecord label = widget("Speed", component_keys::ui_label);
    label.parent = stack.id;
    EntityRecord plain = make_entity("Marker");

    const Guid root_id = root.id;
    const Guid stack_id = stack.id;
    const Guid label_id = label.id;
    const Guid plain_id = plain.id;
    document.entities.push_back(std::move(root));
    document.entities.push_back(std::move(stack));
    document.entities.push_back(std::move(label));
    document.entities.push_back(std::move(plain));

    VOXEL_CHECK(interface_parent(document, registry(), stack_id) == stack_id);
    VOXEL_CHECK(interface_parent(document, registry(), label_id) == label_id);
    VOXEL_CHECK(interface_parent(document, registry(), plain_id) == Guid{});
    VOXEL_CHECK(interface_parent(document, registry(), Guid{}) == Guid{});

    VOXEL_CHECK(creation_parent(document, registry(), stack_id,
                                component_keys::ui_label, false) == stack_id);
    VOXEL_CHECK(creation_parent(document, registry(), label_id,
                                component_keys::ui_label, false) == label_id);
    VOXEL_CHECK(creation_parent(document, registry(), Guid{},
                                component_keys::ui_label, false) == Guid{});
    VOXEL_CHECK(creation_parent(document, registry(), plain_id,
                                component_keys::ui_label, false) == Guid{});
    VOXEL_CHECK(creation_parent(document, registry(), stack_id,
                                component_keys::point_light, false) == Guid{});
    VOXEL_CHECK(creation_parent(document, registry(), stack_id,
                                component_keys::point_light, true) == stack_id);
    VOXEL_CHECK(root_id.valid());

    VOXEL_CHECK(is_ui_component(registry(), component_keys::ui_label));
    VOXEL_CHECK(!is_ui_component(registry(), component_keys::point_light));
    VOXEL_CHECK(is_ui_container(component_keys::ui_box_container));
    VOXEL_CHECK(!is_ui_container(component_keys::ui_label));
}

void test_ui_drag_rule() {
    PointerTarget target;
    target.movable = true;
    target.on_handle = true;
    VOXEL_CHECK(begins_drag(target));

    target.over_descendant = true;
    VOXEL_CHECK(!begins_drag(target));
    target.on_edge = true;
    VOXEL_CHECK(begins_drag(target));

    target.on_edge = false;
    target.over_descendant = false;
    target.movable = false;
    VOXEL_CHECK(!begins_drag(target));

    target.movable = true;
    target.on_handle = false;
    target.on_edge = false;
    VOXEL_CHECK(!begins_drag(target));
}

void test_ui_guides() {
    KeyValueFile file;
    ProjectState written;
    written.open_documents.emplace_back("ui/hud.ui");
    written.guides.push_back(GuideLine{"ui/hud.ui", true, 240.5F});
    written.guides.push_back(GuideLine{"ui/hud.ui", false, 64.0F});
    written.write(file);

    ProjectState read;
    read.read(file);
    VOXEL_CHECK(read.guides.size() == 2);
    VOXEL_CHECK(read.guides.at(0).document == "ui/hud.ui");
    VOXEL_CHECK(read.guides.at(0).vertical);
    VOXEL_CHECK(approx(read.guides.at(0).position, 240.5F));
    VOXEL_CHECK(!read.guides.at(1).vertical);
    VOXEL_CHECK(approx(read.guides.at(1).position, 64.0F));

    GuideLine decoded;
    VOXEL_CHECK(!decode_guide("nonsense", decoded));
    VOXEL_CHECK(!decode_guide(";v;1", decoded));
}

} // namespace voxel::editor::test
