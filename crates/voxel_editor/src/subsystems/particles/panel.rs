//! The Particle Effect panel: its messages, the update that applies them to
//! the open effect, and the view that builds the toolbar, the problem list and
//! the thirteen collapsing sections.

use std::any::Any;
use std::rc::Rc;

use voxel_document::{
    AssetReference, CURVE_MAX_POINTS, Curve, FIELD_MAX_DENSITY, Gradient, MAX_AMOUNT,
    ParticleEffect, SUB_EMITTER_MAX_AMOUNT,
};
use voxel_gui::{
    FocusId, Gesture, Interactive, ModifiersExt, PhysicalKey, PropertyRow, Response, Rgba, Styled,
    Tone, button, checkbox, collapsing_header, color_edit, h_flex, property_row, property_table,
    scroll_area, text, v_flex,
};

use super::curve_widget::{CurveEvent, apply_curve_event, curve_canvas};
use super::edit::{CurvePreset, CurveRange, apply_curve_preset, clear_curve, set_curve_smooth};
use super::effect::{PANEL_ID, PANEL_TITLE};
use super::gradient_widget::{
    GradientEvent, GradientUi, apply_gradient_event, gradient_canvas, particle_rgba,
};
use super::panel_state::{
    CurveSlot, GradientSlot, StateHost, panel_visible, set_panel_visible, with_panel,
};
use super::rows::{
    amount_row, bool_row, color_row, enum_row, float_row, parameter_row, prop, simple_float,
    vector_row,
};
use super::table::{
    EmissionRow, ParameterId, Section, draw_rows, emission_rows, parameter_mut,
    parameter_row as table_row,
};
use crate::app::message::Message;
use crate::app::state::EditorState;
use crate::panels::Custom;
use crate::panels::payload::Dragged;
use crate::panels::registry::{PanelEntry, Slot, View};

/// A message of the Particle Effect panel.
#[derive(Clone)]
pub enum Msg {
    /// Applies a change to the open effect.
    Edit(Rc<dyn Fn(&mut ParticleEffect)>),
    /// Saves the effect.
    Save,
    /// Reloads the effect from disk.
    Revert,
    /// Restarts the preview emitters.
    Restart,
    /// Expands or collapses a section.
    Section(Section, bool),
    /// Expands or collapses the curve editor of a parameter.
    ToggleCurve(ParameterId),
    /// The pointer acted on a curve editor.
    Curve(CurveSlot, CurveEvent),
    /// Switches a curve between smooth and linear.
    Smooth(CurveSlot, bool),
    /// Replaces a curve's points with a preset.
    Preset(CurveSlot, CurvePreset, CurveRange),
    /// Removes every point of a curve.
    ClearCurve(CurveSlot),
    /// The pointer acted on a gradient editor.
    Gradient(GradientSlot, GradientEvent),
    /// Sets the colour of the selected stop of a gradient.
    StopColor(GradientSlot, Rgba),
    /// Sets the offset of the selected stop of a gradient.
    StopOffset(GradientSlot, f32),
    /// Points the sub emitter at a dropped `.particles` file.
    SubEmitterEffect(String),
    /// Clears the sub emitter's effect.
    ClearSubEmitterEffect,
    /// Opens a `.particles` file in the panel.
    EditEffect(String),
    /// Restarts the preview emitter of an entity.
    RestartEmitter(voxel_document::Guid),
    /// Bursts the preview emitter of an entity.
    BurstEmitter(voxel_document::Guid),
    /// Nothing.
    Noop,
}

/// The application message that delivers a panel message.
pub fn send(message: Msg) -> Message {
    Custom::message(PANEL_ID, message)
}

/// The curve of a slot.
fn curve_mut(effect: &mut ParticleEffect, slot: CurveSlot) -> &mut Curve {
    match slot {
        CurveSlot::Parameter(id) => &mut parameter_mut(effect, id).curve,
        CurveSlot::Alpha => &mut effect.alpha_curve,
    }
}

/// The gradient of a slot.
fn gradient_mut(effect: &mut ParticleEffect, slot: GradientSlot) -> &mut Gradient {
    match slot {
        GradientSlot::Life => &mut effect.color_ramp,
        GradientSlot::Initial => &mut effect.color_initial_ramp,
    }
}

/// Edits the open effect, publishing the result.
fn edit_effect(state: &mut EditorState, change: impl FnOnce(&mut ParticleEffect)) {
    let mut host = StateHost { state };
    with_panel(|panel| {
        panel.editor.edit(&mut host, change);
    });
}

/// Applies a panel message.
pub fn apply(state: &mut EditorState, message: Msg) {
    match message {
        Msg::Edit(change) => edit_effect(state, |effect| change(effect)),
        Msg::Save => {
            let mut host = StateHost { state };
            with_panel(|panel| panel.editor.save(&mut host));
        }
        Msg::Revert => {
            let mut host = StateHost { state };
            with_panel(|panel| panel.editor.revert(&mut host));
        }
        Msg::Restart => {
            let mut host = StateHost { state };
            with_panel(|panel| panel.editor.restart(&mut host));
        }
        Msg::Section(section, open) => with_panel(|panel| {
            panel.sections.insert(section, open);
        }),
        Msg::ToggleCurve(id) => with_panel(|panel| {
            if !panel.open_curves.remove(&id) {
                panel.open_curves.insert(id);
            }
        }),
        Msg::Curve(slot, event) => {
            let mut dragging = with_panel(|panel| panel.curve_drags.get(&slot).copied().flatten());
            edit_effect(state, |effect| {
                apply_curve_event(curve_mut(effect, slot), &mut dragging, event);
            });
            with_panel(|panel| panel.curve_drags.insert(slot, dragging));
        }
        Msg::Smooth(slot, smooth) => {
            edit_effect(state, |effect| {
                set_curve_smooth(curve_mut(effect, slot), smooth)
            });
        }
        Msg::Preset(slot, preset, range) => {
            edit_effect(state, |effect| {
                apply_curve_preset(curve_mut(effect, slot), preset, range);
            });
        }
        Msg::ClearCurve(slot) => edit_effect(state, |effect| clear_curve(curve_mut(effect, slot))),
        Msg::Gradient(slot, event) => {
            let mut ui =
                with_panel(|panel| panel.gradients.get(&slot).copied().unwrap_or_default());
            edit_effect(state, |effect| {
                apply_gradient_event(gradient_mut(effect, slot), &mut ui, event);
            });
            with_panel(|panel| panel.gradients.insert(slot, ui));
        }
        Msg::StopColor(slot, color) => {
            let selected = gradient_ui(slot).selected;
            edit_effect(state, |effect| {
                if let Some(stop) =
                    selected.and_then(|index| gradient_mut(effect, slot).stops.get_mut(index))
                {
                    stop.value.color = voxel_document::Color::new(color.r, color.g, color.b);
                    stop.value.alpha = color.a;
                }
            });
        }
        Msg::StopOffset(slot, offset) => {
            let mut ui = gradient_ui(slot);
            edit_effect(state, |effect| {
                if let Some(index) = ui.selected {
                    let moved = super::edit::move_gradient_stop(
                        gradient_mut(effect, slot),
                        super::edit::GradientMove { index, offset },
                    );
                    ui.selected = Some(moved);
                }
            });
            with_panel(|panel| panel.gradients.insert(slot, ui));
        }
        Msg::SubEmitterEffect(path) => {
            let id = state.context.assets.index().id_for(&path);
            if id.valid() {
                let reference = AssetReference {
                    asset: id,
                    last_known_path: path,
                };
                edit_effect(state, |effect| effect.sub_emitter.effect = reference);
            }
        }
        Msg::ClearSubEmitterEffect => {
            edit_effect(state, |effect| {
                effect.sub_emitter.effect = AssetReference::default()
            });
        }
        Msg::EditEffect(path) => super::panel_state::open_effect(state, &path),
        Msg::RestartEmitter(entity) => super::inspector::restart_emitter(state, entity),
        Msg::BurstEmitter(entity) => super::inspector::burst_emitter(state, entity),
        Msg::Noop => {}
    }
}

/// The selection and drag of a gradient editor.
fn gradient_ui(slot: GradientSlot) -> GradientUi {
    with_panel(|panel| panel.gradients.get(&slot).copied().unwrap_or_default())
}

/// Handles a payload the panel sent to itself.
pub fn update(state: &mut EditorState, payload: &dyn Any) {
    if let Some(message) = payload.downcast_ref::<Msg>() {
        apply(state, message.clone());
    }
}

/// The curve editor of a slot: the canvas, the Smooth checkbox, the presets and
/// Clear.
fn curve_editor(slot: CurveSlot, curve: &Curve, range: CurveRange) -> voxel_gui::Div<Message> {
    let active = with_panel(|panel| panel.curve_drags.get(&slot).copied().flatten());
    let canvas = curve_canvas(
        curve.clone(),
        range,
        active,
        Rc::new(move |event| send(Msg::Curve(slot, event))),
    );
    let smooth = curve.interpolation == voxel_document::CurveInterpolation::Smooth;
    let mut presets = h_flex::<Message>().gap(4.0).items_center();
    for preset in CurvePreset::ALL {
        presets = presets.child(
            button::<Message>(preset.label()).on_click(send(Msg::Preset(slot, preset, range))),
        );
    }
    presets = presets.child(button::<Message>("Clear").on_click(send(Msg::ClearCurve(slot))));
    let smooth_box =
        checkbox::<Message>("Smooth", smooth).on_toggle(move |next| send(Msg::Smooth(slot, next)));
    let limit = format!("{} of {CURVE_MAX_POINTS} points", curve.points.len());
    v_flex::<Message>()
        .gap(4.0)
        .child(canvas)
        .child(smooth_box)
        .child(presets)
        .child(text(limit).small().secondary())
}

/// The gradient editor of a slot: the bar, and the colour and offset of the
/// selected stop or a hint.
fn gradient_editor(slot: GradientSlot, gradient: &Gradient, name: &str) -> voxel_gui::Div<Message> {
    let ui = gradient_ui(slot);
    let selected = ui.selected_in(gradient);
    let bar = gradient_canvas(
        gradient.clone(),
        selected,
        Rc::new(move |event| send(Msg::Gradient(slot, event))),
    );
    let mut column = v_flex::<Message>().gap(4.0).child(bar);
    column = match selected.and_then(|index| gradient.stops.get(index)) {
        Some(stop) => {
            let id = FocusId::named(name);
            let state = with_panel(|panel| panel.handles.colors.get(id));
            let slider_state = with_panel(|panel| panel.handles.drags.get(id.indexed(2)));
            column
                .child(
                    color_edit::<Message>(id, state, particle_rgba(stop.value))
                        .with_alpha()
                        .on_gesture(move |gesture| match gesture {
                            Gesture::Changed(color) => send(Msg::StopColor(slot, color)),
                            _ => send(Msg::Noop),
                        }),
                )
                .child(
                    voxel_gui::slider::<Message>(
                        id.indexed(3),
                        slider_state,
                        f64::from(stop.offset),
                        0.0,
                        1.0,
                    )
                    .format(voxel_gui::NumberFormat::parse("at %.2f"))
                    .on_gesture(move |gesture| match gesture {
                        Gesture::Changed(offset) => send(Msg::StopOffset(slot, offset as f32)),
                        _ => send(Msg::Noop),
                    }),
                )
        }
        None => column.child(
            text(if gradient.stops.is_empty() {
                "Double-click to add a colour stop"
            } else {
                "Select a stop; right-click removes it"
            })
            .small()
            .wrap()
            .tone(Tone::Disabled),
        ),
    };
    column
}

/// The row of a randomised parameter and, when expanded, its curve.
fn parameter_rows(effect: &ParticleEffect, id: ParameterId, out: &mut Vec<PropertyRow<Message>>) {
    let row = table_row(id);
    let open = with_panel(|panel| panel.open_curves.contains(&id));
    let parameter = &effect.parameters[id.index()];
    out.push(parameter_row(
        row.label,
        id,
        parameter,
        f64::from(row.speed),
        open,
    ));
    if open {
        out.push(
            property_row(
                "  over lifetime",
                curve_editor(CurveSlot::Parameter(id), &parameter.curve, row.range),
            )
            .muted(),
        );
    }
}

/// The reference to another effect, taking dropped `.particles` files.
fn effect_reference_row(state: &EditorState, effect: &ParticleEffect) -> PropertyRow<Message> {
    let reference = &effect.sub_emitter.effect;
    let shown = if reference.asset.valid() {
        let path = state.context.assets.index().path_for(reference.asset);
        if path.is_empty() {
            format!("missing {}", reference.last_known_path)
        } else {
            path.to_owned()
        }
    } else {
        "none".to_owned()
    };
    let target = button::<Message>(shown).w_full().drop_target::<Dragged>(
        |dragged| matches!(dragged, Dragged::Asset(path) if path.ends_with(".particles")),
        |dragged, _| match dragged {
            Dragged::Asset(path) => send(Msg::SubEmitterEffect(path.clone())),
            Dragged::Nodes(_) => send(Msg::Noop),
        },
    );
    let menu_state = with_panel(|panel| panel.handles.menus.get(FocusId::named("sub effect")));
    property_row(
        "Effect",
        voxel_gui::context_menu(
            menu_state,
            target,
            vec![voxel_gui::menu_item(
                "Clear",
                send(Msg::ClearSubEmitterEffect),
            )],
            send(Msg::Noop),
        ),
    )
}

/// The rows of one section.
fn section_rows(
    state: &EditorState,
    section: Section,
    fx: &ParticleEffect,
) -> Vec<PropertyRow<Message>> {
    let mut rows = Vec::new();
    match section {
        Section::Field => {
            let field = &fx.field;
            rows.push(bool_row("Enabled", prop!(field.enabled), field.enabled));
            if field.enabled {
                field_rows(fx, &mut rows);
            }
        }
        Section::Time => time_rows(fx, &mut rows),
        Section::EmissionShape => emission_section(fx, &mut rows),
        Section::DirectionAndVelocity => {
            rows.push(vector_row(
                "Direction",
                prop!(direction),
                fx.direction,
                0.01,
            ));
            rows.push(float_row(
                "Spread",
                prop!(spread_degrees),
                fx.spread_degrees,
                0.25,
                (0.0, 180.0),
                "%.1f deg",
            ));
            rows.push(simple_float(
                "Flatness",
                prop!(flatness),
                fx.flatness,
                0.01,
                (0.0, 1.0),
            ));
            parameter_rows(fx, ParameterId::InitialVelocity, &mut rows);
            rows.push(simple_float(
                "Inherit velocity",
                prop!(inherit_velocity),
                fx.inherit_velocity,
                0.01,
                (0.0, 1.0),
            ));
        }
        Section::AnimatedVelocity => {
            for id in Section::AnimatedVelocity.parameters() {
                parameter_rows(fx, *id, &mut rows);
            }
        }
        Section::Accelerations => {
            rows.push(vector_row("Gravity", prop!(gravity), fx.gravity, 0.05));
            rows.push(simple_float(
                "Wind influence",
                prop!(wind_influence),
                fx.wind_influence,
                0.01,
                (0.0, 1.0),
            ));
            for id in Section::Accelerations.parameters() {
                parameter_rows(fx, *id, &mut rows);
            }
        }
        Section::Display => display_rows(fx, &mut rows),
        Section::Turbulence => {
            let turbulence = &fx.turbulence;
            rows.push(bool_row(
                "Enabled",
                prop!(turbulence.enabled),
                turbulence.enabled,
            ));
            rows.push(simple_float(
                "Strength",
                prop!(turbulence.strength),
                turbulence.strength,
                0.01,
                (0.0, 100.0),
            ));
            rows.push(simple_float(
                "Scale",
                prop!(turbulence.scale),
                turbulence.scale,
                0.01,
                (0.01, 100.0),
            ));
            rows.push(vector_row(
                "Speed",
                prop!(turbulence.speed),
                turbulence.speed,
                0.01,
            ));
            rows.push(simple_float(
                "Speed random",
                prop!(turbulence.speed_random),
                turbulence.speed_random,
                0.01,
                (0.0, 1.0),
            ));
            parameter_rows(fx, ParameterId::TurbulenceInfluence, &mut rows);
        }
        Section::Collision => {
            let collision = &fx.collision;
            rows.push(enum_row("Mode", prop!(collision.mode), collision.mode));
            rows.push(simple_float(
                "Friction",
                prop!(collision.friction),
                collision.friction,
                0.01,
                (0.0, 1.0),
            ));
            rows.push(simple_float(
                "Bounce",
                prop!(collision.bounce),
                collision.bounce,
                0.01,
                (0.0, 1.0),
            ));
            rows.push(bool_row(
                "Use scale",
                prop!(collision.use_scale),
                collision.use_scale,
            ));
        }
        Section::Gas => {
            let gas = &fx.gas;
            rows.push(bool_row("Enabled", prop!(gas.enabled), gas.enabled));
            rows.push(simple_float(
                "Spacing",
                prop!(gas.spacing),
                gas.spacing,
                0.01,
                (0.05, 4.0),
            ));
            rows.push(simple_float(
                "Pressure",
                prop!(gas.pressure),
                gas.pressure,
                0.05,
                (0.0, 100.0),
            ));
            rows.push(simple_float(
                "Viscosity",
                prop!(gas.viscosity),
                gas.viscosity,
                0.01,
                (0.0, 1.0),
            ));
            rows.push(simple_float(
                "Stir",
                prop!(gas.stir),
                gas.stir,
                0.01,
                (0.0, 1.0),
            ));
        }
        Section::SubEmitter => {
            let sub = &fx.sub_emitter;
            rows.push(enum_row("Mode", prop!(sub_emitter.mode), sub.mode));
            rows.push(effect_reference_row(state, fx));
            rows.push(simple_float(
                "Frequency",
                prop!(sub_emitter.frequency),
                sub.frequency,
                0.05,
                (0.01, 1000.0),
            ));
            rows.push(amount_row(
                "Sub amount",
                prop!(sub_emitter.amount),
                sub.amount,
                (1, SUB_EMITTER_MAX_AMOUNT),
            ));
            rows.push(bool_row(
                "Keep velocity",
                prop!(sub_emitter.keep_velocity),
                sub.keep_velocity,
            ));
        }
        Section::Draw => draw_section(fx, &mut rows),
        Section::Light => {
            let light = &fx.light;
            rows.push(bool_row("Enabled", prop!(light.enabled), light.enabled));
            rows.push(color_row("Light colour", prop!(light.color), light.color));
            rows.push(simple_float(
                "Energy",
                prop!(light.energy),
                light.energy,
                0.05,
                (0.0, 1000.0),
            ));
            rows.push(float_row(
                "Range",
                prop!(light.range),
                light.range,
                0.05,
                (0.01, 500.0),
                "%.2f m",
            ));
            rows.push(float_row(
                "Size",
                prop!(light.size),
                light.size,
                0.01,
                (0.0, 10.0),
                "%.2f m",
            ));
            rows.push(simple_float(
                "Flicker",
                prop!(light.flicker),
                light.flicker,
                0.01,
                (0.0, 1.0),
            ));
            rows.push(bool_row("Shadow", prop!(light.shadow), light.shadow));
        }
    }
    rows
}

/// The rows of an enabled field.
fn field_rows(fx: &ParticleEffect, rows: &mut Vec<PropertyRow<Message>>) {
    let field = &fx.field;
    rows.push(vector_row(
        "Extents",
        prop!(field.extents),
        field.extents,
        0.1,
    ));
    rows.push(float_row(
        "Density",
        prop!(field.density),
        field.density,
        0.01,
        (0.0, f64::from(FIELD_MAX_DENSITY)),
        "%.3f per m3",
    ));
    rows.push(vector_row(
        "Velocity",
        prop!(field.velocity),
        field.velocity,
        0.05,
    ));
    rows.push(simple_float(
        "Speed random",
        prop!(field.speed_random),
        field.speed_random,
        0.01,
        (0.0, 1.0),
    ));
    rows.push(simple_float(
        "Size random",
        prop!(field.size_random),
        field.size_random,
        0.01,
        (0.0, 1.0),
    ));
    rows.push(simple_float(
        "Wind influence",
        prop!(wind_influence),
        fx.wind_influence,
        0.01,
        (0.0, 1.0),
    ));
    rows.push(vector_row("Sway", prop!(field.sway), field.sway, 0.01));
    rows.push(float_row(
        "Sway frequency",
        prop!(field.sway_frequency),
        field.sway_frequency,
        0.01,
        (0.0, 20.0),
        "%.2f Hz",
    ));
    rows.push(simple_float(
        "Twinkle",
        prop!(field.twinkle),
        field.twinkle,
        0.01,
        (0.0, 1.0),
    ));
    rows.push(float_row(
        "Twinkle rate",
        prop!(field.twinkle_rate),
        field.twinkle_rate,
        0.01,
        (0.0, 20.0),
        "%.2f Hz",
    ));
    rows.push(simple_float(
        "Alpha",
        prop!(field.alpha),
        field.alpha,
        0.01,
        (0.0, 1.0),
    ));
    rows.push(simple_float(
        "Edge fade",
        prop!(field.edge_fade),
        field.edge_fade,
        0.01,
        (0.0, 1.0),
    ));
    rows.push(float_row(
        "Near fade start",
        prop!(field.near_fade_start),
        field.near_fade_start,
        0.01,
        (0.0, 100.0),
        "%.2f m",
    ));
    rows.push(float_row(
        "Near fade end",
        prop!(field.near_fade_end),
        field.near_fade_end,
        0.01,
        (0.0, 100.0),
        "%.2f m",
    ));
    rows.push(float_row(
        "Minimum width",
        prop!(field.minimum_pixels),
        field.minimum_pixels,
        0.05,
        (0.0, 16.0),
        "%.2f px",
    ));
    rows.push(enum_row("Cover", prop!(field.cover), field.cover));
    rows.push(simple_float(
        "Impact ratio",
        prop!(field.impact_ratio),
        field.impact_ratio,
        0.005,
        (0.0, 1.0),
    ));
}

/// The rows of the Time section.
fn time_rows(fx: &ParticleEffect, rows: &mut Vec<PropertyRow<Message>>) {
    rows.push(amount_row(
        "Amount",
        prop!(amount),
        fx.amount,
        (1, MAX_AMOUNT),
    ));
    rows.push(simple_float(
        "Lifetime",
        prop!(lifetime),
        fx.lifetime,
        0.01,
        (0.01, 600.0),
    ));
    rows.push(bool_row("One shot", prop!(one_shot), fx.one_shot));
    rows.push(simple_float(
        "Preprocess",
        prop!(preprocess),
        fx.preprocess,
        0.05,
        (0.0, 600.0),
    ));
    rows.push(simple_float(
        "Explosiveness",
        prop!(explosiveness),
        fx.explosiveness,
        0.01,
        (0.0, 1.0),
    ));
    rows.push(simple_float(
        "Randomness",
        prop!(randomness),
        fx.randomness,
        0.01,
        (0.0, 1.0),
    ));
    rows.push(simple_float(
        "Lifetime randomness",
        prop!(lifetime_randomness),
        fx.lifetime_randomness,
        0.01,
        (0.0, 1.0),
    ));
    rows.push(bool_row(
        "Local coordinates",
        prop!(local_coords),
        fx.local_coords,
    ));
}

/// The rows of the Emission shape section.
fn emission_section(fx: &ParticleEffect, rows: &mut Vec<PropertyRow<Message>>) {
    let emission = &fx.emission;
    rows.push(enum_row("Shape", prop!(emission.shape), emission.shape));
    rows.push(vector_row(
        "Offset",
        prop!(emission.offset),
        emission.offset,
        0.01,
    ));
    for row in emission_rows(emission.shape) {
        rows.push(match row {
            EmissionRow::SphereRadius => simple_float(
                "Radius",
                prop!(emission.sphere_radius),
                emission.sphere_radius,
                0.01,
                (0.0, 1000.0),
            ),
            EmissionRow::BoxExtents => vector_row(
                "Extents",
                prop!(emission.box_extents),
                emission.box_extents,
                0.01,
            ),
            EmissionRow::RingAxis => {
                vector_row("Axis", prop!(emission.ring_axis), emission.ring_axis, 0.01)
            }
            EmissionRow::RingRadius => simple_float(
                "Radius",
                prop!(emission.ring_radius),
                emission.ring_radius,
                0.01,
                (0.0, 1000.0),
            ),
            EmissionRow::RingInnerRadius => simple_float(
                "Inner radius",
                prop!(emission.ring_inner_radius),
                emission.ring_inner_radius,
                0.01,
                (0.0, 1000.0),
            ),
            EmissionRow::RingHeight => simple_float(
                "Height",
                prop!(emission.ring_height),
                emission.ring_height,
                0.01,
                (0.0, 1000.0),
            ),
        });
    }
}

/// The rows of the Display section.
fn display_rows(fx: &ParticleEffect, rows: &mut Vec<PropertyRow<Message>>) {
    parameter_rows(fx, ParameterId::Angle, rows);
    parameter_rows(fx, ParameterId::Scale, rows);
    rows.push(color_row("Colour", prop!(color), fx.color));
    rows.push(property_row(
        "Colour over life",
        gradient_editor(GradientSlot::Life, &fx.color_ramp, "life ramp"),
    ));
    rows.push(property_row(
        "Initial colour",
        gradient_editor(
            GradientSlot::Initial,
            &fx.color_initial_ramp,
            "initial ramp",
        ),
    ));
    rows.push(property_row(
        "Alpha over life",
        curve_editor(CurveSlot::Alpha, &fx.alpha_curve, CurveRange::new(0.0, 1.0)),
    ));
    parameter_rows(fx, ParameterId::HueVariation, rows);
}

/// The rows of the Draw section.
fn draw_section(fx: &ParticleEffect, rows: &mut Vec<PropertyRow<Message>>) {
    let draw = &fx.draw;
    rows.push(enum_row("Sprite", prop!(draw.sprite), draw.sprite));
    rows.push(enum_row("Billboard", prop!(draw.billboard), draw.billboard));
    rows.push(enum_row("Shading", prop!(draw.shading), draw.shading));
    rows.push(enum_row("Blend", prop!(draw.blend), draw.blend));
    rows.push(enum_row("Layer", prop!(draw.layer), draw.layer));
    rows.push(float_row(
        "Size",
        prop!(draw.size),
        draw.size,
        0.005,
        (0.001, 100.0),
        "%.3f m",
    ));
    rows.push(simple_float(
        "Energy",
        prop!(draw.energy),
        draw.energy,
        0.05,
        (0.0, 1000.0),
    ));
    rows.push(simple_float(
        "Emission",
        prop!(draw.emission),
        draw.emission,
        0.05,
        (0.0, 1000.0),
    ));
    rows.push(simple_float(
        "Velocity stretch",
        prop!(draw.velocity_stretch),
        draw.velocity_stretch,
        0.001,
        (0.0, 10.0),
    ));
    rows.push(float_row(
        "Soft distance",
        prop!(draw.soft_distance),
        draw.soft_distance,
        0.01,
        (0.0, 10.0),
        "%.2f m",
    ));
    let shown = draw_rows(draw.shading);
    if shown.volumetric {
        rows.push(simple_float(
            "Density",
            prop!(draw.density),
            draw.density,
            0.05,
            (0.0, 100.0),
        ));
        rows.push(bool_row(
            "Self shadow",
            prop!(draw.self_shadow),
            draw.self_shadow,
        ));
        rows.push(bool_row(
            "Cast shadows",
            prop!(draw.cast_shadows),
            draw.cast_shadows,
        ));
    }
    if shown.analytic {
        rows.push(simple_float(
            "Ambient share",
            prop!(draw.ambient_share),
            draw.ambient_share,
            0.01,
            (0.0, 10.0),
        ));
        rows.push(simple_float(
            "Scatter anisotropy",
            prop!(draw.scatter_anisotropy),
            draw.scatter_anisotropy,
            0.01,
            (0.0, 0.99),
        ));
        rows.push(simple_float(
            "Scatter floor",
            prop!(draw.scatter_floor),
            draw.scatter_floor,
            0.01,
            (0.0, 10.0),
        ));
    }
    if shown.receive_shadows {
        rows.push(bool_row(
            "Receive shadows",
            prop!(draw.receive_shadows),
            draw.receive_shadows,
        ));
    }
}

/// The toolbar: path, dirty mark, Save, Revert, Restart and the count.
fn toolbar(state: &EditorState) -> voxel_gui::Div<Message> {
    let palette = state.theme.palette;
    let (relative, dirty, count) = with_panel(|panel| {
        (
            panel.editor.relative().to_owned(),
            panel.editor.dirty(),
            panel
                .editor
                .count_with(|id| state.session.stage.alive_particles(id))
                .text(),
        )
    });
    let mut path = h_flex::<Message>()
        .gap(4.0)
        .items_center()
        .child(text(relative));
    if dirty {
        path = path.child(text("*").color(palette.warning));
    }
    let buttons = h_flex::<Message>()
        .gap(4.0)
        .items_center()
        .child(
            button::<Message>("Save")
                .icon(voxel_gui::icons::SAVE)
                .on_click(send(Msg::Save)),
        )
        .child(button::<Message>("Revert").on_click(send(Msg::Revert)))
        .child(button::<Message>("Restart").on_click(send(Msg::Restart)))
        .child(text(count).small().tone(Tone::Disabled));
    v_flex::<Message>().gap(4.0).child(path).child(buttons)
}

/// Builds the panel.
pub fn view(state: &EditorState) -> View {
    let palette = state.theme.palette;
    let open = with_panel(|panel| {
        (!panel.editor.relative().is_empty()).then(|| panel.editor.effect().clone())
    });
    let Some(effect) = open else {
        let hint = with_panel(|panel| match panel.editor.body() {
            super::effect::PanelBody::Empty(text) => text.to_owned(),
            super::effect::PanelBody::Open => String::new(),
        });
        return Box::new(
            v_flex::<Message>()
                .p(8.0)
                .child(text(hint).secondary().wrap()),
        );
    };
    let mut column = v_flex::<Message>().p(6.0).gap(6.0).child(toolbar(state));
    for problem in with_panel(|panel| panel.editor.problems()) {
        column = column.child(text(problem).color(palette.error).wrap());
    }
    for section in super::table::visible_sections(&effect) {
        let rows = section_rows(state, section, &effect);
        let expanded = with_panel(|panel| panel.section_open(section));
        column = column.child(
            collapsing_header::<Message>(section.title(), expanded)
                .on_toggle(move |open| send(Msg::Section(section, open)))
                .body(property_table(rows)),
        );
    }
    Box::new(
        v_flex::<Message>()
            .w_full()
            .h_full()
            .focusable(FocusId::named("particle_effect.panel"))
            .on_key(save_shortcut)
            .child(scroll_area(
                with_panel(|panel| panel.scroll.clone()),
                column,
            )),
    )
}

/// Makes a panel entry for the Particle Effect panel.
pub fn entry() -> PanelEntry {
    PanelEntry::new(
        PANEL_ID,
        PANEL_TITLE,
        voxel_gui::icons::PARTICLES,
        Slot::Right,
        view,
    )
    .with_update(update)
    .with_visibility(|_| panel_visible(), |_, shown| set_panel_visible(shown))
}

/// The key press that saves the open effect while the panel has the focus.
pub fn save_shortcut(key: &voxel_gui::KeyEvent) -> Response<Message> {
    if key.pressed && key.modifiers.command() && key.key == PhysicalKey::S {
        Response::Message(send(Msg::Save))
    } else {
        Response::Ignored
    }
}

#[cfg(test)]
mod tests {
    use voxel_gui::{Accent, Theme};

    use super::*;
    use crate::app::context::EditorContext;
    use crate::subsystems::particles::panel_state::close_effect;

    /// Editing through a message marks the open effect dirty.
    #[test]
    fn edit_message_changes_the_open_effect() {
        close_effect();
        let mut state = EditorState::new(EditorContext::default(), Theme::dark(Accent::Amber));
        with_panel(|panel| panel.editor.set_visible(true));
        apply(&mut state, Msg::Section(Section::Gas, true));
        assert!(with_panel(|panel| panel.section_open(Section::Gas)));
        apply(&mut state, Msg::ToggleCurve(ParameterId::Scale));
        assert!(with_panel(|panel| panel
            .open_curves
            .contains(&ParameterId::Scale)));
        apply(&mut state, Msg::ToggleCurve(ParameterId::Scale));
        assert!(with_panel(|panel| panel.open_curves.is_empty()));
        close_effect();
    }
}
