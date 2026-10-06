//! Tests of the UI subsystem's layout math, guides and canvas logic.

use super::*;
use voxel_document::{ComponentRecord, EntityRecord, Guid};
use voxel_ui::flags::Side;
use voxel_ui::geometry::{Rect, Vec2};

/// Whether two numbers differ by less than a small tolerance.
fn approx(left: f32, right: f32) -> bool {
    (left - right).abs() < 1e-4
}

/// A layout anchored to the top left with a 100 by 40 rectangle at 20, 30.
fn free_layout() -> ControlLayout {
    ControlLayout {
        anchors: [0.0; 4],
        offsets: [20.0, 30.0, 120.0, 70.0],
    }
}

/// A label-like component record with no properties.
fn label() -> ComponentRecord {
    ComponentRecord {
        kind: "voxel.ui_label".to_string(),
        ..ComponentRecord::default()
    }
}

#[test]
fn layout_resolves_drags_anchors_and_presets() {
    let parent = Vec2::new(800.0, 600.0);
    let layout = free_layout();
    let rect = rect_of(&layout, parent);
    assert!(approx(rect.left(), 20.0));
    assert!(approx(rect.top(), 30.0));
    assert!(approx(rect.size.x, 100.0));
    assert!(approx(rect.size.y, 40.0));

    let all = |amount| OffsetDrag {
        amount,
        left: true,
        top: true,
        right: true,
        bottom: true,
    };
    assert_eq!(offset_dragged(&layout, &all(Vec2::default())), layout);

    let moved = offset_dragged(&layout, &all(Vec2::new(40.0, 60.0)));
    assert_eq!(rect_of(&moved, parent).size, rect.size);
    assert!(approx(rect_of(&moved, parent).left(), 60.0));
    assert!(approx(rect_of(&moved, parent).top(), 90.0));

    let pull_right = OffsetDrag {
        amount: Vec2::new(25.0, 0.0),
        right: true,
        ..OffsetDrag::default()
    };
    let wider = offset_dragged(&layout, &pull_right);
    assert!(approx(wider.offsets[SIDE_LEFT], layout.offsets[SIDE_LEFT]));
    assert!(approx(wider.offsets[SIDE_TOP], layout.offsets[SIDE_TOP]));
    assert!(approx(
        wider.offsets[SIDE_BOTTOM],
        layout.offsets[SIDE_BOTTOM]
    ));
    assert!(approx(rect_of(&wider, parent).size.x, rect.size.x + 25.0));

    let mut anchored = layout;
    anchored.anchors = [1.0; 4];
    assert_eq!(
        rect_of(
            &offset_dragged(&anchored, &all(Vec2::new(40.0, 60.0))),
            parent
        )
        .size,
        rect_of(&anchored, parent).size
    );

    let dragged = anchor_dragged(&layout, Side::Left, 0.5, parent);
    assert!(approx(dragged.anchors[SIDE_LEFT], 0.5));
    assert!(approx(rect_of(&dragged, parent).left(), rect.left()));
    let clamped = anchor_dragged(&layout, Side::Top, 4.0, parent);
    assert!(approx(clamped.anchors[SIDE_TOP], 1.0));

    let full = preset_layout(LayoutPreset::FullRect, rect.size, 0.0);
    assert_eq!(rect_of(&full, parent), Rect::new(Vec2::default(), parent));

    let corner = rect_of(
        &preset_layout(LayoutPreset::BottomRight, rect.size, 0.0),
        parent,
    );
    assert!(approx(corner.right(), parent.x));
    assert!(approx(corner.bottom(), parent.y));
    assert!(approx(corner.size.x, rect.size.x));

    let middle = rect_of(&preset_layout(LayoutPreset::Center, rect.size, 0.0), parent);
    assert!(approx(middle.center().x, parent.x * 0.5));
    assert!(approx(middle.center().y, parent.y * 0.5));

    assert_eq!(preset_choices().len(), 16);
}

#[test]
fn letterbox_fits_and_falls_back() {
    let wide = letterboxed_rect(
        Vec2::default(),
        Vec2::new(1600.0, 600.0),
        Vec2::new(1920.0, 1080.0),
    );
    assert!(approx(wide.size.y, 600.0));
    assert!((wide.size.x - 600.0 * 1920.0 / 1080.0).abs() < 1e-2);
    assert!(approx(wide.center().x, 800.0));

    let none = letterboxed_rect(Vec2::new(4.0, 5.0), Vec2::new(100.0, 50.0), Vec2::default());
    assert_eq!(none, Rect::new(Vec2::new(4.0, 5.0), Vec2::new(100.0, 50.0)));
}

#[test]
fn snapping_prefers_guides_then_grid() {
    let mut settings = SnapSettings {
        guides: true,
        threshold: 6.0,
        ..SnapSettings::default()
    };
    let candidates = [100.0, 300.0];

    let guided = snap_axis(&[102.0, 202.0], &candidates, &settings);
    assert!(guided.guided);
    assert!(approx(guided.delta, -2.0));
    assert!(approx(guided.line, 100.0));

    let far = snap_axis(&[500.0], &candidates, &settings);
    assert!(!far.guided);
    assert!(approx(far.delta, 0.0));

    settings.guides = false;
    settings.grid = true;
    settings.step = 8.0;
    let grid = snap_axis(&[19.0], &candidates, &settings);
    assert!(!grid.guided);
    assert!(approx(grid.delta, -3.0));

    settings.grid = false;
    assert!(approx(
        snap_axis(&[19.0], &candidates, &settings).delta,
        0.0
    ));
}

#[test]
fn layout_record_round_trips() {
    let mut record = label();
    let mut preset = voxel_document::PropertyValue::of_kind(voxel_document::PropertyType::Enum);
    preset.text = "full_rect".to_string();
    record.properties.push(voxel_document::PropertyEntry {
        key: "preset".to_string(),
        value: preset,
    });
    let from_preset = layout_of(&record);
    assert!(approx(from_preset.anchors[SIDE_RIGHT], 1.0));
    assert!(approx(from_preset.anchors[SIDE_BOTTOM], 1.0));

    write_layout(&mut record, &free_layout(), CUSTOM_PRESET);
    let stored = record
        .properties
        .iter()
        .find(|entry| entry.key == "preset")
        .map(|entry| entry.value.text.clone());
    assert_eq!(stored.as_deref(), Some("custom"));
    let offset_right = record
        .properties
        .iter()
        .find(|entry| entry.key == "offset_right")
        .map(|entry| entry.value.number);
    assert_eq!(offset_right, Some(120.0));
    assert_eq!(layout_of(&record), free_layout());

    write_layout(
        &mut record,
        &preset_layout(LayoutPreset::TopWide, Vec2::default(), 0.0),
        "top_wide",
    );
    assert!(approx(layout_of(&record).anchors[SIDE_RIGHT], 1.0));
    assert_eq!(
        record
            .properties
            .iter()
            .filter(|entry| entry.key == "preset")
            .count(),
        1
    );
}

#[test]
fn drag_rule_needs_a_movable_handle() {
    let mut target = PointerTarget {
        movable: true,
        on_handle: true,
        ..PointerTarget::default()
    };
    assert!(begins_drag(&target));
    target.over_descendant = true;
    assert!(!begins_drag(&target));
    target.on_edge = true;
    assert!(begins_drag(&target));

    target.on_edge = false;
    target.over_descendant = false;
    target.movable = false;
    assert!(!begins_drag(&target));

    target.movable = true;
    target.on_handle = false;
    assert!(!begins_drag(&target));
}

#[test]
fn guides_encode_and_decode() {
    let written = [
        GuideLine {
            document: "ui/hud.ui".to_string(),
            vertical: true,
            position: 240.5,
        },
        GuideLine {
            document: "ui/hud.ui".to_string(),
            vertical: false,
            position: 64.0,
        },
    ];
    let read = decode_guides(&encode_guides(&written));
    assert_eq!(read.len(), 2);
    assert_eq!(read[0].document, "ui/hud.ui");
    assert!(read[0].vertical);
    assert!(approx(read[0].position, 240.5));
    assert!(!read[1].vertical);
    assert!(approx(read[1].position, 64.0));

    assert_eq!(encode_guide(&written[0]), "ui/hud.ui;v;240.500000");
    assert!(decode_guide("nonsense").is_none());
    assert!(decode_guide(";v;1").is_none());
    assert!(decode_guide("a;vv;1").is_none());
    assert!(decode_guide("a;v;x").is_none());
}

/// A flat tree of rectangles; control zero is the root.
struct Flat {
    /// The rectangle, visibility and children of each control.
    controls: Vec<(Rect, bool, Vec<usize>)>,
}

impl ControlTree for Flat {
    type Id = usize;

    fn root(&self) -> usize {
        0
    }

    fn visible(&self, control: usize) -> bool {
        self.controls[control].1
    }

    fn global_rect(&self, control: usize) -> Rect {
        self.controls[control].0
    }

    fn children(&self, control: usize) -> Vec<usize> {
        self.controls[control].2.clone()
    }
}

#[test]
fn hit_test_picks_smallest_visible_authored_control() {
    let tree = Flat {
        controls: vec![
            (
                Rect::new(Vec2::default(), Vec2::new(100.0, 100.0)),
                true,
                vec![1, 2, 3],
            ),
            (
                Rect::new(Vec2::new(10.0, 10.0), Vec2::new(50.0, 50.0)),
                true,
                vec![],
            ),
            (
                Rect::new(Vec2::new(20.0, 20.0), Vec2::new(10.0, 10.0)),
                true,
                vec![],
            ),
            (
                Rect::new(Vec2::new(20.0, 20.0), Vec2::new(5.0, 5.0)),
                false,
                vec![],
            ),
        ],
    };
    let authored = |id: usize| id != 2;
    let mut best = None;
    hit_test(
        &tree,
        tree.root(),
        Vec2::new(22.0, 22.0),
        &authored,
        &mut best,
    );
    assert_eq!(best.map(|hit| hit.control), Some(1));

    let mut best = None;
    hit_test(
        &tree,
        tree.root(),
        Vec2::new(22.0, 22.0),
        &|_| true,
        &mut best,
    );
    assert_eq!(best.map(|hit| hit.control), Some(2));

    let mut best = None;
    hit_test(
        &tree,
        tree.root(),
        Vec2::new(500.0, 22.0),
        &|_| true,
        &mut best,
    );
    assert!(best.is_none());
}

#[test]
fn candidates_skip_the_dragged_control() {
    let panel = Rect::new(Vec2::new(10.0, 20.0), Vec2::new(200.0, 100.0));
    let geometry = Geometry::new(panel, Vec2::new(100.0, 50.0)).unwrap_or_default();
    assert!(approx(geometry.scale, 2.0));
    let tree = Flat {
        controls: vec![
            (
                Rect::new(Vec2::new(10.0, 20.0), Vec2::new(200.0, 100.0)),
                true,
                vec![1],
            ),
            (
                Rect::new(Vec2::new(30.0, 40.0), Vec2::new(40.0, 20.0)),
                true,
                vec![],
            ),
        ],
    };
    let mut all = SnapCandidates::default();
    all.collect_controls(&tree, 0, &|_| true, None, &geometry);
    assert_eq!(all.horizontal, vec![0.0, 50.0, 100.0, 10.0, 20.0, 30.0]);

    let mut skipped = SnapCandidates::default();
    skipped.collect_controls(&tree, 0, &|_| true, Some(1), &geometry);
    assert_eq!(skipped.horizontal.len(), 3);

    let mut framed = SnapCandidates::default();
    framed.add_frame(Vec2::new(100.0, 50.0));
    assert_eq!(framed.horizontal.len(), 6);
    assert!(approx(framed.horizontal[3], 5.0));

    let guides = [
        GuideLine {
            document: "a".to_string(),
            vertical: true,
            position: 7.0,
        },
        GuideLine {
            document: "b".to_string(),
            vertical: false,
            position: 9.0,
        },
    ];
    let mut with_guides = SnapCandidates::default();
    with_guides.add_guides(&guides, "a");
    assert_eq!(with_guides.horizontal, vec![7.0]);
    assert!(with_guides.vertical.is_empty());
}

/// A selection of a free label at 20, 30 sized 100 by 40 in an 800 by 600 parent.
fn selected_label() -> (Selected, EntityRecord) {
    let mut record = label();
    record.id = Guid { high: 1, low: 2 };
    write_layout(&mut record, &free_layout(), CUSTOM_PRESET);
    let selected = Selected {
        node: Guid { high: 3, low: 4 },
        component: record.id,
        local: Rect::new(Vec2::new(20.0, 30.0), Vec2::new(100.0, 40.0)),
        parent_origin: Vec2::default(),
        parent_size: Vec2::new(800.0, 600.0),
        layout: free_layout(),
        editable: true,
        movable: true,
    };
    let entity = EntityRecord {
        components: vec![record],
        ..EntityRecord::default()
    };
    (selected, entity)
}

#[test]
fn handles_are_picked_anchors_first() {
    let geometry = Geometry::new(
        Rect::new(Vec2::default(), Vec2::new(800.0, 600.0)),
        Vec2::new(800.0, 600.0),
    )
    .unwrap_or_default();
    let (selected, _) = selected_label();
    assert_eq!(
        pick_handle(&geometry, &selected, Vec2::new(1.0, 2.0)),
        Handle::AnchorLeft
    );
    assert_eq!(
        pick_handle(&geometry, &selected, Vec2::new(120.0, 70.0)),
        Handle::BottomRight
    );
    assert_eq!(
        pick_handle(&geometry, &selected, Vec2::new(70.0, 30.0)),
        Handle::Top
    );
    assert_eq!(
        pick_handle(&geometry, &selected, Vec2::new(70.0, 50.0)),
        Handle::Body
    );
    assert_eq!(
        pick_handle(&geometry, &selected, Vec2::new(400.0, 400.0)),
        Handle::None
    );
    let mut inert = selected;
    inert.editable = false;
    assert_eq!(
        pick_handle(&geometry, &inert, Vec2::new(70.0, 50.0)),
        Handle::None
    );
}

#[test]
fn body_drag_waits_for_threshold_then_commits() {
    let geometry = Geometry::new(
        Rect::new(Vec2::default(), Vec2::new(800.0, 600.0)),
        Vec2::new(800.0, 600.0),
    )
    .unwrap_or_default();
    let (selected, entity) = selected_label();
    let settings = SnapSettings {
        guides: false,
        ..SnapSettings::default()
    };
    let none = SnapCandidates::default();

    let mut drag = ControlDrag::begin(&selected, Handle::Body, Vec2::new(70.0, 50.0), &entity);
    assert!(
        drag.update(&geometry, Vec2::new(71.0, 50.0), &settings, &none)
            .is_none()
    );
    let moved = drag
        .update(&geometry, Vec2::new(90.0, 80.0), &settings, &none)
        .cloned()
        .unwrap_or_default();
    let component = moved.components.first().cloned().unwrap_or_default();
    let layout = layout_of(&component);
    assert_eq!(layout.offsets, [40.0, 60.0, 140.0, 100.0]);
    match drag.finish(false) {
        DragEnd::Commit {
            name,
            before,
            after,
        } => {
            assert_eq!(name, "Move Control");
            assert_eq!(before, entity);
            assert_eq!(after, moved);
        }
        DragEnd::Restore(_) => panic!("expected a commit"),
    }

    let mut cancelled = ControlDrag::begin(&selected, Handle::Body, Vec2::new(70.0, 50.0), &entity);
    let _ = cancelled.update(&geometry, Vec2::new(90.0, 80.0), &settings, &none);
    assert_eq!(cancelled.finish(true), DragEnd::Restore(entity.clone()));
    let unmoved = ControlDrag::begin(&selected, Handle::Body, Vec2::new(70.0, 50.0), &entity);
    assert_eq!(unmoved.finish(false), DragEnd::Restore(entity));
}

#[test]
fn resize_snaps_to_guides_and_keeps_minimum_extent() {
    let geometry = Geometry::new(
        Rect::new(Vec2::default(), Vec2::new(800.0, 600.0)),
        Vec2::new(800.0, 600.0),
    )
    .unwrap_or_default();
    let (selected, entity) = selected_label();
    let settings = snap_settings(false, 8.0, true, geometry.scale);
    let mut candidates = SnapCandidates::default();
    candidates.horizontal.push(160.0);

    let mut drag = ControlDrag::begin(&selected, Handle::Right, Vec2::new(120.0, 50.0), &entity);
    let layout = drag.layout_at(&geometry, Vec2::new(157.0, 50.0), &settings, &candidates);
    assert_eq!(layout.map(|layout| layout.offsets[SIDE_RIGHT]), Some(160.0));
    assert!(drag.snapped_x);
    assert!(approx(drag.snap_line_x, 160.0));

    let mut shrink = ControlDrag::begin(&selected, Handle::Right, Vec2::new(120.0, 50.0), &entity);
    let layout = shrink.layout_at(
        &geometry,
        Vec2::new(-500.0, 50.0),
        &settings,
        &SnapCandidates::default(),
    );
    assert_eq!(layout.map(|layout| layout.offsets[SIDE_RIGHT]), Some(21.0));
    assert_eq!(Handle::Right.command_name(), "Resize Control");
}

#[test]
fn anchor_drag_moves_the_anchor_under_the_pointer() {
    let geometry = Geometry::new(
        Rect::new(Vec2::default(), Vec2::new(800.0, 600.0)),
        Vec2::new(800.0, 600.0),
    )
    .unwrap_or_default();
    let (selected, entity) = selected_label();
    let settings = SnapSettings::default();
    let mut drag = ControlDrag::begin(&selected, Handle::AnchorLeft, Vec2::new(0.0, 50.0), &entity);
    let layout = drag
        .layout_at(
            &geometry,
            Vec2::new(400.0, 50.0),
            &settings,
            &SnapCandidates::default(),
        )
        .unwrap_or_default();
    assert!(approx(layout.anchors[SIDE_LEFT], 0.5));
    assert!(approx(rect_of(&layout, selected.parent_size).left(), 20.0));
    assert_eq!(Handle::AnchorLeft.command_name(), "Anchor Control");
}

#[test]
fn guide_drag_places_picks_up_and_discards() {
    let geometry = Geometry::new(
        Rect::new(Vec2::new(50.0, 50.0), Vec2::new(400.0, 300.0)),
        Vec2::new(400.0, 300.0),
    )
    .unwrap_or_default();
    let mut guides = Vec::new();

    assert!(GuideDrag::begin(&geometry, false, Vec2::new(100.0, 40.0), &mut guides, "d").is_none());
    let mut fresh = GuideDrag::begin(&geometry, true, Vec2::new(100.0, 52.0), &mut guides, "d")
        .unwrap_or(GuideDrag {
            vertical: true,
            position: 0.0,
            inside: false,
        });
    assert!(!fresh.vertical);
    fresh.update(&geometry, Vec2::new(100.0, 150.0));
    assert!(approx(fresh.position, 100.0));
    fresh.finish(false, &mut guides, "d");
    assert_eq!(guides.len(), 1);

    let mut picked = GuideDrag::begin(&geometry, false, Vec2::new(200.0, 153.0), &mut guides, "d")
        .unwrap_or(GuideDrag {
            vertical: true,
            position: 0.0,
            inside: false,
        });
    assert!(guides.is_empty());
    picked.update(&geometry, Vec2::new(0.0, 0.0));
    assert!(!picked.inside);
    picked.finish(false, &mut guides, "d");
    assert!(guides.is_empty());
}

#[test]
fn preset_application_reports_no_change() {
    let (selected, entity) = selected_label();
    let choice = preset_choices()
        .iter()
        .find(|choice| choice.key == "full_rect")
        .copied()
        .unwrap_or(preset_choices()[0]);
    let after = apply_preset(&entity, selected.component, selected.local.size, &choice);
    let record = after
        .as_ref()
        .and_then(|entity| entity.components.first())
        .cloned()
        .unwrap_or_default();
    assert!(approx(layout_of(&record).anchors[SIDE_RIGHT], 1.0));
    let again = after
        .and_then(|entity| apply_preset(&entity, selected.component, selected.local.size, &choice));
    assert!(again.is_none());
}
